# Does Echo really update itself on Windows? Installs the Echo-Setup.exe that was just built, starts it in the tray with
# a local stand-in for the update server that offers the same installer as version 99.0.0, and waits: Echo has to
# install it without a window and come back in the tray. Nothing here reaches echoclip.link.
#   pwsh ci/test-update.ps1 <folder with Echo-Setup.exe + .sig>
param([string]$Dir = ".", [switch]$PicturesOnly)
$ErrorActionPreference = "Stop"
$setup = (Resolve-Path "$Dir/Echo-Setup.exe").Path
$sig = (Get-Content "$Dir/Echo-Setup.exe.sig" -Raw).Trim()
$app = "$env:LOCALAPPDATA\Echo"
$cfg = "$env:APPDATA\EchoClip"
$log = "$env:TEMP\clipper_ffmpeg.log"
$failed = @()
function Check($ok, $what) {
  if ($ok) { Write-Host "ok    $what" } else { Write-Host "FAIL  $what"; $script:failed += $what }
}
# the windows of a process that are really on the screen ("title" width x height at x,y); tiny and empty ones don't count
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Wins {
  delegate bool P(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string[] All(int pid, bool onScreen) {
    var v = new List<string>();
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid) return true;
      R r; GetWindowRect(h, out r); var s = new StringBuilder(200); GetWindowText(h, s, 200);
      bool big = r.Rt - r.L > 50 && r.B - r.T > 50, vis = IsWindowVisible(h) && !IsIconic(h);
      if (onScreen ? (vis && big) : true) v.Add("\"" + s + "\" " + (r.Rt - r.L) + "x" + (r.B - r.T) + " at " + r.L + "," + r.T + (IsWindowVisible(h) ? " visible" : "") + (IsIconic(h) ? " minimised" : ""));
      return true;
    }, IntPtr.Zero);
    return v.ToArray();
  }
}
"@
function NoWindow($id, $what) {
  [Wins]::All($id, $false) | ForEach-Object { Write-Host "      window $_" }
  Check ((Get-Process -Id $id -ErrorAction SilentlyContinue) -and [Wins]::All($id, $true).Count -eq 0) $what
}

Add-Content "$env:SystemRoot\System32\drivers\etc\hosts" "`n127.0.0.1 echoclip.link"

Write-Host "== silent install"
Start-Process $setup -ArgumentList "/S" -Wait
Check (Test-Path "$app\EchoClip.exe") "installed to $app"
Check (Test-Path "$app\uninstall.exe") "uninstall.exe is there (that is how Echo knows it can update itself)"

Write-Host "== software graphics (this machine has no graphics driver)"
$mesa = "$env:TEMP\mesa.7z"
Invoke-WebRequest "https://github.com/pal1000/mesa-dist-win/releases/download/26.3.1/mesa3d-26.3.1-release-msvc.7z" -OutFile $mesa
$hash = (Get-FileHash $mesa -Algorithm SHA256).Hash.ToLower()
if ($hash -ne "64e84cf13d67dd354640bf443ed0445e6a83afd06a5729f0750b3744d633b3f1") { throw "Mesa: wrong fingerprint $hash" }
7z e -y "-o$app" $mesa x64/opengl32.dll x64/libgallium_wgl.dll | Out-Null
Check (Test-Path "$app\opengl32.dll") "opengl32.dll next to Echo"
$env:GALLIUM_DRIVER = "llvmpipe"

Write-Host "== settings: tray, records only while a game is open, the update known for over 4 hours"
New-Item -ItemType Directory -Force $cfg, "$env:TEMP\echo-test-clips" | Out-Null
$api = "http://127.0.0.1:8977"
$env:ECHO_CLOUD_API = $api
@{ clips_dir = "$env:TEMP\echo-test-clips"; lang = "en"; setup_done = $true; onboarded = $true; first_run = $false; lang_asked = $true
   close_to_tray = $true; start_minimized = $true; start_with_windows = $false; only_while_game = $true; ec_api = $api } |
  ConvertTo-Json | Set-Content "$cfg\settings.json"
$then = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 15000
@{ auto_upd = @{ v = "99.0.0"; seen = $then; since = $then; tries = 0 } } | ConvertTo-Json | Set-Content "$cfg\native_ui.json"

Write-Host "== update server"
$srv = "$env:TEMP\echo-update-server.py"
@"
import http.server, json, os
S, SIG = os.environ['SETUP'], os.environ['SIG']
class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        print(self.path.split('?')[0], flush=True)
        if self.path.startswith('/update/'):
            o = json.dumps(dict(version='99.0.0', notes='test', url='$api/Echo-Setup.exe', signature=SIG)).encode()
        elif self.path == '/Echo-Setup.exe':
            o = open(S, 'rb').read()
        else:
            o = b'{}'
        self.send_response(200); self.send_header('content-length', str(len(o))); self.end_headers(); self.wfile.write(o)
    def do_POST(self):
        self.send_response(200); self.send_header('content-length', '2'); self.end_headers(); self.wfile.write(b'{}')
    do_PUT = do_POST
http.server.ThreadingHTTPServer(('127.0.0.1', 8977), H).serve_forever()
"@ | Set-Content $srv
$env:SETUP = $setup; $env:SIG = $sig
$server = Start-Process python -ArgumentList $srv -PassThru -WindowStyle Hidden -RedirectStandardOutput "$env:TEMP\echo-update-server.log"

try {
  Write-Host "== Echo starts in the tray"
  $unins = (Get-Item "$app\uninstall.exe").LastWriteTimeUtc
  $first = Start-Process "$app\EchoClip.exe" -ArgumentList "--autostart" -PassThru -RedirectStandardError "$env:TEMP\echo-err.txt"
  Start-Sleep 60
  Check (-not $first.HasExited) "Echo runs after a minute"
  if ($first.HasExited) { throw "Echo ended by itself (exit $($first.ExitCode))" }
  NoWindow $first.Id "no window, only the tray"

  if ($PicturesOnly) { throw "pictures only" }
  Write-Host "== waiting for the update (10 quiet minutes, then the install)"
  $end = (Get-Date).AddMinutes(20)
  $new = $null
  while ((Get-Date) -lt $end -and -not $new) {
    Start-Sleep 10
    $new = Get-Process EchoClip -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $first.Id } | Select-Object -First 1
    if ($first.HasExited -and -not $new -and -not $gone) { $gone = Get-Date; Write-Host "the first Echo ended at $gone (exit $($first.ExitCode))" }
  }
  Check ([bool]$new) "a new Echo was started by the installer"
  if ($new) {
    if ($gone) { Write-Host ("Echo was away for about {0:N0} s" -f ((Get-Date) - $gone).TotalSeconds) }
    Start-Sleep 45
    $all = @(Get-Process EchoClip -ErrorAction SilentlyContinue)
    Check ($all.Count -eq 1 -and $all[0].Id -eq $new.Id) "exactly one Echo runs, still the new one ($($all.Count))"
    NoWindow $new.Id "it came back in the tray, no window"
    Check ((Get-Item "$app\uninstall.exe").LastWriteTimeUtc -gt $unins) "the installer really wrote its files"
    $ui = Get-Content "$cfg\native_ui.json" -Raw | ConvertFrom-Json
    Check ($null -eq $ui.quiet_update) "the 'start in the tray' mark was used up"
    Check (-not (Get-Process Echo-Setup*, echo-update* -ErrorAction SilentlyContinue)) "no installer is left running"
  }
} catch {
  $failed += "$_"; Write-Host "FAIL  $_"
} finally {
  Write-Host "== what Echo wrote to stderr"; Get-Content "$env:TEMP\echo-err.txt" -ErrorAction SilentlyContinue | Select-Object -Last 40
  Write-Host "== update server"; Get-Content "$env:TEMP\echo-update-server.log" -ErrorAction SilentlyContinue
  Write-Host "== Echo's log"; Get-Content $log -ErrorAction SilentlyContinue | Select-Object -Last 80
  Get-ChildItem "$app\proto.log", "$cfg\*.log" -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "== $_"; Get-Content $_ | Select-Object -Last 30 }
  Get-Process EchoClip -ErrorAction SilentlyContinue | Stop-Process -Force
  Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
}

# pictures of the window on Windows: the video is a window of its own there and must not lie over Echo's layers
Write-Host "== pictures"
try {
  New-Item -ItemType Directory -Force "$Dir/pictures" | Out-Null
  & "$app\tools\ffmpeg.exe" -v error -y -f lavfi -i testsrc=size=1280x720:rate=30 -f lavfi -i sine=440 -t 20 -c:v libx264 -pix_fmt yuv420p -c:a aac "$env:TEMP\echo-test-clips\Test clip.mp4"
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  foreach ($shot in "settings", "home", "language", "setup", "tour1", "tour5", "tour6") {
    $env:ECHO_NO_RECORDER = "1"; $env:ECHO_PAGE = $(if ($shot -eq "settings") { "settings:app" } else { "home" })
    Remove-Item "$app\proto.log" -ErrorAction SilentlyContinue
    Remove-Item Env:ECHO_LANGPICK, Env:ECHO_SETUP, Env:ECHO_TOUR -ErrorAction SilentlyContinue
    if ($shot -eq "language") { $env:ECHO_LANGPICK = "1" }
    if ($shot -eq "setup") { $env:ECHO_SETUP = "1" }
    if ($shot -like "tour*") { $env:ECHO_TOUR = $shot.Substring(4) }
    $p = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-$shot.txt"
    Start-Sleep 25
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen(0, 0, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path (Resolve-Path "$Dir/pictures") "$shot.png"))
    Write-Host "$shot.png ($($b.Width)x$($b.Height)), Echo $(if ($p.HasExited) { "ended, exit $($p.ExitCode)" } else { 'runs' })"
    [Wins]::All($p.Id, $true) | ForEach-Object { Write-Host "      window $_" }
    Get-Content "$env:TEMP\echo-err-$shot.txt", "$app\proto.log" -ErrorAction SilentlyContinue | Select-Object -Last 12
    Get-Process EchoClip -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep 3
  }
  Get-WinEvent -FilterHashtable @{ LogName = "Application"; ProviderName = "Application Error" } -MaxEvents 3 -ErrorAction SilentlyContinue | ForEach-Object { Write-Host $_.Message }
} catch { Write-Host "pictures: $_" }

if ($failed.Count) { Write-Host "::error::Update test: $($failed -join '; ')"; exit 1 }
Write-Host "The update installed itself and Echo came back in the tray."
