// The space an account has on top of its plan: 1 GB for every friend who came with its invite and stayed, 1 GB for having come
// with one (invites.js), at most 10. The one place that says how much; settle() in planstate.js adds it.
export const EXTRA_EACH = 1, EXTRA_MAX = 10;
export const extraGb = (u) => Math.min(EXTRA_MAX, (Number(u && u.invite_n) || 0) * EXTRA_EACH + (u && u.invite_own ? EXTRA_EACH : 0));
