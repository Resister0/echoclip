#!/usr/bin/env bash
# Uploads out/echoclip.<version>.nupkg (pack.py) to the Chocolatey community gallery. Asks for the API key
# (community.chocolatey.org > Account > Show API Key) without showing it; the key is never stored.
set -euo pipefail
cd "$(dirname "$0")/out"
pkg=$(ls echoclip.*.nupkg | sort -V | tail -1)
echo "Uploading $pkg to Chocolatey."
read -rsp "Paste your Chocolatey API key and press Enter: " key
echo
code=$(curl -sS -o /tmp/choco-push.txt -w "%{http_code}" -X PUT -H "X-NuGet-ApiKey: $key" -F "package=@$pkg" https://push.chocolatey.org/api/v2/package/)
unset key
echo "Chocolatey answered: HTTP $code"
cat /tmp/choco-push.txt 2>/dev/null | head -c 600; echo
rm -f /tmp/choco-push.txt
if [ "${code:0:1}" = 2 ]; then echo "Done - it's in Chocolatey's review queue now. You can close this tab."; else echo "Didn't go through (see above)."; fi
