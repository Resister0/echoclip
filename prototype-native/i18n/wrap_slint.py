"""One-off helper (29 Nov 2026): wrap the visible English text literals of ui/*.slint in Tr.t(...).
Only single-line `text: / tip: / label: / sub: / title: / placeholder:` bindings that contain a "literal" with
letters; never inside TextInput / LineEdit (typed text). Prints what it skipped (multi-line ones) for a hand look.
    cd ~/Desktop/Sonela/Echo/prototype-native && python3 i18n/wrap_slint.py [--dry]
"""
import re, sys, glob, os

PROPS = r"(text|tip|label|sub|title|placeholder|t-text|time-text|msg|hint|why|desc|caption|name-text)"
LINE = re.compile(r"^(\s*)" + PROPS + r"(\s*:\s*)(.+?);(\s*(//.*)?)$")
START = re.compile(r"^(\s*)" + PROPS + r"\s*:\s*(.*\".*)$")
OPEN = re.compile(r"^(\s*)(?:[\w-]+\s*:=\s*)?([A-Z]\w*)\s*\{")
LIT = re.compile(r'"((?:[^"\\]|\\.)*)"')
NOWRAP_EL = {"TextInput", "LineEdit", "TextEdit"}

def visible(expr):
    for s in LIT.findall(expr):
        if len(re.findall(r"[A-Za-z]", s)) >= 2 and not re.fullmatch(r"[\w./:-]*\.(png|svg|jpg)|#[0-9a-fA-F]+", s):
            return True
    return False

def main(dry):
    total, skipped = 0, []
    for f in sorted(glob.glob("ui/*.slint")):
        if f.endswith("i18n.slint"):
            continue
        lines = open(f, encoding="utf-8").read().split("\n")
        stack = []  # (indent, element)
        n = 0
        for i, l in enumerate(lines):
            m = OPEN.match(l)
            if m:
                ind = len(m.group(1))
                while stack and stack[-1][0] >= ind:
                    stack.pop()
                stack.append((ind, m.group(2)))
            cur_ind = len(l) - len(l.lstrip())
            el = next((e for ind, e in reversed(stack) if ind < cur_ind), "")
            m = LINE.match(l)
            if m and "Tr.t(" not in l and visible(m.group(4)) and el not in NOWRAP_EL and not m.group(4).startswith("@"):
                lines[i] = f"{m.group(1)}{m.group(2)}{m.group(3)}Tr.t({m.group(4)});{m.group(5) or ''}"
                n += 1
            elif not m and START.match(l) and not l.rstrip().endswith(";") and "Tr.t(" not in l:
                skipped.append(f"{f}:{i+1}: {l.strip()[:100]}")
        if n:
            src = "\n".join(lines)
            if 'from "i18n.slint"' not in src:
                # after the last import line
                idx = max((j for j, x in enumerate(lines) if x.startswith("import ")), default=-1)
                lines.insert(idx + 1, 'import { Tr } from "i18n.slint"; // app languages (src/i18n.rs)')
                src = "\n".join(lines)
            if not dry:
                open(f, "w", encoding="utf-8").write(src)
            print(f"{f}: {n}")
            total += n
    print(f"wrapped {total}")
    for s in skipped:
        print("MULTI-LINE (by hand):", s)

main("--dry" in sys.argv)
