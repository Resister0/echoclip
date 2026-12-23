// The comment wall on a profile page. Its comments live in the same table as clip comments, at "@" + the owner's user
// id, so reports, the word list, moderators' hiding, blocks and deleting an account work the same for both.
// The owner picks who can write: nobody (the wall is off, the start), people they follow, or everybody.
import { addComment, commentList, withStop } from "./social.js";

/// profiles.wall: 0 = off, 1 = everybody, 2 = people I follow
export const WALL_COLUMNS = [["wall", "INTEGER NOT NULL DEFAULT 0"]];
export const WALL_MODES = { off: 0, all: 1, follow: 2 };
const bad = (error, status = 400, extra = {}) => ({ error, status, ...extra });

/// "off" / "all" / "follow" -> the number kept, or null for anything else
export function wallMode(v) {
  return Object.prototype.hasOwnProperty.call(WALL_MODES, v) ? WALL_MODES[v] : null;
}
/// may `writer` write on a wall with `mode` that belongs to `owner`? `follows` = the owner follows the writer
export function mayPost(mode, owner, writer, follows) {
  if (!mode) return false;
  if (writer === owner) return true;
  return mode === 1 || (mode === 2 && follows);
}

const wallOf = (env, handle) => env.DB.prepare("SELECT user_id, handle, wall FROM profiles WHERE handle = ?").bind(handle).first();
const follows = async (env, owner, writer) => !!(await env.DB.prepare("SELECT 1 AS x FROM follows WHERE follower = ? AND followee = ?").bind(owner, writer).first());

/// GET /u/<name>/wall: the comments, and whether the one asking may write
export async function wallTalk(env, handle, user, lapsed = false) {
  const p = await wallOf(env, handle);
  if (!p) return bad("gone", 404);
  const owner = !!user && user.id === p.user_id;
  if (!p.wall) return { talk: false, owner, comments: [] };
  const can = !!user && mayPost(p.wall, p.user_id, user.id, p.wall === 2 && !owner ? await follows(env, p.user_id, user.id) : false);
  const out = await withStop(env, user, p.user_id, { talk: true, owner, who: p.wall === 2 ? "follow" : "all", can }, lapsed);
  return { ...out, comments: await commentList(env, `@${p.user_id}`, user, p.user_id) };
}

/// POST /u/<name>/wall { text, parent }
export async function wallWrite(env, user, handle, b, allow) {
  const p = await wallOf(env, handle);
  if (!p || !p.wall) return bad("This wall is closed", 404);
  const ok = mayPost(p.wall, p.user_id, user.id, p.wall === 2 && user.id !== p.user_id ? await follows(env, p.user_id, user.id) : false);
  if (!ok) return bad(`Only people @${p.handle} follows can write here`, 403);
  return addComment(env, user, `@${p.user_id}`, p.user_id, b, allow);
}
