// The number in a picture's address (?v=...). Browsers keep every address for a year, so a number may never come back
// with another picture behind it: the time of the upload, not a count. A count began at 1 again after "Remove", and the
// next uploads showed the pictures the browser still had for 1, 2, 3 (20 Dec 2026).

/// The number for a new picture; `old` = the one it replaces (two uploads in one second still differ)
export const picNo = (old, t = Date.now()) => Math.max(Math.floor(t / 1000), (Number(old) || 0) + 1);
