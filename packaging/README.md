# Packages for package managers

Every Stable release also gets a release `vX.Y.Z` whose files never change: `Echo-Setup.exe`,
`Echo-Windows-portable.zip`, `Echo-linux-x86_64.tar.gz` and `SHA256SUMS.txt` (made by `ci/public-build.yml`).
These packages point at those files. Each folder has an `update.sh <version>` that fills in the version and checksum.

| Folder | What | Updates |
|---|---|---|
| `aur/` | `echoclip-bin` for Arch Linux and Arch-based distros (the Linux tar.gz in `/opt/echoclip`) | by hand: `update.sh`, then push PKGBUILD, .SRCINFO and echoclip.desktop to the AUR |
| `scoop/` | `echoclip` for Scoop (the portable zip) | by itself: `checkver` + `autoupdate` read the release feed and SHA256SUMS.txt |
| `chocolatey/` | `echoclip` for Chocolatey (the installer, silent) | by hand: `update.sh`, then `choco pack` and `choco push` on Windows, or `python3 pack.py` + `bash upload.sh` (asks for the API key) on Linux |

Echo installed from the AUR sits in a folder owned by root. Echo sees that and points to the package manager when an
update is out, instead of updating itself. The Windows installer and the Scoop copy work as usual (the installer
updates itself; Scoop replaces the portable copy).
