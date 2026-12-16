// Which address an update downloads from (16 Dec 2026).
// "latest" is deleted and made again at every publish, so an update offered a moment before a publish downloaded the
// NEW file (or nothing, while it was gone) and failed its signature check with the OLD signature. A Stable release's
// Windows installer is also kept at releases/download/v<version>/, which a publish never touches - but only when that
// copy was made by the same run as the signature: the release job says so ("fixed": true). A second run of the same
// version keeps the first run's copy (other bytes, other signature), and says false; so does a run whose copy failed.

/// files the fixed copy v<version> holds that the updater downloads (ci/public-build.yml "Fixed copy of this version")
export const FIXED_FILES = ["Echo-Setup.exe"];

/// the release push's "fixed" field: true only for Stable and only when the job said it made the copy in this run
export function fixedFlag(body, channel) {
  return channel === "stable" && body !== null && typeof body === "object" && body.fixed === true;
}

/// the download address for `file` of the release `rel` (version `version`) in the public repo `repo`
export function updateUrl(rel, file, version, repo) {
  const a = ((rel && rel.assets) || []).find((x) => x.name === file);
  const moving = a ? a.browser_download_url : "";
  if (rel && rel.fixed === true && /^\d+\.\d+\.\d+$/.test(String(version || "")) && FIXED_FILES.includes(file) && repo) {
    return `https://github.com/${repo}/releases/download/v${version}/${encodeURIComponent(file)}`;
  }
  return moving;
}
