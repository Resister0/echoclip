// Questions to the database that are asked at the same moment go there in one trip. D1 answers one question at a time and a
// Worker keeps only a few open, so ten asked side by side still took several trips of 30 to 50 ms each (22 Dec 2026).
//   const env = together(env0);  then ask as always: env.DB.prepare(...).bind(...).first() / .all()
// Make one for each request and never keep it: a Worker may not wait for an answer that belongs to another request.

/// env with a DB that collects. first() and all() are sent together, everything else goes out by itself as before
export function together(env) {
  const db = env.DB;
  if (db.real) return env;
  let wait = [];
  const send = async () => {
    const l = wait;
    wait = [];
    if (l.length > 1) {
      try {
        const r = await db.batch(l.map((q) => q.st));
        return l.forEach((q, i) => q.ok(r[i]));
      } catch (e) {
        // one bad question stops the whole trip (a table that isn't there yet): each one by itself then, so only that one fails
        console.log("together: one by one", e && e.message);
      }
    }
    for (const q of l) q.st.all().then(q.ok, q.no);
  };
  const ask = (st) => new Promise((ok, no) => { if (!wait.length) setTimeout(send, 0); wait.push({ st, ok, no }); });
  const wrap = (st) => ({
    bind: (...v) => wrap(st.bind(...v)),
    all: () => ask(st),
    first: async (col) => { const row = ((await ask(st)).results || [])[0] ?? null; return row && col ? row[col] ?? null : row; },
    run: () => st.run(),
    raw: (...v) => st.raw(...v),
  });
  // real = the database itself, for what is remembered per database (badgebook.js)
  return Object.create(env, { DB: { value: { real: db, prepare: (q) => wrap(db.prepare(q)), batch: (l) => db.batch(l), exec: (q) => db.exec(q) }, enumerable: true } });
}
