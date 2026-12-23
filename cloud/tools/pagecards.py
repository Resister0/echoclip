#!/usr/bin/env python3
"""The big card our own pages get in Discord: the share picture, the page's title and description, and two buttons, with the
violet edge share links have (src/linkcard.js makes those). Everything comes from the page itself - its og: tags and the
words of its footer links - so a translated page gets a card in its language.

    python3 cloud/tools/pagecards.py    writes them into cloud/site (i18n/build.py does it too)

Discord reads <script id="discord:component-embed">; one wrong part or more than 3,000 bytes = no card, then the og: tags are
used as before. test/pagecards.test.mjs checks every page."""
import html, json, os, re

SITE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "site")
ORIGIN = "https://echoclip.link"
PICTURE = f"{ORIGIN}/og-card.jpg?v=2"   # drawn by shared/cards/page_cards.py; raise v when it changes
EDGE = "#6a4cf5"
NONE = {"404.html"}
# the home page says it shorter here than a search result needs it
HOME = ("Free game clips for Windows and Linux", "Press a key and what just happened is a clip. Trim it, shrink it for Discord or send a link. No ads, no account.")
CARD = re.compile(r'<script id="discord:component-embed" type="application/json">.*?</script>\n?', re.S)


def plain(s):
    return re.sub(r"([\\`*_~|>#\[\]<@])", r"\\\1", html.unescape(s))


def card(title, about, get, community):
    button = lambda label, path: {"type": 2, "style": 5, "label": label[:80], "url": ORIGIN + path}
    return {"component": {"type": 17, "accent_color": int(EDGE[1:], 16), "components": [
        {"type": 12, "items": [{"media": {"url": PICTURE}}]},
        {"type": 10, "content": f"### {plain(title)}\n{plain(about)}"},
        {"type": 1, "components": [button(*get), button(*community)]},
    ]}}


def meta(page, key):
    """(the whole tag, its content) of a <meta>: the English pages name the property first, the built ones the content"""
    for m in re.finditer(r"<meta [^>]*>", page):
        if re.search(rf'(?:property|name)="{key}"', m[0]):
            c = re.search(r"""content=(["'])(.*?)\1""", m[0])
            return (m[0], c[2]) if c else None
    return None


def put(page, key, value):
    m = meta(page, key)
    return page.replace(m[0], m[0].replace(f'content="{m[1]}"', f'content="{value}"')) if m else page


def with_card(name, page):
    title, about = meta(page, "og:title"), meta(page, "og:description")
    if not meta(page, "og:image") or not title:
        return page
    page = put(page, "og:image", PICTURE).replace(f"{ORIGIN}/og.png?v=7", PICTURE)
    page = put(page, "og:image:alt", title[1])
    if "#7c5cff" in (meta(page, "theme-color") or ("", ""))[1]:
        page = put(page, "theme-color", EDGE)
    page = CARD.sub("", page)
    if name in NONE:
        return page
    title, about = HOME if name == "index.html" else (title[1], about[1])
    def link(path, other):   # the footer's own link: its words and its address are in the page's language
        href, words = (re.findall(rf'<li><a href="((?:/[a-z]{{2}})?{path})">([^<]+)</a></li>', page) or [(path, other)])[-1]
        return html.unescape(words), href
    s = json.dumps(card(title, about, link("/download", "Download Echo"), link("/clips", "Community")), ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    return page.replace("</head>", f'<script id="discord:component-embed" type="application/json">{s}</script>\n</head>', 1)


def write():
    n = 0
    for d, _, files in os.walk(SITE):
        for f in sorted(files):
            if not f.endswith(".html"):
                continue
            p = os.path.join(d, f)
            old = open(p, encoding="utf-8", newline="").read()
            new = with_card(os.path.relpath(p, SITE), old)
            if new != old:
                n += 1
                open(p, "w", encoding="utf-8", newline="").write(new)
    return n


if __name__ == "__main__":
    print(f"cards: {write()} pages changed")
