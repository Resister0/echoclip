"""Check an app language file i18n/<code>.json against i18n/_en.json. 29 Nov 2026.
    cd ~/Desktop/Sonela/Echo/prototype-native && python3 i18n/check.py de
Format: {"version": 1, "texts": {English: translation}}. A text with {} parts keeps the same number of {} (in the same
order), or numbers them {1} {2} ... to change the order (1 = the first {} in the English).
A PLURAL ENDING = a {} right after a letter in the English ("Delete {} clip{}?": "s" for many, "" for one). With
numbered parts it may be left out (write the plural yourself, or a form that fits both). Without numbers it stays, and
Echo drops a plain "s" there unless the translation also puts it right after a Latin letter (src/i18n.rs).
_old.json = texts this Echo no longer has but released versions still show. They stay in the packs, because those
versions download the same packs; leave one out once its version is too old to matter.
_gone.json = texts dropped on purpose (a feature that is gone everywhere, words that were never on a screen). Any other text
of the published pack that is missing here is LOST: released versions would show it in English (24 Dec 2026)."""
import json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))

def main(code):
    en = json.load(open(os.path.join(HERE, "_en.json"), encoding="utf-8"))
    pack = json.load(open(os.path.join(HERE, f"{code}.json"), encoding="utf-8"))
    bad = 0
    if not isinstance(pack.get("version"), int):
        print('the file needs "version": <number>'); bad += 1
    old = set(json.load(open(os.path.join(HERE, "_old.json"), encoding="utf-8")))
    tr = pack.get("texts", {})
    for k in [k for k in en if k not in tr]:
        print(f"MISSING: {k[:90]!r}"); bad += 1
    for k in [k for k in tr if k not in en and k not in old]:
        print(f"EXTRA (not in _en.json): {k[:90]!r}"); bad += 1
    out = os.path.join(HERE, "..", "..", "cloud", "site", "app-lang", f"{code}.json")
    if os.path.exists(out):
        gone = set(json.load(open(os.path.join(HERE, "_gone.json"), encoding="utf-8")))
        for k in json.load(open(out, encoding="utf-8")).get("texts", {}):
            if k not in tr and k not in gone:
                print(f"LOST (released versions still show it, put it back and into _old.json): {k[:90]!r}"); bad += 1
    for k in en:
        v = tr.get(k)
        if v is None:
            continue
        if not isinstance(v, str) or (k.strip() and not v.strip()):
            print(f"EMPTY: {k[:90]!r}"); bad += 1; continue
        n = k.count("{}")
        nums = sorted(int(x) for x in re.findall(r"\{(\d+)\}", v))
        # the {} right after a letter in English = a plural ending (may be left out when numbered)
        plural = {i + 1 for i, m in enumerate(re.finditer(r"\{\}", k)) if m.start() > 0 and k[m.start() - 1].isalpha()}
        if nums:
            if sorted(set(nums)) != nums or "{}" in v or any(x < 1 or x > n for x in nums) or set(range(1, n + 1)) - set(nums) - plural:
                print(f"PARTS: {k[:70]!r} has {n} {{}}; use {{1}}..{{{n}}} each once (a plural ending may be left out)\n   {v[:90]!r}"); bad += 1
        elif v.count("{}") != n:
            print(f"PARTS: {k[:70]!r} has {n} {{}}, the translation {v.count('{}')}\n   {v[:90]!r}"); bad += 1
    print(f"{code}: {len([k for k in en if k in tr])}/{len(en)} texts, {bad} problems")
    return bad

if __name__ == "__main__":
    sys.exit(1 if main(sys.argv[1]) else 0)
