$ErrorActionPreference = 'Stop'
# Echo's own installer: per user, no admin needed; /S = silent
$packageArgs = @{
  packageName    = 'echoclip'
  fileType       = 'exe'
  url64bit       = 'https://github.com/Resister0/echoclip/releases/download/v@VERSION@/Echo-Setup.exe'
  checksum64     = '@SHA256@'
  checksumType64 = 'sha256'
  silentArgs     = '/S'
  validExitCodes = @(0)
  softwareName   = 'Echo*'
}
Install-ChocolateyPackage @packageArgs
