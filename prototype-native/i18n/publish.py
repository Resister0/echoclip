"""Put the app's language packs on the site, so Echo picks up new translations WITHOUT an app update. 29 Nov 2026.
    cd ~/Desktop/Sonela/Echo/prototype-native && python3 i18n/publish.py
then deploy echo-cloud (cd ~/Desktop/Sonela/Echo/cloud && npx wrangler deploy).

A pack whose texts changed since it was last published gets version + 1 (here AND in the site copy, so the next app
build has it built in too). The site gets cloud/site/app-lang/<code>.json + versions.json {code: version}.
Echo's update check sends ?lang=<code>&lv=<its version>; the server answers with "lang" only when the site has a
newer one (cloud/src/index.js langOffer), and Echo downloads it unless a game is running (setup.rs lang_pack).
Each pack must pass check.py first (0 problems) - a broken pack is never published.
"""
import json, os, subprocess, sys, glob

HERE = os.path.dirname(os.path.abspath(__file__))
SITE = os.path.normpath(os.path.join(HERE, "..", "..", "cloud", "site", "app-lang"))

def main():
    os.makedirs(SITE, exist_ok=True)
    vf = os.path.join(SITE, "versions.json")
    versions = json.load(open(vf)) if os.path.exists(vf) else {}
    for f in sorted(glob.glob(os.path.join(HERE, "[a-z]*.json"))):
        code = os.path.basename(f)[:-5]
        r = subprocess.run([sys.executable, os.path.join(HERE, "check.py"), code], capture_output=True, text=True)
        if r.returncode != 0 or not r.stdout.strip().endswith("0 problems"):
            print(f"{code}: NOT published - check.py: {r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr}")
            continue
        pack = json.load(open(f, encoding="utf-8"))
        out = os.path.join(SITE, f"{code}.json")
        old = json.load(open(out, encoding="utf-8")) if os.path.exists(out) else None
        if old and old.get("texts") == pack.get("texts"):
            print(f"{code}: unchanged (v{old.get('version')})")
            continue
        v = max(int(pack.get("version", 1)), int(old.get("version", 0)) + 1 if old else 1)
        pack["version"] = v
        json.dump(pack, open(f, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
        json.dump(pack, open(out, "w", encoding="utf-8"), ensure_ascii=False, separators=(",", ":"))
        versions[code] = v
        print(f"{code}: published v{v}")
    json.dump(versions, open(vf, "w"), indent=1, sort_keys=True)

if __name__ == "__main__":
    main()
