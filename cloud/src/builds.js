// The newest Echo build for the admin page: which version it makes, which parts are done, and whether it came out. It's
// read from GitHub's open run list of the public repo and kept for a minute (statcache.js).
import { kept } from "./statcache.js";

const REPO = "https://api.github.com/repos/Resister0/echoclip";
/// the parts shown, in the order they run; "release" is the one that puts the version out
const PARTS = { windows: "Windows", linux: "Linux", flatpak: "Flatpak", "smoke-windows": "Windows test", "smoke-linux": "Linux test", release: "Release" };
const at = (s) => Math.floor(Date.parse(s || "") / 1000) || 0;

/// GitHub's run and its jobs -> what the page shows. "out" as soon as the release part is done: a test that runs on
/// after it can't take the version back.
export function state(run, jobs, version) {
  const by = new Map((jobs || []).map((j) => [j.name, j]));
  const parts = Object.entries(PARTS).filter(([k]) => by.has(k)).map(([k, name]) => {
    const j = by.get(k);
    return { name, s: j.status === "completed" ? (j.conclusion === "success" ? "done" : ["skipped", "cancelled"].includes(j.conclusion) ? "skipped" : "failed") : j.status === "in_progress" ? "running" : "waiting" };
  });
  const rel = by.get("release"), out = !!rel && rel.conclusion === "success";
  // stopped by hand: nothing broke. A part that failed before the stop still counts as failed
  const stopped = run.conclusion === "cancelled" && !parts.some((p) => p.s === "failed");
  const s = out ? "out" : run.status !== "completed" ? "building" : stopped ? "cancelled" : "failed";
  return { version, branch: String(run.head_branch || ""), state: s, since: at(run.run_started_at || run.created_at),
    done: out ? at(rel.completed_at) : s !== "building" ? at(run.updated_at) : 0, parts };
}

async function read(gh) {
  const j = async (u) => { const r = await gh(u); if (!r.ok) throw new Error(`GitHub answered ${r.status}`); return r.json(); };
  const run = ((await j(`${REPO}/actions/runs?per_page=10`)).workflow_runs || []).find((r) => r.name === "Build Echo");
  if (!run) return null;
  const [jobs, ver] = await Promise.all([
    j(`${REPO}/actions/runs/${run.id}/jobs?per_page=30`),
    gh(`${REPO}/contents/ci/version.txt?ref=${run.head_sha}`, "application/vnd.github.raw+json").then((r) => (r.ok ? r.text() : "")).catch(() => ""),
  ]);
  const v = (String(ver).match(/\d+\.\d+\.\d+(?:-[a-z]+\.\d+)?/) || [""])[0];
  return state(run, jobs.jobs, v);
}

/// the newest build with the age of this copy, or null (GitHub never answered, no build yet). The page gets the kept copy
/// at once and a fresh one is fetched after the answer, so it never waits for GitHub.
export async function lastBuild(env, ctx, ghFetch, nowS = Math.floor(Date.now() / 1000)) {
  const gh = async (u, accept = "application/vnd.github+json") => {
    const r = await ghFetch(env, u, accept);
    return !r.ok && env.GITHUB_TOKEN ? ghFetch(env, u, accept, false) : r;
  };
  try {
    const copy = await kept(env, ctx, "build", 50, () => read(gh), { nowS, tooOld: 30 * 86400 });
    return copy.v && { ...copy.v, age: copy.age };
  } catch (e) { console.log("builds:", e && e.message); return null; }
}
