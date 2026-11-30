# Does Echo really update itself on Windows? Installs the Echo-Setup.exe that was just built, starts it in the tray with
# a local stand-in for the update server that offers the same installer as version 99.0.0, and waits: Echo has to
# install it without a window and come back in the tray. Nothing here reaches echoclip.link.
#   pwsh ci/test-update.ps1 <folder with Echo-Setup.exe + .sig>
param([string]$Dir = ".")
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
Add-Content "$env:SystemRoot\System32\drivers\etc\hosts" "`n127.0.0.1 echoclip.link"

Write-Host "== silent install"
Start-Process $setup -ArgumentList "/S" -Wait
Check (Test-Path "$app\EchoClip.exe") "installed to $app"
Check (Test-Path "$app\uninstall.exe") "uninstall.exe is there (that is how Echo knows it can update itself)"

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
  $first = Start-Process "$app\EchoClip.exe" -ArgumentList "--autostart" -PassThru
  Start-Sleep 60
  Check (-not $first.HasExited) "Echo runs after a minute"
  Check ((Get-Process -Id $first.Id -ErrorAction SilentlyContinue).MainWindowHandle -eq 0) "no window, only the tray"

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
    Check ($all.Count -gt 0 -and $all[0].MainWindowHandle -eq 0) "it came back in the tray, no window"
    Check ((Get-Item "$app\uninstall.exe").LastWriteTimeUtc -gt $unins) "the installer really wrote its files"
    $ui = Get-Content "$cfg\native_ui.json" -Raw | ConvertFrom-Json
    Check ($null -eq $ui.quiet_update) "the 'start in the tray' mark was used up"
    Check (-not (Get-Process Echo-Setup*, echo-update* -ErrorAction SilentlyContinue)) "no installer is left running"
  }
} finally {
  Write-Host "== update server"; Get-Content "$env:TEMP\echo-update-server.log" -ErrorAction SilentlyContinue
  Write-Host "== Echo's log"; Get-Content $log -ErrorAction SilentlyContinue | Select-Object -Last 80
  Get-ChildItem "$app\proto.log", "$cfg\*.log" -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "== $_"; Get-Content $_ | Select-Object -Last 30 }
  Get-Process EchoClip -ErrorAction SilentlyContinue | Stop-Process -Force
  Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
}
if ($failed.Count) { Write-Host "::error::Update test: $($failed -join '; ')"; exit 1 }
Write-Host "The update installed itself and Echo came back in the tray."
