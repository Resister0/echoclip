# More room for the release build on Windows. rustc needs about 15 GB for Echo's window code (Dec 2026) and GitHub's machines have 16.
# Windows makes its page file bigger by itself, but slower than rustc asks for it ("the paging file is too small", os error 1455):
# a second one of 16 GB is there from the start. No restart needed. Never stops a release: without it the build goes on as it is.
$ErrorActionPreference = 'Continue'
function Limit { [math]::Round((Get-CimInstance Win32_OperatingSystem).TotalVirtualMemorySize / 1MB, 1) }
try {
  Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PageFile {
  [StructLayout(LayoutKind.Sequential)] struct UnicodeString { public ushort Length, MaximumLength; public IntPtr Buffer; }
  [DllImport("ntdll.dll")] static extern int RtlAdjustPrivilege(int privilege, byte enable, byte thread, out byte was);
  [DllImport("ntdll.dll")] static extern int NtCreatePagingFile(ref UnicodeString name, ref long min, ref long max, uint priority);
  public static int Make(string path, long bytes) {
    byte was;
    int s = RtlAdjustPrivilege(15, 1, 0, out was); // SeCreatePagefilePrivilege
    if (s != 0) return s;
    var u = new UnicodeString { Length = (ushort)(path.Length * 2), MaximumLength = (ushort)(path.Length * 2 + 2), Buffer = Marshal.StringToHGlobalUni(path) };
    long min = bytes, max = bytes;
    s = NtCreatePagingFile(ref u, ref min, ref max, 0);
    Marshal.FreeHGlobal(u.Buffer);
    return s;
  }
}
'@
  $before = Limit
  $drive = Get-PSDrive -PSProvider FileSystem | Where-Object { $_.Name -in 'C', 'D' -and $_.Free -gt 24GB } | Sort-Object Free -Descending | Select-Object -First 1
  if (-not $drive) { Write-Host '::warning::no drive with 24 GB free, no second page file'; exit 0 }
  $s = [PageFile]::Make("\??\$($drive.Name):\echo-build.sys", 16GB)
  if ($s -ne 0) { Write-Host ('::warning::no second page file: 0x{0:X8}' -f $s) }
  Write-Host "memory with page files: $before GB before, $(Limit) GB now ($($drive.Name):)"
} catch { Write-Host "::warning::no second page file: $_" }
exit 0
