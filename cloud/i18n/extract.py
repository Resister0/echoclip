"""Collect the English texts of the translated site pages into i18n/strings/en.json ({id: text}, id = sha1[:10]).
Run after changing a page's English text; build.py then shows which languages miss which texts.
    cd ~/Desktop/Sonela/Echo/cloud && python3 i18n/extract.py
"""
import json, os, re, sys
sys.path.insert(0, os.path.dirname(__file__))
from segments import *

HERE = os.path.dirname(os.path.abspath(__file__))
SITE = os.path.join(HERE, "..", "site")
PAGES = json.load(open(os.path.join(HERE, "pages.json")))

def collect(page):
    soup = soup_of(open(os.path.join(SITE, page), encoding="utf-8").read())
    out = []
    walk(soup,
         lambda el: out.append(inner(el).strip()),
         lambda s: out.append(str(s).strip()),
         lambda el, a: out.append(el[a].strip()),
         lambda m: out.append(m["content"].strip()),
         lambda s: json_strings(json.loads(s.string or "{}"), out))
    return out

JS_STR = r'"((?:[^"\\]|\\.)*)"'

def collect_js():
    """texts site.js writes into the page itself: every ECT("...") plus the tables it looks up through ECT(x)
    (theme names, button tips, preview notes, month / year) -> strings/js-en.json; build.py writes site/i18n/<code>.js"""
    js = open(os.path.join(SITE, "site.js"), encoding="utf-8").read()
    out = [json.loads('"' + m + '"') for m in re.findall(r"ECT\(" + JS_STR + r"\)", js)]
    for name in ("TIP", "SAY"):
        body = re.search(r"const " + name + r" = \{(.*?)\n?\s*\};", js, re.S).group(1)
        out += [json.loads('"' + m + '"') for m in re.findall(r"\w+: " + JS_STR, body)]
    themes = re.search(r"const THEMES = \[(.*?)\];", js, re.S).group(1)
    out += [json.loads('"' + m + '"') for m in re.findall(r'\["\w*", ' + JS_STR, themes)]
    out += ["month", "year", "Get started"]
    return {sid(t): t for t in out if t}

if __name__ == "__main__":
    strings, order = {}, {}
    for p in PAGES["pages"]:
        for t in collect(p):
            k = sid(t)
            strings[k] = t
            order.setdefault(p, []).append(k)
    os.makedirs(os.path.join(HERE, "strings"), exist_ok=True)
    json.dump(strings, open(os.path.join(HERE, "strings", "en.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=0, sort_keys=True)
    js = collect_js()
    json.dump(js, open(os.path.join(HERE, "strings", "js-en.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=0, sort_keys=True)
    print(f"site.js: {len(js)} texts")
    chars = sum(len(t) for t in strings.values())
    print(f"{len(strings)} texts, {chars} characters, pages: " + ", ".join(f"{p} {len(set(v))}" for p, v in order.items()))
