#!/bin/bash
# Deploy echo-cloud (standard R3): the server's tests, the local test server and the attack tests first - nothing goes
# live when one fails. Before the deploy the database's restore point is noted (D1 keeps 30 days of history), so a
# bad change can be rolled back: npx wrangler d1 time-travel restore echo-cloud --bookmark=<it>.
#   bash deploy.sh            tests, restore point, deploy
# Windows: run it in Git Bash.
set -e
cd "$(dirname "$0")"
echo "== tests"
node --test test/*.test.mjs > /tmp/echo-deploy-tests.log 2>&1 || { tail -30 /tmp/echo-deploy-tests.log; echo "STOP - a server test failed, nothing was deployed."; exit 1; }
grep -E "^# (pass|fail)" /tmp/echo-deploy-tests.log
if ! out=$(bash ../.claude/skills/echo-build-test/check.sh server 2>&1); then
  echo "$out" | grep -E "FAIL|already in use" || true; echo "$out" | tail -20; echo "STOP - the local server checks failed, nothing was deployed."; exit 1
fi
echo "$out" | tail -2
echo "== restore point"
# (9 Dec 2026: with the terminal as input it once waited 20 min on a question its hidden output never showed)
mark=$(npx wrangler d1 time-travel info echo-cloud < /dev/null 2>/dev/null | grep -oE "current bookmark is '[0-9a-f-]+'" | grep -oE "[0-9a-f-]{20,}" | head -1 || true)
log="$HOME/.cache/echo-deploys.log"; mkdir -p "$(dirname "$log")"
echo "$(date -u +%FT%TZ) $(git rev-parse --short HEAD) ${mark:-no-bookmark}" >> "$log"
if [ -n "$mark" ]; then echo "  $mark (kept in $log)"
else echo "  not read - D1 still keeps 30 days: npx wrangler d1 time-travel restore echo-cloud --timestamp=<time before the deploy>"; fi
echo "== deploy"
npx wrangler deploy
