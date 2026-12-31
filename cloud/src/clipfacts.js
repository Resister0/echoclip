// The line "Recorded in 2560×1440 · 120 FPS · 45 Mbps" on a clip's share page. Echo reads the numbers from the clip on
// the PC (recorder/shares.rs). The link itself may play a smaller copy, so the line says how the clip was recorded, not
// what the page plays. Links made before 2.0.57 (16 Dec 2026) only have the size.
export const FACT_COLUMNS = [["fps", "INTEGER NOT NULL DEFAULT 0"], ["kbps", "INTEGER NOT NULL DEFAULT 0"]];

const whole = (v, max) => { const n = Math.round(Number(v)); return n > 0 && n <= max ? n : 0; };

/// what Echo sent with the link; 0 = not sent, or not a number that makes sense
export const factsFrom = (b) => ({ fps: whole(b.fps, 1000), kbps: whole(b.kbps, 2_000_000) });

/// The logo the page lays over the video: "link", "echo" or none. An edit and a montage have it in the picture already, so on their pages it
/// stood twice. Echo from 2.0.70 on looks in the file and says so (`wm_seen`); for an older one the name has to do (30 Dec 2026).
export const logoInside = (title) => /\(edit|^montage /i.test(title);
export function logoFrom(b) {
  const wm = b.wm === "kimbo" ? "link" : b.wm === "echo" || b.wm === "link" ? b.wm : null;
  return b.wm_seen !== true && logoInside(String(b.title || "")) ? null : wm;   // OLD-ECHO before 2.0.70: goes by the name
}

export function recordedIn(row) {
  const mbps = (row.kbps || 0) / 1000;
  const parts = [
    row.w > 0 && row.h > 0 ? `${row.w}×${row.h}` : "",
    row.fps > 0 ? `${row.fps} FPS` : "",
    mbps > 0 ? `${mbps < 10 ? Math.max(0.1, Math.round(mbps * 10) / 10) : Math.round(mbps)} Mbps` : "",
  ].filter(Boolean);
  return parts.length ? `Recorded in ${parts.join(" · ")}` : "";
}

/// the same facts on their own line under the views (21 Dec 2026: as one line of text they ran far to the right), a quiet line of their own; "" = none
export function recChips(row) {
  const line = recordedIn(row);
  if (!line) return "";
  const parts = line.replace(/^Recorded in /, "").split(" · ");
  return `<span class="rec" title="${line}">${parts.map((p) => `<span>${p}</span>`).join("")}</span>`;
}
