"""Shared by extract.py and build.py: which parts of a page get translated.

A segment = the inner HTML of the outermost element whose content is text plus inline tags only (a, strong, code...),
so a sentence with a link in it stays one piece. Also: some attributes (alt, aria-label, title, placeholder), the
meta description / og texts, <title>, and the visible strings inside JSON-LD (FAQ questions + answers).
29 Nov 2026.
"""
import hashlib, json, re
from bs4 import BeautifulSoup, NavigableString, Comment, Tag

INLINE = {"a", "strong", "em", "b", "i", "span", "br", "code", "kbd", "small", "sup", "sub", "abbr", "mark", "s", "u",
          "img", "wbr", "time", "q", "cite", "bdi"}
SKIP = {"script", "style", "svg", "noscript", "template", "pre", "math", "canvas", "video", "audio", "iframe"}
ATTRS = ["alt", "aria-label", "title", "placeholder", "data-tip"]
META = {"description", "og:title", "og:description", "og:image:alt", "twitter:title", "twitter:description"}
JSONLD_KEYS = {"name", "text", "description", "featureList"}
# brand words etc. that stay as they are on their own
KEEP = {"Echo", "EchoClip", "Echo Cloud", "Echo Premium", "Medal", "Discord", "GitHub", "Windows", "Linux", "Flatpak", "AppImage", "Sonela"}

def sid(text):
    return hashlib.sha1(text.encode()).hexdigest()[:10]

# sizes, product names and the like stay as they are
UNITS = re.compile(r"^[~≈]?[\d.,\s%+x×-]*(MB|GB|TB|KB|CPU|GPU|FPS|fps|kbps|s|ms|h|min)?$")
NAMES = KEEP | {"MEGA", "Filen", "pCloud", "Google Drive", "OneDrive", "Dropbox", "WebDAV", "SFTP", "S3", "NAS", "GPL-3.0",
                "Rust", "Slint", "mpv", "FFmpeg", "NVIDIA", "AMD", "Intel", "Steam Deck", "Bazzite", "Nobara", "Fedora",
                "Ubuntu", "KDE Plasma", "GNOME", "Aimdot", "Lasso", "sonela.app", "echoclip.link", "OBS", "Outplayed",
                "SteelSeries Moments", "ShadowPlay", "AV1", "H.264", "HEVC", "Wayland", "X11", "Medal.tv"}

def worth(text):
    t = re.sub(r"<[^>]+>", "", text).strip()
    return len(re.findall(r"[A-Za-z]", t)) >= 2 and t not in NAMES and not UNITS.match(t)

def soup_of(html):
    return BeautifulSoup(html, "html.parser")

def _inline_only(el):
    for d in el.descendants:
        if isinstance(d, Tag) and d.name not in INLINE:
            return False
    return True

def _has_text(el):
    return any(isinstance(s, NavigableString) and not isinstance(s, Comment) and s.strip() for s in el.descendants)

def inner(el):
    return el.decode_contents()

def walk(soup, fn_el, fn_str, fn_attr, fn_meta, fn_json):
    """Calls fn_el(el) for element segments, fn_str(navstring) for bare text between blocks, fn_attr(el, attr),
    fn_meta(tag), fn_json(script)."""
    head = soup.head
    if head:
        if head.title and head.title.string:
            fn_el(head.title)
        for m in head.find_all("meta"):
            if (m.get("name") in META or m.get("property") in META) and m.get("content"):
                fn_meta(m)
    for s in soup.find_all("script", type="application/ld+json"):
        fn_json(s)
    body = soup.body or soup

    def rec(el):
        for c in list(el.children):
            if isinstance(c, Comment):
                continue
            if isinstance(c, NavigableString):
                if c.strip() and worth(str(c)):
                    fn_str(c)
                continue
            if not isinstance(c, Tag) or c.name in SKIP:
                continue
            for a in ATTRS:
                if c.get(a) and worth(c[a]):
                    fn_attr(c, a)
            if c.get("translate") == "no":
                continue
            if _inline_only(c) and _has_text(c):
                if worth(inner(c)):
                    fn_el(c)
                # attributes inside the inline content (img alt...)
                for d in c.find_all(True):
                    for a in ATTRS:
                        if d.get(a) and worth(d[a]):
                            fn_attr(d, a)
                continue
            rec(c)
    rec(body)

def json_strings(obj, out):
    """visible strings of JSON-LD (FAQ etc.), by key"""
    if isinstance(obj, dict):
        for k, v in obj.items():
            if isinstance(v, str) and k in JSONLD_KEYS and worth(v) and " " in v:
                out.append(v)
            else:
                json_strings(v, out)
    elif isinstance(obj, list):
        for v in obj:
            json_strings(v, out)

def json_replace(obj, tr):
    if isinstance(obj, dict):
        return {k: (tr(v) if isinstance(v, str) and k in JSONLD_KEYS else json_replace(v, tr)) for k, v in obj.items()}
    if isinstance(obj, list):
        return [json_replace(v, tr) for v in obj]
    return obj
