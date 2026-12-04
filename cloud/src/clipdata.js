// Video data for search engines on a public clip's page (schema.org VideoObject), so a clip someone chose to make
// public can show up as a video in search, with Echo named as what recorded it. Private share links get none: they
// are only for whoever has the link.
import { isPublic } from "./social.js";

const iso = (secs) => new Date((secs || 0) * 1000).toISOString();
// ISO 8601 length, "PT1M5S"
const len = (secs) => {
  const s = Math.max(1, Math.round(secs || 0));
  return `PT${s >= 60 ? `${Math.floor(s / 60)}M` : ""}${s % 60 ? `${s % 60}S` : ""}`;
};

/// the <script> for a clip page, or "" for a clip that isn't public
/// page: {name, link, video, picture, desc, game}
export function clipVideoData(row, page) {
  if (!isPublic(row)) return "";
  const v = {
    "@context": "https://schema.org", "@type": "VideoObject",
    name: page.name, description: page.desc, url: page.link, contentUrl: page.video, thumbnailUrl: page.picture,
    uploadDate: iso(row.public_at || row.created),
  };
  if (row.dur) v.duration = len(row.dur);
  if (row.w && row.h) { v.width = row.w; v.height = row.h; }
  if (page.game) v.about = { "@type": "VideoGame", name: page.game };
  if (row.views > 0) v.interactionStatistic = { "@type": "InteractionCounter", interactionType: { "@type": "WatchAction" }, userInteractionCount: row.views };
  // "<" can't end the script early: the clip's name is typed by its owner
  return `<script type="application/ld+json">${JSON.stringify(v).replace(/</g, "\\u003c")}</script>`;
}
