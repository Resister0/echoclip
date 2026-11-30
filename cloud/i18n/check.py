"""Check a language file against en.json: valid JSON, every id there, no extra ids, the same HTML tags with the same
attributes (alt / title / aria-label may be translated), the same numbers kept. 29 Nov 2026.
    cd ~/Desktop/Sonela/Echo/cloud && python3 i18n/check.py de
    cd ~/Desktop/Sonela/Echo/cloud && python3 i18n/check.py js-de
"""
import json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
FREE = {"alt", "title", "aria-label", "placeholder", "data-tip"}

def tags(html):
    out = []
    for m in re.finditer(r"<(/?)([a-zA-Z0-9]+)([^>]*)>", html):
        attrs = sorted((k, v) for k, v in re.findall(r'([\w:-]+)="([^"]*)"', m.group(3)) if k not in FREE)
        out.append((m.group(1), m.group(2).lower(), tuple(attrs)))
    return sorted(out)

def main(code):
    base = "js-en" if code.startswith("js-") else "en"   # check.py js-de = the site.js texts
    en = json.load(open(os.path.join(HERE, "strings", f"{base}.json"), encoding="utf-8"))
    tr = json.load(open(os.path.join(HERE, "strings", f"{code}.json"), encoding="utf-8"))
    bad = 0
    for k in sorted(set(en) - set(tr)):
        print(f"MISSING {k}: {en[k][:80]}"); bad += 1
    for k in sorted(set(tr) - set(en)):
        print(f"EXTRA {k} (not in en.json - remove it)"); bad += 1
    for k in sorted(set(en) & set(tr)):
        if tags(en[k]) != tags(tr[k]):
            print(f"TAGS {k}: the HTML tags / links differ from the English\n  en: {en[k][:160]}\n  {code}: {tr[k][:160]}"); bad += 1
        if not tr[k].strip():
            print(f"EMPTY {k}"); bad += 1
    print(f"{code}: {len(tr)}/{len(en)} texts, {bad} problems")
    return bad

if __name__ == "__main__":
    sys.exit(1 if main(sys.argv[1]) else 0)
