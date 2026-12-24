#!/bin/bash
# More room for the release build on Linux. rustc needs about 15 GB for Echo's window code (Dec 2026) and GitHub's machines have 16:
# 12 GB of swap on the drive for the moments it needs more. Written with dd: swap in a fallocate file has frozen these machines.
# Never stops a release: without the swap the build goes on as it is.
F=/swapfile-echo
free -m
if [ "$(df -BG --output=avail / | tail -1 | tr -dc 0-9)" -lt 26 ]; then echo "::warning::less than 26 GB free, no extra swap"; exit 0; fi
sudo dd if=/dev/zero of=$F bs=1M count=12288 oflag=direct status=none && sudo chmod 600 $F && sudo mkswap $F > /dev/null && sudo swapon $F \
  || { echo "::warning::no extra swap on this machine"; sudo rm -f $F; }
free -m
exit 0
