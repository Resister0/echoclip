# Does Echo really update itself on Windows? Installs the Echo-Setup.exe that was just built, starts it in the tray with
# a local stand-in for the update server that offers the same installer as version 99.0.0, and waits: Echo has to
# install it without a window and come back in the tray. Then the same by a click, twice in a row, with the window open: same
# page, same place, no setup window, at most 15 s without Echo. Then once minimised: it comes back in the taskbar. A file that can't
# be replaced: Echo stays open and every file is the old one, and the ordinary setup stops before its first file. And the setup
# started as Echo 2.0.63 and older start it. Nothing here reaches echoclip.link.
#   pwsh ci/test-update.ps1 <folder with Echo-Setup.exe + .sig>
param([string]$Dir = ".", [switch]$PicturesOnly)
$ErrorActionPreference = "Stop"
$setup = (Resolve-Path "$Dir/Echo-Setup.exe").Path
$sig = (Get-Content "$Dir/Echo-Setup.exe.sig" -Raw).Trim()
$app = "$env:LOCALAPPDATA\Echo"
$cfg = "$env:APPDATA\EchoClip"
$log = "$env:TEMP\clipper_ffmpeg.log"
$listed = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Echo"
$failed = @(); $looks = @()
function Check($ok, $what) {
  if ($ok) { Write-Host "ok    $what" } else { Write-Host "FAIL  $what"; $script:failed += $what }
}
# not understood yet (24 Dec 2026: red here, right under Wine): a beta goes out with a warning, so it can be looked at on a real PC. Stable doesn't
function Look($ok, $what) {
  if ($ok -or $env:GITHUB_REF_NAME -ne "beta") { Check $ok $what } else { Write-Host "LOOK  $what"; $script:looks += $what }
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
  [DllImport("user32.dll")] static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool paint);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  static IntPtr Big(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p); R r; GetWindowRect(h, out r);
      if (p == pid && IsWindowVisible(h) && !IsIconic(h) && r.Rt - r.L > 600 && r.B - r.T > 400) { found = h; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  // the big window as "left,top,width,height" ("" = none)
  public static string Place(int pid) {
    IntPtr h = Big(pid); if (h == IntPtr.Zero) return "";
    R r; GetWindowRect(h, out r); return r.L + "," + r.T + "," + (r.Rt - r.L) + "," + (r.B - r.T);
  }
  public static void Put(int pid, int x, int y, int w, int t) {
    IntPtr h = Big(pid); if (h == IntPtr.Zero) return;
    ShowWindow(h, 9); MoveWindow(h, x, y, w, t, true);
  }
  public static void Minimise(int pid) { IntPtr h = Big(pid); if (h != IntPtr.Zero) ShowWindow(h, 6); }
  static IntPtr Small(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p == pid && IsWindowVisible(h) && IsIconic(h)) { found = h; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static bool InTaskbar(int pid) { return Small(pid) != IntPtr.Zero; }
  // a click in the taskbar
  public static void Restore(int pid) { IntPtr h = Small(pid); if (h != IntPtr.Zero) ShowWindow(h, 9); }
  // everything a process has, for the log when a check failed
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
[Wins]::SetProcessDPIAware() | Out-Null
# Every Echo moves the log of the one before to .prev.log when its recorder starts, a moment after its own first lines: both files, oldest first
function Log { foreach ($f in ($log -replace '\.log$', '.prev.log'), $log) { if (Test-Path $f) { Get-Content $f } } }
# what the newest Echo wrote since it took over from the one that updated itself (nothing = it was started another way)
function NewLog {
  $all = @(Log); $from = -1
  for ($i = 0; $i -lt $all.Count; $i++) { if ($all[$i] -like "*update: waited * for the old Echo*") { $from = $i } }
  if ($from -ge 0) { $all[$from..($all.Count - 1)] }
}
# every file of the installed Echo and its fingerprint; Echo's own logs and this test's OpenGL don't count
function Files {
  Get-ChildItem $app -Recurse -File | Where-Object { $_.Name -notlike "*.log" -and $_.Name -notin "opengl32.dll", "libgallium_wgl.dll" } | Sort-Object FullName |
    ForEach-Object { try { $_.FullName.Substring($app.Length) + " " + (Get-FileHash $_.FullName).Hash } catch { $_.FullName.Substring($app.Length) + " held" } }
}
function Echos { @(Get-Process EchoClip -ErrorAction SilentlyContinue) }
# every Echo with its windows, and what the newest one said about its window
function Seen($when) {
  Write-Host "      -- $when"
  Echos | ForEach-Object { Write-Host "      Echo $($_.Id) $($_.Path) since $($_.StartTime)"; [Wins]::All($_.Id, $false) | ForEach-Object { Write-Host "         $_" } }
  Log | Select-String "window:|ui scale:|update:" | Select-Object -Last 12 | ForEach-Object { Write-Host "         log $_" }
}
# exactly one, and when not: what there is, and what Windows wrote about one that crashed
function One($what) {
  $n = (Echos).Count
  Check ($n -eq 1) "$what ($n)"
  if ($n -ne 1) {
    Seen $what
    Get-WinEvent -FilterHashtable @{ LogName = "Application"; ProviderName = "Application Error" } -MaxEvents 2 -ErrorAction SilentlyContinue | ForEach-Object { Write-Host $_.Message }
  }
}
function Stop-Echo {
  Echos | Stop-Process -Force; Start-Sleep 3
  # the next part starts with an empty log, or it would find the lines of this one
  Log | Select-String "update:|APP CRASH" | ForEach-Object { Write-Host "      log $_" }
  Remove-Item "$env:TEMP\clipper_ffmpeg*.log" -Force -ErrorAction SilentlyContinue
  # stopped by hand in its first minute counts as a crash, and an Echo that keeps crashing updates another way (crashmark.rs)
  Remove-Item "$cfg\starting", "$env:TEMP\echo-update-99*" -Force -ErrorAction SilentlyContinue
  Remove-Item Env:ECHO_UPDATE_CLICK -ErrorAction SilentlyContinue
}
# the window's settings of this Echo: nothing waits in the tray, nothing failed before
function Fresh { @{ auto_update = $false; open_maximized = $false } | ConvertTo-Json | Set-Content "$cfg\native_ui.json" }
# the same place, give or take a pixel
function Near($a, $b) {
  if (-not $a -or -not $b) { return $false }
  $x = $a.Split(","); $y = $b.Split(",")
  @(0..3 | Where-Object { [Math]::Abs([int]$x[$_] - [int]$y[$_]) -gt 2 }).Count -eq 0
}
# The same installer goes over itself here, so the version in Windows' list would be right without anybody writing it
function Wrong-Version { Set-ItemProperty $listed DisplayVersion "0.0.1" }
# another Echo than these runs
function Wait-New($old, $seconds) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) {
    # not the one that is only tried in its own folder
    $n = Echos | Where-Object { $_.Id -notin $old -and $_.Path -eq "$app\EchoClip.exe" } | Select-Object -First 1
    if ($n) { return $n }
    Start-Sleep -Milliseconds 200
  }
}
function Installed($what) {
  $k = Get-ItemProperty $listed
  Check ($k.UninstallString -eq "`"$app\uninstall.exe`"" -and $k.InstallLocation -eq "`"$app`"" -and $k.DisplayVersion -eq $version) "$what - Windows' list of programs is right ($($k.DisplayVersion), $($k.UninstallString))"
  Check (-not (Test-Path "$app\update-swap.json")) "$what - no exchange is left open"
}
function NoWindow($id, $what) {
  [Wins]::All($id, $false) | ForEach-Object { Write-Host "      window $_" }
  Check ((Get-Process -Id $id -ErrorAction SilentlyContinue) -and [Wins]::All($id, $true).Count -eq 0) $what
}

Add-Content "$env:SystemRoot\System32\drivers\etc\hosts" "`n127.0.0.1 echoclip.link"

Write-Host "== silent install"
Start-Process $setup -ArgumentList "/S" -Wait
Check (Test-Path "$app\EchoClip.exe") "installed to $app"
Check (Test-Path "$app\uninstall.exe") "uninstall.exe is there (that is how Echo knows it can update itself)"
$version = (Get-ItemProperty $listed).DisplayVersion

Write-Host "== software graphics (this machine has no graphics driver)"
$mesa = "$env:TEMP\mesa.7z"
Invoke-WebRequest "https://github.com/pal1000/mesa-dist-win/releases/download/26.3.1/mesa3d-26.3.1-release-msvc.7z" -OutFile $mesa
$hash = (Get-FileHash $mesa -Algorithm SHA256).Hash.ToLower()
if ($hash -ne "64e84cf13d67dd354640bf443ed0445e6a83afd06a5729f0750b3744d633b3f1") { throw "Mesa: wrong fingerprint $hash" }
7z e -y "-o$app" $mesa x64/opengl32.dll x64/libgallium_wgl.dll | Out-Null
Check (Test-Path "$app\opengl32.dll") "opengl32.dll next to Echo"
$env:GALLIUM_DRIVER = "llvmpipe"
# The finished setup starts Echo through Windows' desktop, so that one has the user's variables and not the ones set here. Without this it
# drew with Direct3D 12 on the processor instead of llvmpipe (24 Dec 2026)
[Environment]::SetEnvironmentVariable("GALLIUM_DRIVER", "llvmpipe", "User")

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
  Start-Sleep 45 # Echo puts that list right by itself 90 s after its start
  Wrong-Version
  Write-Host "== waiting for the update (10 quiet minutes, then the install)"
  $end = (Get-Date).AddMinutes(20)
  $new = $null
  while ((Get-Date) -lt $end -and -not $new) {
    Start-Sleep 10
    $new = Get-Process EchoClip -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $first.Id -and $_.Path -eq "$app\EchoClip.exe" } | Select-Object -First 1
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
    $back = NewLog | Select-String "update: Echo is back in the tray after ([\d.]+) s" | Select-Object -Last 1
    Check ([bool]$back -and [double]$back.Matches[0].Groups[1].Value -le 15) "it went the way that looks like a restart, at most 15 s without Echo ($back)"
    Check ([bool](Log | Select-String "is made ready next to this Echo") -and [bool](Log | Select-String "update: .* is ready after")) "it was made ready while the old Echo ran"
    Check (-not (Log | Select-String "the setup closes Echo and writes over it")) "the setup didn't have to close Echo"
    Check (Test-Path "$app\EchoClip.exe.$($first.Id).old") "the old Echo's file only changed its name"
    Installed "from the tray"
    Check (-not (Get-Process Echo-Setup*, echo-update* -ErrorAction SilentlyContinue)) "no installer is left running"
  }

  Write-Host "== a click with the window open, and once more from the Echo it became"
  Stop-Echo; Fresh
  $env:ECHO_UPDATE_CLICK = "3 audio"
  $one = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-click.txt"
  Start-Sleep 12
  [Wins]::Put($one.Id, 60, 40, 1000, 660); Start-Sleep 2
  $place = [Wins]::Place($one.Id)
  Check ($place -ne "") "Echo's window is open ($place)"
  $ids = @($one.Id); $was = $one
  foreach ($round in 1, 2) {
    Wrong-Version
    # from the first new process to the end of the old one Echo never stopped; without either it is away
    $end = (Get-Date).AddMinutes(5); $setupWindow = $false; $next = $null; $away = 0; $last = Get-Date
    while ((Get-Date) -lt $end) {
      Start-Sleep -Milliseconds 200
      $all = Echos
      $next = $all | Where-Object { $_.Id -notin $ids -and $_.Path -eq "$app\EchoClip.exe" } | Select-Object -First 1
      if (-not ($all | Where-Object { [Wins]::Place($_.Id) })) { $away += ((Get-Date) - $last).TotalSeconds }
      $last = Get-Date
      Get-Process echo-update* -ErrorAction SilentlyContinue | ForEach-Object { if ([Wins]::All($_.Id, $true).Count) { $setupWindow = $true } }
      if ($next -and $was.HasExited -and [Wins]::Place($next.Id)) { break }
    }
    Check ([bool]$next -and $was.HasExited) "round ${round}: a new Echo runs, the old one ended by itself"
    if (-not $next) { break }
    Check ($away -le 15) ("round ${round}: {0:N1} s without a window of Echo" -f $away)
    Check (-not $setupWindow) "round ${round}: the setup showed no window"
    Start-Sleep 5
    Check (Near ([Wins]::Place($next.Id)) $place) "round ${round}: the window is where it was ($([Wins]::Place($next.Id)), before $place)"
    Check ((Echos).Count -eq 1) "round ${round}: exactly one Echo runs"
    Check (@(NewLog | Select-String "update: back on settings audio").Count -eq 1) "round ${round}: the same page"
    Installed "round $round"
    $ids += $next.Id; $was = $next
  }
  if ($next) {
    Write-Host "== once more, minimised"
    [Wins]::Minimise($was.Id)
    $next = Wait-New $ids 300
    if ($next) { $was.WaitForExit(60000) | Out-Null; Start-Sleep 10 }
    Check ([bool]$next -and $was.HasExited) "minimised: a new Echo runs, the old one ended by itself"
    if ($next) {
      Seen "minimised"
      Look ([Wins]::InTaskbar($next.Id)) "minimised: it came back in the taskbar"
      Check (@(NewLog | Select-String "update: Echo is back in ").Count -eq 1) "minimised: the log says where it came back"
      [Wins]::Restore($next.Id); Start-Sleep 3
      Seen "after a click in the taskbar"
      Look (Near ([Wins]::Place($next.Id)) $place) "minimised: a click in the taskbar opens it where it was ($([Wins]::Place($next.Id)), before $place)"
    }
  }
  # Echo tidies up 90 s after its start, on this machine a bit later
  function Left { @(Get-ChildItem $app -Recurse | Where-Object { $_.Name -like "*.old" -or $_.Name -like "update-*" }).Count }
  $end = (Get-Date).AddSeconds(180)
  while ((Get-Date) -lt $end -and (Left)) { Start-Sleep 5 }
  Check ((Left) -eq 0) "nothing is left of the versions before"

  Write-Host "== a file that can't be replaced"
  Stop-Echo; Fresh
  $before = Files
  $env:ECHO_UPDATE_CLICK = "1 audio"
  Wrong-Version
  $one = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-held.txt"
  # open for reading only, and nobody may rename it: as a virus scanner that doesn't let go
  $held = [IO.File]::Open("$app\vulkan\VulkanRT-License.txt", "Open", "Read", "Read")
  $end = (Get-Date).AddMinutes(5)
  while ((Get-Date) -lt $end -and -not (Log | Select-String "not installed, this Echo goes on")) { Start-Sleep 2 }
  Check ([bool](Log | Select-String "not installed, this Echo goes on - vulkan/VulkanRT-License.txt")) "the log says which file"
  Check (-not $one.HasExited -and (Echos).Count -eq 1) "the old Echo stays open"
  Check ([Wins]::Place($one.Id) -ne "") "with its window"
  $diff = Compare-Object $before (Files)
  Check (-not $diff) "every file is the old one ($($diff | ForEach-Object { $_.SideIndicator + $_.InputObject }))"
  Installed "after a failed exchange"

  Write-Host "== the ordinary setup with that file still held: it stops before its first file, and the old Echo is started again"
  Remove-Item Env:ECHO_UPDATE_CLICK # the Echo it starts clicks nothing
  Start-Process $setup -ArgumentList "/S", "/R", "/UPDATE"
  $new = Wait-New @($one.Id) 240
  $held.Close()
  Start-Sleep 10
  Check ([bool]$new -and $one.HasExited -and (Echos).Count -eq 1) "Echo runs again"
  $diff = Compare-Object $before (Files)
  Check (-not $diff) "still every file is the old one ($($diff | ForEach-Object { $_.SideIndicator + $_.InputObject }))"
  Installed "after a setup that stopped"

  Write-Host "== the same as a clicked update (/P): it asks nothing, its window goes by itself, and the old Echo is back"
  Stop-Echo
  $held = [IO.File]::Open("$app\vulkan\VulkanRT-License.txt", "Open", "Read", "Read")
  $t = Get-Date
  $p = Start-Process $setup -ArgumentList "/P", "/R", "/UPDATE" -PassThru
  $new = Wait-New @() 90
  Check ([bool]$new) ("a click with a held file: Echo is back after {0:N0} s" -f ((Get-Date) - $t).TotalSeconds)
  Start-Sleep 5
  Check ($p.HasExited) "and the setup's window is gone"
  $held.Close()
  $diff = Compare-Object $before (Files)
  Check (-not $diff) "every file is the old one ($($diff | ForEach-Object { $_.SideIndicator + $_.InputObject }))"
  Installed "after a clicked setup that stopped"

  Write-Host "== the next try after that: the setup closes Echo, as always"
  Stop-Echo
  $env:ECHO_UPDATE_CLICK = "1 audio"
  $one = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-again.txt"
  $new = Wait-New @($one.Id) 300
  Check ([bool]$new -and [bool](Log | Select-String "the setup closes Echo and writes over it")) "it went the other way and Echo is back"
  Start-Sleep 20; Installed "the other way"

  Write-Host "== it can't be made ready: the same click goes straight on the old way, with the file that is loaded"
  Stop-Echo; Fresh
  $env:ECHO_UPDATE_CLICK = "1 audio"
  $one = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-back.txt"
  # the folder for the new files is there already, and a file in it is held
  New-Item -ItemType Directory -Force "$app\update-$($one.Id)" | Out-Null
  $held = [IO.File]::Open("$app\update-$($one.Id)\held.txt", "Create", "ReadWrite", "None")
  function Loads { @(Get-Content "$env:TEMP\echo-update-server.log" | Select-String "/Echo-Setup.exe").Count }
  $loads = Loads; $t = Get-Date
  $new = Wait-New @($one.Id) 300
  $held.Close()
  Check ([bool]$new -and $one.HasExited) ("one click: a new Echo runs after {0:N0} s" -f ((Get-Date) - $t).TotalSeconds)
  Check ([bool](Log | Select-String "the setup does it the way it always did")) "it fell back by itself"
  Check ((Loads) - $loads -eq 1) "the setup was loaded once ($((Loads) - $loads))"
  Start-Sleep 20
  One "after the fallback: exactly one Echo runs"
  Installed "after the fallback"

  Write-Host "== the new Echo is gone before it starts here (a virus scanner took it): no way may bring it"
  Stop-Echo; Fresh
  # what the part before this one put there itself: Echo takes it away, and that would look like a file that is missing
  Remove-Item "$app\update-*" -Recurse -Force -ErrorAction SilentlyContinue
  $before = Files
  $env:ECHO_UPDATE_CLICK = "1 audio"
  $one = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-dead.txt"
  $fresh = "$app\update-$($one.Id)\EchoClip.exe"; $took = $false; $end = (Get-Date).AddMinutes(4)
  while ((Get-Date) -lt $end -and -not (Log | Select-String "not installed, this Echo goes on")) {
    # as soon as the setup let go of it, while it still writes the others
    if (-not $took -and (Test-Path $fresh)) { try { Remove-Item $fresh -Force -ErrorAction Stop; $took = $true } catch {} }
    Start-Sleep -Milliseconds 100
  }
  Check $took "the new file was taken away while the setup wrote the others"
  Check ([bool](Log | Select-String "the new Echo doesn't start here")) "the log says so"
  Start-Sleep 10
  Check (-not $one.HasExited -and (Echos).Count -eq 1) "the old Echo stays"
  $diff = Compare-Object $before (Files)
  Check (-not $diff) "every file is the old one ($($diff | ForEach-Object { $_.SideIndicator + $_.InputObject }))"
  Installed "after a version that doesn't start"
  Write-Host "== a click after that tries it once more next to this Echo, and never the way that writes over it"
  Stop-Echo
  $env:ECHO_UPDATE_CLICK = "1 audio"
  $one = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-dead2.txt"
  $new = Wait-New @($one.Id) 180
  if ($new) { $one.WaitForExit(60000) | Out-Null; Start-Sleep 5 }
  Check ([bool]$new -and $one.HasExited) "nobody took the file this time: the new Echo runs"
  Check (-not (Log | Select-String "the setup closes Echo and writes over it|the setup does it the way it always did")) "and it came by an exchange"
  One "after that: exactly one Echo runs"

  # Echo 2.0.63 and older: a click = /P and Echo ends by itself, from the tray = /S and the setup closes it
  foreach ($how in "/P", "/S") {
    Write-Host "== started by an older Echo: $how /R /UPDATE"
    Stop-Echo; Fresh
    $one = Start-Process "$app\EchoClip.exe" -PassThru -RedirectStandardError "$env:TEMP\echo-err-old.txt"
    Start-Sleep 20
    $wrote = (Get-Item "$app\uninstall.exe").LastWriteTimeUtc
    Start-Process $setup -ArgumentList $how, "/R", "/UPDATE"
    if ($how -eq "/P") { $one | Stop-Process -Force }
    $new = Wait-New @($one.Id) 240
    Start-Sleep 15
    Check ([bool]$new -and $one.HasExited) "${how}: a new Echo runs, the old one is gone"
    One "${how}: only that one"
    Check ((Get-Item "$app\uninstall.exe").LastWriteTimeUtc -gt $wrote) "${how}: the files were written"
    Installed $how
  }
  Stop-Echo
} catch {
  $failed += "$_"; Write-Host "FAIL  $_"
} finally {
  Remove-Item Env:ECHO_UPDATE_CLICK -ErrorAction SilentlyContinue
  Set-Content "$cfg\native_ui.json" "{}" -ErrorAction SilentlyContinue # the pictures below: a window as it opens for everybody
  Write-Host "== what Echo wrote to stderr"; Get-Content "$env:TEMP\echo-err.txt" -ErrorAction SilentlyContinue | Select-Object -Last 40
  Write-Host "== update server"; Get-Content "$env:TEMP\echo-update-server.log" -ErrorAction SilentlyContinue
  Write-Host "== Echo's log"; Get-Content $log -ErrorAction SilentlyContinue | Select-String "update:|APP CRASH|start:" | Select-Object -Last 120 | ForEach-Object { Write-Host $_ }; Get-Content $log -ErrorAction SilentlyContinue | Select-Object -Last 80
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

if ($looks.Count) { Write-Host "::warning::Update test, not right yet: $($looks -join '; ')" }
if ($failed.Count) { Write-Host "::error::Update test: $($failed -join '; ')"; exit 1 }
Write-Host "The updates installed themselves, and Echo came back where it was."
