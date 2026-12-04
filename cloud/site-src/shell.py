"""The menu and the footer of every page, and the pages made from content.py (Help, Guides, Features). 2 Dec 2026.
    cd ~/Desktop/Sonela/Echo/cloud && python3 site-src/shell.py && python3 i18n/extract.py && python3 i18n/build.py
Change a menu or footer link here, never in the pages.
"""
import html as H
import json, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
SITE = os.path.normpath(os.path.join(HERE, "..", "site"))
ORIGIN = "https://echoclip.link"
DISCORD = "https://discord.gg/JPVewEfUQs"
CHEV = ('<svg class="chev" viewBox="0 0 12 12" aria-hidden="true"><path d="M3 4.5l3 3 3-3" fill="none" stroke="currentColor" '
        'stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>')

def rd(p):
    return open(os.path.join(SITE, p), encoding="utf-8").read()

def wr(p, s):
    f = os.path.join(SITE, p)
    os.makedirs(os.path.dirname(f), exist_ok=True)
    if not os.path.exists(f) or open(f, encoding="utf-8").read() != s:
        open(f, "w", encoding="utf-8").write(s)

# ---------- menu + footer ----------
FEATURES = [
    ("Record", [("Save with one key", "/#features"), ("Sound tracks", "/#sound"), ("Screenshots and bookmarks", "/features#recording")]),
    ("Edit", [("Trim and captions", "/#edit"), ("Vertical clips, montages, GIFs", "/features#editor")]),
    ("Share", [("Copy for Discord", "/#share"), ("Share links", "/features#sharing")]),
    ("Keep", [("Bring in old clips", "/#switch"), ("Back up to your own cloud", "/#storage"), ("All features", "/features")]),
]
GUIDES = [
    ("Games", [("Counter-Strike 2", "/guides/counter-strike-2"), ("Minecraft", "/guides/minecraft"), ("Fortnite", "/guides/fortnite"), ("Roblox", "/guides/roblox"), ("All games", "/guides#games")]),
    ("Start here", [("How to clip on PC", "/guides/clip-on-pc"), ("Clipping on Linux", "/clip-games-on-linux"), ("Clipping on a low-end PC", "/low-end-pc")]),
    ("Share", [("Clips on Discord without Nitro", "/guides/discord-without-nitro"), ("Clips for TikTok and Shorts", "/guides/clips-for-tiktok")]),
    ("Compare", [("Echo vs Medal", "/vs-medal"), ("Medal alternatives", "/medal-alternative"), ("Steam recording", "/steam-recording")]),
]
FOOTER = [
    ("Echo", [("Features", "/features"), ("Community", "/clips"), ("Download Echo", "/download"), ("Echo Premium", "/pricing"), ("Changelog", "/changelog"), ("Echo for Linux", "/linux")]),
    ("Guides", [("All guides", "/guides"), ("How to clip your game", "/guides#games"), ("Clipping on Linux", "/clip-games-on-linux"), ("Clipping on a low-end PC", "/low-end-pc"), ("Bring in old clips", "/#switch")]),
    ("Compare", [("Echo vs Medal", "/vs-medal"), ("Medal alternatives", "/medal-alternative"), ("Medal on Linux", "/medal-on-linux"), ("ShadowPlay on Linux", "/shadowplay-on-linux"), ("Steam recording", "/steam-recording"), ("MedalEncoder.exe", "/medalencoder-exe")]),
    ("Help", [("Help and fixes", "/help"), ("Discord", DISCORD), ("Email support", "mailto:support@echoclip.link"), ("Status", "/status")]),
    ("Project", [("GitHub", "https://github.com/Resister0/echoclip"), ("Code signing policy", "/code-signing"), ("Guidelines", "/guidelines"), ("Terms", "/terms"), ("Privacy", "/privacy")]),
]

def menu(cols):
    out = "".join(
        f'<div class="menu-col span-3"><span class="t-label">{H.escape(h)}</span>' + "".join(f'<a href="{u}">{H.escape(t)}</a>' for t, u in L) + "</div>"
        for h, L in cols)
    return f'<div class="nav__menu"><div class="wrap grid">{out}</div></div>'

def nav(page):
    def item(name, url, sub=""):
        here = url_of(page) == url or (url != "/" and url_of(page).startswith(url + "/"))
        cur = ' aria-current="page"' if here else ""
        return f'<div class="nav__item"><a class="nav__link" href="{url}"{cur}>{name}{" " + CHEV if sub else ""}</a>{sub}</div>'
    return ('<nav class="nav__links" aria-label="Main">\n      '
            + "\n      ".join([item("Features", "/features", menu(FEATURES)), item("Guides", "/guides", menu(GUIDES)),
                               item("Community", "/clips"), item("Support Echo", "/pricing"), item("Help", "/help"), item("Discord", DISCORD)])
            + "\n    </nav>")

def footer_cols(old):
    logo = re.search(r'<a class="nav__logo".*?</a>', old, re.S)[0]
    cols = "".join(
        f'\n        <div class="footer__col"><h3>{H.escape(h)}</h3><ul>' + "".join(f'<li><a href="{u}">{H.escape(t)}</a></li>' for t, u in L) + "</ul></div>"
        for h, L in FOOTER)
    return (f'<div class="ec-fcols">\n        <div class="stack-4">\n          {logo}\n          '
            f'<p class="footer__lede">A free, open-source game clip recorder for Windows and Linux.</p>\n        </div>{cols}\n      </div>')

def url_of(page):
    return "/" if page == "index.html" else "/" + page[:-5]

def dress(s, page):
    s = re.sub(r'<nav class="nav__links".*?</nav>', lambda m: nav(page), s, count=1, flags=re.S)
    i = s.find('<div class="closing__links">')
    if i < 0:
        return s
    m = re.search(r'<div class="(?:grid|ec-fcols)">.*?(?=\s*<div class="ec-more")', s[i:], re.S)
    return s[:i] + s[i:i + m.start()] + footer_cols(m[0]) + s[i + m.end():] if m else s

# ---------- pages from content.py ----------
_cache = {}

def icon(name):
    if name not in _cache:
        f = os.path.join(HERE, "icons-used.json")
        kept = json.load(open(f)) if os.path.exists(f) else {}
        if name not in kept:
            py = os.path.expanduser("~/Desktop/Sonela/shared/icons/icons.py")
            kept[name] = subprocess.check_output([sys.executable, py, "svg", name], text=True).strip().splitlines()[0].replace("<svg ", '<svg aria-hidden="true" ', 1)
            json.dump(kept, open(f, "w"), indent=0, sort_keys=True)
        _cache[name] = kept[name]
    return _cache[name]

CHECK = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>'

def make(page, title, desc, main, faq=(), crumbs=(), updated="2 December 2026", priority=None):
    """a page from its parts; the frame is low-end-pc.html's"""
    s = rd("low-end-pc.html")
    url = ORIGIN + url_of(page)
    s = re.sub(r"<title>.*?</title>", lambda m: f"<title>{H.escape(title, quote=False)}</title>", s, count=1, flags=re.S)
    for pat in (r'(<meta name="description" content=")[^"]*', r'(<meta property="og:description" content=")[^"]*'):
        s = re.sub(pat, lambda m: m[1] + H.escape(desc), s, count=1)
    s = re.sub(r'(<meta property="og:title" content=")[^"]*', lambda m: m[1] + H.escape(title), s, count=1)
    s = re.sub(r'(<link rel="canonical" href=")[^"]*', lambda m: m[1] + url, s, count=1)
    s = re.sub(r'(<meta property="og:url" content=")[^"]*', lambda m: m[1] + url, s, count=1)
    graph = [{"@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": i + 1, "name": n, "item": ORIGIN + u} for i, (n, u) in enumerate([("Echo", "/")] + list(crumbs))]}]
    if faq:
        graph.append({"@type": "FAQPage", "mainEntity": [
            {"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": re.sub(r"<[^>]+>", "", a)}} for q, a in faq]})
    ld = json.dumps({"@context": "https://schema.org", "@graph": graph}, ensure_ascii=False)
    s = re.sub(r'\n?<script type="application/ld\+json">.*?</script>', "", s, flags=re.S)
    s = s.replace("</head>", f'<script type="application/ld+json">{ld}</script>\n</head>', 1)
    s = s.replace("<!-- seo: managed by cloud/site-src/seo.py, edit there -->", "<!-- made by cloud/site-src/shell.py from content.py, edit there -->")
    foot = f'\n<section class="gd-up"><div class="wrap"><p class="fine">Updated {updated}</p></div></section>' if updated else ""
    s = re.sub(r"<main.*?</main>", lambda m: f'<main id="top" class="sub sub--gd">{main}{foot}\n</main>', s, count=1, flags=re.S)
    wr(page, dress(s, page))

def server_parts():
    """the head links, menu and footer for pages the Worker makes itself (/clips), from a page that has them"""
    s = dress(rd("guidelines.html"), "clips.html")
    head = s[s.index('<link rel="stylesheet" href="/fonts/fonts.css">'):s.index("</head>")].strip()
    header = s[s.index('<header class="nav">'):s.index("</header>") + 9]
    foot = s[s.index("<footer"):s.index("</body>")].strip()
    js = ("// made by site-src/shell.py from the site's own pages, edit there\n"
          f"export const HEAD = {json.dumps(head)};\nexport const HEADER = {json.dumps(header)};\nexport const FOOTER = {json.dumps(foot)};\n")
    f = os.path.join(os.path.dirname(SITE), "src", "site-shell.js")
    if not os.path.exists(f) or open(f, encoding="utf-8").read() != js:
        open(f, "w", encoding="utf-8").write(js)

def sitemap(pages):
    f = os.path.join(SITE, "sitemap.xml")
    x = open(f, encoding="utf-8").read()
    for p, prio in pages:
        u = ORIGIN + url_of(p)
        if f"<loc>{u}</loc>" not in x:
            row = f"  <url><loc>{u}</loc><lastmod>2026-12-02</lastmod><priority>{prio}</priority></url>\n"
            i = x.find("\n  <!-- i18n -->")
            x = x[:i + 1] + row + x[i + 1:] if i >= 0 else x.replace("</urlset>", row + "</urlset>")
    open(f, "w", encoding="utf-8").write(x)

if __name__ == "__main__":
    import content
    made = content.build(make, icon, CHECK)
    sitemap(made)
    done = {p for p, _ in made}
    for p in sorted(os.listdir(SITE)):
        if p.endswith(".html") and p != "admin.html" and p not in done:
            s = rd(p)
            wr(p, dress(s, p))
    server_parts()
    print(f"{len(made)} pages made, menu and footer on all of them")
