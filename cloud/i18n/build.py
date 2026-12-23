"""Write the translated site pages: site/<code>/<page> for every language in pages.json, from the English page +
i18n/strings/<code>.json ({id: text}; a missing text stays English and is listed). Also: hreflang links on every
version (English included, between <!-- i18n --> markers), the language row in the footer, sitemap entries.
29 Nov 2026. Edit the English page, then:
    cd ~/Desktop/Sonela/Echo/cloud && python3 i18n/extract.py && python3 i18n/build.py
Never edit site/<code>/*.html by hand: they're made again each time.
"""
import json, os, re, sys
sys.path.insert(0, os.path.dirname(__file__))
from segments import *

HERE = os.path.dirname(os.path.abspath(__file__))
SITE = os.path.normpath(os.path.join(HERE, "..", "site"))
CFG = json.load(open(os.path.join(HERE, "pages.json"), encoding="utf-8"))
PAGES, LANGS = CFG["pages"], CFG["langs"]
ORIGIN = "https://echoclip.link"

def url_path(page):
    return "/" if page == "index.html" else "/" + page[:-5]

def lang_url(code, page):
    p = url_path(page)
    return f"/{code}/" if p == "/" else f"/{code}{p}"

def alternates(page):
    out = [f'<link rel="alternate" hreflang="en" href="{ORIGIN}{url_path(page)}">']
    out += [f'<link rel="alternate" hreflang="{l["hreflang"]}" href="{ORIGIN}{lang_url(l["code"], page)}">' for l in LANGS]
    out.append(f'<link rel="alternate" hreflang="x-default" href="{ORIGIN}{url_path(page)}">')
    return "\n".join(out)

def lang_row(page, cur):
    """the footer's language links (current one marked)"""
    items = [("en", "English", url_path(page))] + [(l["code"], l["name"], lang_url(l["code"], page)) for l in LANGS]
    links = " ".join(
        f'<a href="{u}" hreflang="{c}" lang="{c}"' + (' aria-current="page"' if c == cur else "") + f">{n}</a>"
        for c, n, u in items)
    return f'<nav class="ec-langs" aria-label="Language" translate="no">{links}</nav>'

GLOBE = ('<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9"/>'
         '<path d="M3 12h18M12 3c2.5 2.7 3.8 5.7 3.8 9s-1.3 6.3-3.8 9c-2.5-2.7-3.8-5.7-3.8-9S9.5 5.7 12 3z"/></svg>')

def lang_pick(page, cur):
    """the header's language button + its list (30 Nov 2026). A page that isn't translated links to each language's
    homepage instead."""
    translated = page in PAGES
    items = [("en", "English", url_path(page) if translated else "/")]
    items += [(l["code"], l["name"], lang_url(l["code"], page) if translated else f"/{l['code']}/") for l in LANGS]
    links = "".join(
        f'<a href="{u}" hreflang="{c}" lang="{c}"' + (' aria-current="true"' if c == cur else "") + f">{n}</a>"
        for c, n, u in items)
    name = dict((c, n) for c, n, _ in items)[cur]
    return (f'<div class="langpick" translate="no"><button class="langbtn" type="button" aria-expanded="false" '
            f'aria-haspopup="true" aria-label="Language: {name}" title="{name}">{GLOBE}<span>{cur.upper()}</span></button>'
            f'<div class="langpop" hidden>{links}</div></div>')

def put_block(html, block, where):
    """replace / insert the <!-- i18n:where --> block"""
    tag = f"<!-- i18n:{where} -->"
    end = f"<!-- /i18n:{where} -->"
    new = f"{tag}\n{block}\n{end}"
    if tag in html:
        return re.sub(re.escape(tag) + r".*?" + re.escape(end), lambda m: new, html, flags=re.S)
    if where == "pick":
        return html.replace('<button class="themebtn"', new + '\n      <button class="themebtn"', 1)
    if where == "head":
        return html.replace("<!-- /seo -->", "<!-- /seo -->\n" + new, 1) if "<!-- /seo -->" in html else html.replace("</head>", new + "\n</head>", 1)
    return html.replace('<div class="footer__legal">', new + '\n      <div class="footer__legal">', 1)

PAGE_LINK = re.compile(r"^/(" + "|".join(re.escape(url_path(p).strip("/")) for p in PAGES if p != "index.html") + r")?([#?].*)?$")

def localise_links(soup, code):
    for a in soup.find_all("a", href=True):
        if a.get("hreflang"):
            continue
        m = PAGE_LINK.match(a["href"])
        if m:
            a["href"] = f"/{code}/" + (m.group(1) or "") + (m.group(2) or "")

def js_strings(code):
    """site/i18n/<code>.js: the texts site.js writes itself ({English: translation}), loaded before site.js"""
    en = json.load(open(os.path.join(HERE, "strings", "js-en.json"), encoding="utf-8"))
    path = os.path.join(HERE, "strings", f"js-{code}.json")
    tr = json.load(open(path, encoding="utf-8")) if os.path.exists(path) else {}
    table = {en[k]: tr[k] for k in en if tr.get(k, "").strip()}
    os.makedirs(os.path.join(SITE, "i18n"), exist_ok=True)
    open(os.path.join(SITE, "i18n", f"{code}.js"), "w", encoding="utf-8").write(
        "// made by cloud/i18n/build.py from i18n/strings/js-" + code + ".json - don't edit this file\n"
        "window.ECHO_T = " + json.dumps(table, ensure_ascii=False, indent=0, sort_keys=True) + ";\n")
    return len(en) - len(table)

def build(lang, en):
    code = lang["code"]
    path = os.path.join(HERE, "strings", f"{code}.json")
    tr = json.load(open(path, encoding="utf-8")) if os.path.exists(path) else {}
    missing = set()

    def T(text):
        t = text.strip()
        k = sid(t)
        if k in tr and tr[k].strip():
            return tr[k]
        if k in en:
            missing.add(k)
        return t

    for page in PAGES:
        src = open(os.path.join(SITE, page), encoding="utf-8").read()
        soup = soup_of(src)

        def el(e):
            old = inner(e).strip()
            new = T(old)
            if new != old:
                e.clear()
                for n in list(soup_of(new).contents):
                    e.append(n)

        def st(s):
            raw = str(s)
            new = T(raw)
            if new != raw.strip():
                lead, trail = raw[: len(raw) - len(raw.lstrip())], raw[len(raw.rstrip()):]
                s.replace_with(lead + new + trail)

        def at(e, a):
            e[a] = T(e[a])

        def me(m):
            m["content"] = T(m["content"])

        def js(s):
            try:
                s.string = json.dumps(json_replace(json.loads(s.string or "{}"), T), ensure_ascii=False)
            except ValueError:
                pass

        walk(soup, el, st, at, me, js)
        soup.html["lang"] = lang["hreflang"]
        soup.html["data-home"] = f"/{code}/"
        for s in soup.find_all("script", src="/site.js"):
            t = soup.new_tag("script", src=f"/i18n/{code}.js")
            s.insert_before(t)
            s.insert_before("\n")
        u = ORIGIN + lang_url(code, page)
        for l in soup.find_all("link", rel="canonical"):
            l["href"] = u
        for m in soup.find_all("meta", property="og:url"):
            m["content"] = u
        for m in soup.find_all("meta", property="og:locale"):
            m["content"] = lang["og"]
        localise_links(soup, code)
        html = str(soup)
        html = put_block(html, alternates(page), "head")
        html = put_block(html, lang_row(page, code), "langs")
        html = put_block(html, lang_pick(page, code), "pick")
        html = html.replace("<!-- seo: managed by cloud/site-src/seo.py, edit there -->",
                            "<!-- made by cloud/i18n/build.py from ../" + page + " - don't edit this file -->")
        os.makedirs(os.path.join(SITE, code), exist_ok=True)
        open(os.path.join(SITE, code, page), "w", encoding="utf-8").write(html)
    return missing

def english_pages():
    for page in PAGES:
        f = os.path.join(SITE, page)
        html = open(f, encoding="utf-8").read()
        new = put_block(put_block(html, alternates(page), "head"), lang_row(page, "en"), "langs")
        new = put_block(new, lang_pick(page, "en"), "pick")
        if new != html:
            open(f, "w", encoding="utf-8").write(new)
    # the English-only pages get the language button too (it leads to each language's homepage)
    for page in sorted(os.listdir(SITE)):
        if not page.endswith(".html") or page in PAGES:
            continue
        f = os.path.join(SITE, page)
        html = open(f, encoding="utf-8").read()
        if '<button class="themebtn"' not in html:
            continue
        new = put_block(html, lang_pick(page, "en"), "pick")
        if new != html:
            open(f, "w", encoding="utf-8").write(new)

def sitemap():
    f = os.path.join(SITE, "sitemap.xml")
    xml = open(f, encoding="utf-8").read()
    xml = re.sub(r"\n  <!-- i18n -->.*?<!-- /i18n -->", "", xml, flags=re.S)
    rows = []
    for page in PAGES:
        m = re.search(r"<url><loc>" + re.escape(ORIGIN + url_path(page)) + r"</loc><lastmod>([^<]+)</lastmod><priority>([^<]+)</priority>", xml)
        last, prio = (m.group(1), m.group(2)) if m else ("2026-11-29", "0.5")
        for l in LANGS:
            rows.append(f"  <url><loc>{ORIGIN}{lang_url(l['code'], page)}</loc><lastmod>{last}</lastmod><priority>{prio}</priority></url>")
    xml = xml.replace("</urlset>", "  <!-- i18n -->\n" + "\n".join(rows) + "\n  <!-- /i18n -->\n</urlset>")
    xml = re.sub(r"<loc>([^<]+)</loc><lastmod>[^<]+</lastmod>", lambda m: f"<loc>{m.group(1)}</loc><lastmod>{changed(m.group(1))}</lastmod>", xml)
    open(f, "w", encoding="utf-8").write(xml)

def url_file(url):
    """the file a sitemap address is served from (/ -> index.html, /da/ -> da/index.html, /features -> features.html)"""
    p = url[len(ORIGIN) + 1:]
    return os.path.join(SITE, (p + "index.html") if p == "" or p.endswith("/") else p + ".html")

def changed(url):
    """12 Dec 2026: a page's lastmod is the day its file last changed (git), today while it has changes not yet
    committed. They were written by hand and fell behind (most said 10 or 26 Nov); Google ignores lastmod dates
    that don't match the pages, and uses ones that do to come back sooner."""
    import datetime, subprocess
    f = url_file(url)
    def git(*a):
        return subprocess.run(["git", *a, "--", f], cwd=SITE, capture_output=True, text=True).stdout.strip()
    if not os.path.exists(f) or git("status", "--porcelain"):
        return datetime.date.today().isoformat()
    return git("log", "-1", "--format=%cs") or datetime.date.today().isoformat()

if __name__ == "__main__":
    en = json.load(open(os.path.join(HERE, "strings", "en.json"), encoding="utf-8"))
    english_pages()
    for l in LANGS:
        miss, jmiss = build(l, en), js_strings(l["code"])
        print(f"{l['code']}: {len(en) - len(miss)}/{len(en)} texts translated" + (f" ({len(miss)} still English)" if miss else "")
              + (f", site.js: {jmiss} still English" if jmiss else ""))
    # the cards Discord draws for the pages, in each page's own words
    sys.path.insert(0, os.path.join(HERE, "..", "tools"))
    import pagecards
    print(f"cards: {pagecards.write()} pages changed")
    sitemap()
