#!/usr/bin/env bash
# Checks a release file's update signature (<file>.sig) with Echo's updater public key, the same check Echo makes
# before it installs an update (prototype-native/src/setup/setup.rs verify). The .sig is base64 of a minisign signature,
# the key base64 of a minisign public key file. Exit 1 = missing or wrong signature.
set -euo pipefail
f="$1"
[ -s "$f.sig" ] || { echo "::error::$f.sig is missing"; exit 1; }
here="$(cd "$(dirname "$0")/.." && pwd)"
key=$(grep -o 'UPDATER_PUBKEY: &str = "[^"]*"' "$here/prototype-native/src/setup/setup.rs" | cut -d'"' -f2)
[ -n "$key" ] || { echo "::error::updater key not found in setup.rs"; exit 1; }
t=$(mktemp -d)
echo "$key" | base64 -d > "$t/key.pub"
base64 -d < "$f.sig" > "$t/file.minisig"
if command -v minisign >/dev/null 2>&1; then
  minisign -Vm "$f" -p "$t/key.pub" -x "$t/file.minisig"
else
  # no minisign on this runner: the same check in Python (Ed25519 over BLAKE2b-512 of the file for "ED" signatures)
  PY=$(command -v python3 || command -v python)
  "$PY" -m pip install -q pynacl >/dev/null 2>&1
  "$PY" - "$f" "$t/key.pub" "$t/file.minisig" <<'PY'
import base64, hashlib, sys
from nacl.signing import VerifyKey
f, kp, sp = sys.argv[1:4]
key = base64.b64decode(open(kp).read().splitlines()[1])
lines = open(sp).read().splitlines()
sig = base64.b64decode(lines[1])
alg, kid, s = sig[:2], sig[2:10], sig[10:]
assert key[:2] == b"Ed" and kid == key[2:10], "signed with another key"
data = open(f, "rb").read()
msg = hashlib.blake2b(data, digest_size=64).digest() if alg == b"ED" else data
VerifyKey(key[10:]).verify(msg, s)
print("Signature verified (python)")
PY
fi
echo "ok: $f.sig"
