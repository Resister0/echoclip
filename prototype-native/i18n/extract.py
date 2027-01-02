"""Collect the app's English texts for translation -> i18n/_en.json (a sorted list). 29 Nov 2026.
    cd ~/Desktop/Sonela/Echo/prototype-native && python3 i18n/extract.py

Where texts come from (see src/i18n.rs for how they're shown):
- ui/*.slint: the string literals inside Tr.t(...). "Storage limit: " + x becomes the template "Storage limit: {}".
- src/*.rs, ../src-tauri/src/*.rs and ../src-tauri/src/recorder/*.rs: string literals that look like words for people (a capital or a space, at
  least two letters), not in log lines, tests or comments. format!("{n} clips") becomes "{} clips".
Collecting a few strings that never show is fine (they just sit in the pack); missing one = it stays English.
A language file i18n/<code>.json = {"version": n, "texts": {English: translation}}; check.py <code> checks it.
"""
import json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, ".."))
STR = r'"((?:[^"\\]|\\.)*)"'

def unescape(s):
    try:
        return json.loads('"' + s + '"')
    except ValueError:
        return s.replace('\\"', '"')

def words(t):
    if t.endswith(".lnk"):  # a shortcut's place on the disk
        return False
    t2 = re.sub(r"\{\}", "", t)
    return len(re.findall(r"[A-Za-zÀ-ÿ]", t2)) >= 2

# ---------------------------------------------------------------- .slint
def slint_texts(src):
    out = []
    for m in re.finditer(r"Tr\.t\(", src):
        # the whole argument (balanced brackets, strings skipped)
        i, depth, j = m.end(), 1, m.end()
        while j < len(src) and depth:
            c = src[j]
            if c == '"':
                j += 1
                while j < len(src) and src[j] != '"':
                    j += 2 if src[j] == "\\" else 1
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            j += 1
        out += chains(src[i:j - 1])
    # the editor's shortcut lines: KeyRow translates each { t: "...", k: false } part itself (Tr.t(p.t))
    for m in re.finditer(r'\{\s*t:\s*"((?:[^"\\]|\\.)*)",\s*k:\s*false\s*\}', src):
        out.append(unescape(m.group(1)))
    # KeyRow { keys: [...]; text: "..."; } translates its text itself (Tr.t(root.text))
    for m in re.finditer(r'KeyRow \{[^\n]*?\btext:\s*"((?:[^"\\]|\\.)*)"', src):
        out.append(unescape(m.group(1)))
    return out

def chains(expr):
    """the texts of an expression: each chain of + joined parts with a literal in it, other parts as {}"""
    toks, i = [], 0
    while i < len(expr):
        c = expr[i]
        if c == '"':
            j = i + 1
            while j < len(expr) and expr[j] != '"':
                j += 2 if expr[j] == "\\" else 1
            toks.append(("s", unescape(expr[i + 1:j])))
            i = j + 1
        elif c == "+":
            toks.append(("+", c)); i += 1
        elif c in "?:,":
            toks.append(("|", c)); i += 1
        elif c.isspace():
            i += 1
        elif c == "(":
            # a bracket: its inside is looked at on its own; the bracket as a whole is one operand
            depth, j = 1, i + 1
            while j < len(expr) and depth:
                if expr[j] == '"':
                    j += 1
                    while j < len(expr) and expr[j] != '"':
                        j += 2 if expr[j] == "\\" else 1
                elif expr[j] == "(":
                    depth += 1
                elif expr[j] == ")":
                    depth -= 1
                j += 1
            inner = expr[i + 1:j - 1]
            sub = chains(inner)
            # (a ? "x" : "y") inside a chain: its texts count on their own, the bracket is a {}
            toks.append(("o", inner, sub)); i = j
        else:
            j = i
            while j < len(expr) and expr[j] not in '"+?:,()' and not expr[j].isspace():
                j += 1
            # a function call: name(...) is one operand
            if j < len(expr) and expr[j] == "(":
                depth, k = 1, j + 1
                while k < len(expr) and depth:
                    if expr[k] == "(":
                        depth += 1
                    elif expr[k] == ")":
                        depth -= 1
                    k += 1
                j = k
            # comparison operators etc. break a chain
            word = expr[i:j]
            if re.fullmatch(r"[=!<>&|]+|and|or", word):
                toks.append(("|", word))
            else:
                toks.append(("o", word, []))
            i = j
    out, cur = [], []
    def flush():
        if any(t[0] == "s" for t in cur):
            if len(cur) == 1:
                out.append(cur[0][1])
            else:
                out.append("".join(t[1] if t[0] == "s" else "{}" for t in cur))
        cur.clear()
    prev_plus = True
    for t in toks:
        if t[0] == "+":
            prev_plus = True
            continue
        if t[0] == "|":
            flush(); prev_plus = True
            continue
        if not prev_plus:
            flush()
        if t[0] == "o":
            out.extend(t[2])
            cur.append(("o", t[1]))
        else:
            cur.append(t)
        prev_plus = False
    flush()
    return out

# ---------------------------------------------------------------- .rs
SKIP_LINE = re.compile(r"starts_with\(\"Discord |refused\(\"|\.name\(\"|// sample text$|// English for everybody$|format!\(\"m [{0]|log_line\(|log_later\(|\blog\(|elog\(|eprintln!|println!|panic!|unreachable!|\.expect\(|debug_assert|assert|#\[|"
                       r"\blog_to\(|uistall::mark\(|to_raw\(|name\.strip_prefix|plog|ui_log\(|\bwlog|log::|tracing::|Command::new\(|:bold|eq_ignore_ascii_case\(.Segoe|"
                       # 9 Dec 2026: error-text matching and key-name lists aren't on-screen text
                       r"\bcontains\(\"|\[\"Alt\+F|"
                       # 10 Dec 2026: the mouse buttons' key names ("Mouse4"), as Settings saves them
                       r"\"Mouse[345]\"")
NOT_TEXT = re.compile(r"^[a-z0-9_.:/\\-]*$|^https?://|^[A-Z0-9_]+$|^\.|^[\w.-]+\.(json|png|svg|exe|dll|log|txt|mp4|ts|mkv|jpg|webp|ico|sig|tmp|desktop|so)$"
                      r"|^--|^-[a-z]|^\{[^}]|^#[0-9a-fA-F]|^[a-z]+:|^Mozilla/|^application/|^text/|^image/|^video/|^audio/")

def rs_texts(src):
    out = []
    # a #[cfg(test)] block is left out up to its closing brace (3 Dec 2026: it used to skip the whole rest of the file,
    # so most of recorder.rs - whose first test block sat in the middle - was never collected)
    in_test, depth, opened = False, 0, False
    for line in src.split("\n"):
        s = line.strip()
        if s.startswith("#[cfg(test)]") or s.startswith("#[cfg(all(test"):
            in_test, depth, opened = True, 0, False
        if in_test:
            bare = re.sub(r'"(?:[^"\\]|\\.)*"', '""', re.sub(r"//.*", "", line))
            depth += bare.count("{") - bare.count("}")
            opened = opened or "{" in bare
            # the block closed, or the attribute was on a one-line item (`use ...;`)
            if (opened and depth <= 0) or (not opened and not s.startswith("#[") and bare.rstrip().endswith(";")):
                in_test = False
            continue
        if s.startswith("//") or SKIP_LINE.search(line):
            continue
        code = re.sub(r"//[^\"]*$", "", line)
        # raw strings r"..." / r#"..."# are left out (paths, patterns)
        code = re.sub(r'(?<![\w"])r#*"[^"]*"#*', "", code)
        for m in re.finditer(STR, code):
            if code[max(0, m.start() - 1)] == "b":  # b"bytes"
                continue
            t = unescape(m.group(1))
            if "{" in t:
                t = re.sub(r"\{\{", "\x00", t)
                t = re.sub(r"\}\}", "\x01", t)
                t = re.sub(r"\{[^{}]*\}", "{}", t)
                t = t.replace("\x00", "{").replace("\x01", "}")
            if not words(t) or NOT_TEXT.match(t.strip()):
                continue
            # a single word must look like a word for people (capital first): "Cancel" yes, "mp4" / "webdav" no
            if " " not in t.strip() and not re.match(r"^[A-ZÀ-Þ][a-zà-ÿ]", t.strip()):
                continue
            # icon paths, code bits, file names, subtitle file lines
            if re.match(r"^\s*M\s?-?\d", t) or re.search(r"=>|\)\s*\{|\bSome\(|Dialogue:|\.(ttf|otf|ass|srt)\b|pfx/|^Echo/\.|/\{\}|\\\\", t):
                continue
            # file names, request lines, file-dialog filters, debug lines
            if re.search(r"\.(mp4|png|txt|\{\})$|HTTP/|\\0|DWM |decode$", t) or t == "{} in {}":
                continue
            # code-looking strings: CamelCase identifiers, key=value, file filters
            if re.fullmatch(r"[A-Z][a-z]+[A-Z]\w*", t) or re.search(r"\w=\w|;\s*\w+=|\*\.\w", t):
                continue
            # shader code, HTML pages and lists of program names (recorder app lists, the cloud sign-in page)
            if re.search(r"//!|\bvec\d\(|_tex\(|</?(div|p|h1|svg|path|g|style|title|head|meta|br|body|html|span)\b|/>|^\s*[<>]|\{ \.|\{ if ", t) or (re.fullmatch(r"[a-z0-9_.-]+( [a-z0-9_.-]+){5,}", t.strip()) and re.search(r"\b(discord|chrome|firefox|spotify|teams|zoom)\b", t)):
                continue
            out.append(t)
    return out

# all-caps headings (sidebar sections in library.rs, Settings groups in settings.rs) and Slint property defaults
# that reach the screen through Tr.t(property) - the filters above leave them out
# why an upload failed, word for word into the log and Send log: stays English
AUTOCLIP_LINE = re.compile(r'^\s*\("auto_|\bname: "|set_status\(|toast\(|return "|=> "|^\s*"[^"]*",?\s*$')
LOG_ONLY = ["an unknown place",  # where a crash happened (crashback/)
            "no microphone found",  # TODO 31 Dec 2026: the voice test shows it in English to everybody. Take it out here with the next language batch
            ", the connection broke off {} times", ", with a track without music", "download of {} broke off: {} of {} bytes", "{} sent another part than asked for", "{} brought only {} bytes so far",
            "True", "not sent",  # fontconfig's answer (engine.rs), and a line of oldicon.rs in the log
            "echo cloud answered", "had a problem",  # words notes.rs looks for in a message
            "the drive didn't take the recording", "Impossible to open '", "{} guess",  # ffmpeg's words, and a mark next to a clip
            "Couldn't reach", "no answer for a part", "no upload id", "part answered {}: {}", "the copy is shorter than expected", "{} bytes sent, Echo Cloud has {}",
            "Cantarell", "Vazirmatn", "Without music", "Echo - lightweight game clipper with instant replays"]  # fonts, a track's name in the file, Discord's hover text
EXTRA = ["recording", "CLIPS", "FOLDERS", "TAGS", "RECORDING", "STORAGE", "APP",
         "Death", "Knocked out", "Arrested"]  # Rob Run's mark labels (autoclip/robrun.rs hit(...))
# badge names and what they mean come from the server (cloud/src/badges.js)
# the names in a profile's Setup box come from the server (cloud/src/look.js SETUP), the page shows them through Tr.t
EXTRA += ["Graphics", "Processor", "Monitor", "Mouse", "Keyboard", "Headset", "Records"]
# built while Echo runs (lib_set.rs done_text, autoclip not_installed), so the code never has them in one piece
EXTRA += ["{} clip{} moved into game folders", "{} old clip{} moved to the {}", "{} clip{} moved into game folders - {} couldn't be{}", "{} old clip{} moved to the {} - {} couldn't be{}"]
EXTRA += ["Counter-Strike 2 isn't installed on this PC", "Dota 2 isn't installed on this PC", "Steam isn't installed on this PC"]
# why a share link can't have a name comes from the server (cloud/src/links.js nameStop, mod.js checkLinkName)
EXTRA += ["A name is 3 to 40 letters, numbers and dashes", "That name is reserved. Pick another", "That name is taken. Pick another", "That isn't allowed in a name. Pick another"]
# and every badge there is now, with the lines under them (earned.js): so a badge added there is in the next language batch
SERVER = os.path.join(ROOT, "..", "cloud", "src")
EXTRA += [t for m in re.findall(r'^  \w+: \["([^"]+)", "([^"]+)", (?:"M|[A-Z])', open(os.path.join(SERVER, "badges.js"), encoding="utf-8").read(), re.M) for t in m]
EXTRA += re.findall(r'\w+: "([^"]*\{\}[^"]*)"', open(os.path.join(SERVER, "earned.js"), encoding="utf-8").read())

# the months of a written-out date, each language has its own there already (pages.rs)
OWN = re.compile(r"^\{\} de \{\} de \{\}$|^(ledna|stycznia) ")

def under(folder, end):
    """the files of a folder and all folders in it"""
    return sorted(os.path.join(d, f) for d, _, fs in os.walk(folder) for f in fs if f.endswith(end))


def main():
    texts = set()
    screens = under(os.path.join(ROOT, "ui"), ".slint")
    for f in screens:
        texts.update(slint_texts(open(f, encoding="utf-8").read()))
    # autoupd.rs and updswap.rs only have log lines; their switch and messages are in settings.rs and updrun.rs
    # import*.rs: other apps' names and their lists' words; what Echo says about an import is in lib_import.rs and import.rs
    # sharedfile.rs: only for the log. phrases.rs: what is said to Echo, each language has its own there already
    rs = [f for d in ("src", "../src-tauri/src") for f in under(os.path.join(ROOT, d), ".rs")
          if not f.endswith(("_tests.rs", "autoupd.rs", "updswap.rs", "importmedal.rs", "importplaces.rs", "importrun.rs", "importsounds.rs", "sharedfile.rs", "voicecmd/phrases.rs"))
          and "/autoclip/" not in f.replace(os.sep, "/")]
    # a folder that moved away would give an empty list and drop its texts from every language
    if len(screens) < 60 or len(rs) < 300:
        sys.exit(f"extract.py found only {len(screens)} screens and {len(rs)} Rust files: look at the folders it reads")
    for f in rs:
        if os.path.basename(f) in ("main.rs",) and "src-tauri" in f:
            continue  # the old Tauri app's main.rs (never edited, not used)
        texts.update(rs_texts(open(f, encoding="utf-8").read()))
    # src/recording/autoclip/: only what Settings > Auto-clips shows - the games, their switches, the status lines and the toast.
    # The rest there is game data (Minecraft's death lines, file paths, JSON keys) and clip tags, which stay English.
    for f in (f for f in under(os.path.join(ROOT, "src"), ".rs") if "/autoclip/" in f.replace(os.sep, "/")):
        lines = [l for l in open(f, encoding="utf-8").read().split("\n") if AUTOCLIP_LINE.search(l)]
        texts.update(rs_texts("\n".join(lines)))
    # sidebar section names from library.rs (all caps, so the filter above leaves them out)
    texts.update(EXTRA)
    texts.difference_update(LOG_ONLY)
    # "dddd-dd-dd": the shape of a date in a clip's name (tidy.rs), not a text
    texts = sorted(t for t in texts if t.strip() and words(t) and not t.startswith("dddd-") and not OWN.match(t))
    json.dump(texts, open(os.path.join(HERE, "_en.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=0)
    print(f"{len(texts)} texts, {sum(len(t) for t in texts)} characters -> i18n/_en.json")

if __name__ == "__main__":
    main()
