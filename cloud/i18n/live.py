"""The translations for the pages the server puts together itself (Community, a clip's page): site/i18n/live/<code>.js, read by
site/say.js. The texts are in strings/live-<code>.json ({English: translation}); the header's and the footer's are taken from the
translated pages (strings/<code>.json), so they say the same everywhere.
Run after changing an English text on those pages or the header / footer:
    cd ~/Desktop/Sonela/Echo/cloud && python3 i18n/live.py
It stops when a language misses a text, or has another number of # (numbers) or * (names) than the English one.
"""
import html, json, os, re, sys
from bs4 import BeautifulSoup

HERE = os.path.dirname(os.path.abspath(__file__))
load = lambda name: json.load(open(os.path.join(HERE, "strings", name), encoding="utf-8"))
CODES = [l["code"] for l in json.load(open(os.path.join(HERE, "pages.json"), encoding="utf-8"))["langs"] if l["code"] != "en"]
SAME = {"Discord", "GitHub", "EchoClip", "Echo Premium", "Echo", "EN", "English", "Language: English"}   # names, and the language button's own

def shell_texts():
    """every text and label in the header and the footer"""
    js = open(os.path.join(HERE, "..", "src", "site-shell.js"), encoding="utf-8").read()
    soup = BeautifulSoup("".join(json.loads(m) for m in re.findall(r'export const (?:HEADER|FOOTER) = ("(?:[^"\\]|\\.)*")', js)), "html.parser")
    out = []
    for n in soup.find_all(string=lambda s: type(s).__name__ == "NavigableString"):
        if not n.find_parent(["svg", "script", "style"]) and not n.find_parent(class_="langpop"):
            out.append(n.strip())
    for e in soup.find_all(True):
        out += [e[a] for a in ("placeholder", "title", "aria-label") if e.get(a)]
    return [t for t in dict.fromkeys(out) if re.search("[A-Za-z]", t) and t not in SAME]

def pieces(text):
    return [html.unescape(x.strip()) for x in re.split(r"<[^>]+>", text) if re.search(r"[^\W\d_]", x)]

def shell(code, want, en):
    """the header's and footer's texts from the translated pages: a text there can hold several of them, split at the tags"""
    tr, found = load(f"{code}.json"), {}
    for k, v in en.items():
        a, b = pieces(v), pieces(tr.get(k, ""))
        if len(a) == len(b):
            for x, y in zip(a, b):
                found.setdefault(x, y)
    js, jen = load(f"js-{code}.json"), load("js-en.json")
    for k, v in jen.items():
        if js.get(k):
            found.setdefault(v, js[k])
    return {t: found[t] for t in want if t in found}, [t for t in want if t not in found]

if __name__ == "__main__":
    want, en, bad = shell_texts(), load("en.json"), 0
    tables = {c: load(f"live-{c}.json") for c in CODES}
    keys = set().union(*tables.values())
    marks = lambda s: (len(re.findall(r"#\d?", s)), s.count("*"))
    os.makedirs(os.path.join(HERE, "..", "site", "i18n", "live"), exist_ok=True)
    for code, table in tables.items():
        head, missing = shell(code, want, en)
        wrong = [k for k in keys if not table.get(k, "").strip()] + [k for k, v in table.items() if marks(k) != marks(v)] + missing
        for k in wrong:
            print(f"{code}: {k}")
        bad += len(wrong)
        with open(os.path.join(HERE, "..", "site", "i18n", "live", f"{code}.js"), "w", encoding="utf-8") as f:
            f.write(f"// made by cloud/i18n/live.py from i18n/strings/live-{code}.json - don't edit this file\n"
                    "echoSay(" + json.dumps({**head, **table}, ensure_ascii=False, indent=0, sort_keys=True) + ");\n")
    print(f"{len(CODES)} languages, {len(keys)} texts + {len(want)} in the header and footer, {bad} problems")
    sys.exit(1 if bad else 0)
