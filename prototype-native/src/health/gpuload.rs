//! How busy Echo keeps the graphics card, for the log: which part of the card (3D, video encode, ...) and who, Echo itself, the
//! recorder's ffmpeg or a job like an upload's smaller copy. "Echo uses 60 % of my GPU" couldn't be answered from a log before, it only had
//! the graphics memory (28 Dec 2026). Next to it how often the window was drawn, which tells a busy window from a busy recorder.
//! Windows only, once a minute, with the same kernel call Task Manager's GPU columns come from: how long each part of the card worked for a
//! process. As there, the share is of the card at the speed it runs at right now: a card that rests shows more for the same work.
//! A program that ended within the minute isn't in it. Only for the log, not part of the numbers Echo sends.
//! perf.rs takes the readings, gpumem.rs has the list of cards.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// a process: (id, start time as perf.rs has it, who it is in the log)
pub type Proc = (u32, u64, &'static str);

/// how long one part of a card has worked for a process so far
#[derive(Clone, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Ran {
    pid: u32,
    start: u64,
    who: &'static str,
    /// the card, and the part of it
    node: (u64, u32),
    engine: &'static str,
    /// in 100 ns
    time: u64,
}

#[derive(Clone, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Reading {
    when: Instant,
    /// the same moment in the ticks of the start times
    at: u64,
    procs: Vec<(u32, u64)>,
    ran: Vec<Ran>,
}

/// % of the time a part of the card worked, by who and part. A card has several parts of one kind: the busiest counts, as in Task Manager
type Load = BTreeMap<(&'static str, &'static str), f64>;

fn used(prev: &Reading, now: &Reading, secs: f64) -> Load {
    let mut by_node: BTreeMap<(&str, &str, (u64, u32)), u64> = BTreeMap::new();
    for r in &now.ran {
        let before = prev.ran.iter().find(|p| (p.pid, p.start, p.node) == (r.pid, r.start, r.node)).map(|p| p.time);
        let d = match before {
            Some(t) => r.time.saturating_sub(t),
            // it hadn't used this part yet, or it is new: all of it is from this minute
            None if prev.procs.contains(&(r.pid, r.start)) || r.start >= prev.at => r.time,
            // it couldn't be read the last time: it counts from the next minute on
            None => 0,
        };
        *by_node.entry((r.who, r.engine, r.node)).or_default() += d;
    }
    let mut out = Load::new();
    for ((who, engine, _), t) in by_node {
        let pct = (t as f64 / 1e7 / secs.max(1.0) * 100.0).min(100.0);
        let e = out.entry((who, engine)).or_default();
        *e = e.max(pct);
    }
    out
}

/// the window was drawn once more
pub fn drew() {
    DRAWN.fetch_add(1, Ordering::Relaxed);
}
static DRAWN: AtomicU32 = AtomicU32::new(0);

/// the minutes since the last line in the log
#[derive(Default)]
struct Sum {
    /// minutes, and those the card could be read in
    n: u32,
    read: u32,
    /// sum and busiest minute
    load: BTreeMap<(&'static str, &'static str), (f64, f64)>,
    drawn: (f64, f64),
}
static SUM: Mutex<Option<Sum>> = Mutex::new(None);

impl Sum {
    fn add(&mut self, load: Option<Load>, drawn: f64) {
        self.n += 1;
        self.drawn = (self.drawn.0 + drawn, self.drawn.1.max(drawn));
        let Some(load) = load else { return };
        self.read += 1;
        for (k, pct) in load {
            let e = self.load.entry(k).or_default();
            *e = (e.0 + pct, e.1.max(pct));
        }
    }

    /// "Echo 3D 2 % (busiest minute 8), video encode 9 % (12); jobs video encode 40 % (71); window drawn 12 times a second (118)"
    fn line(&self) -> String {
        let mut parts: Vec<String> = vec![];
        for who in WHO {
            let mine: Vec<(&str, f64, f64)> = self.load.iter().filter(|(k, v)| k.0 == who && v.1 >= 0.5).map(|(k, v)| (k.1, v.0 / self.read.max(1) as f64, v.1)).collect();
            if !mine.is_empty() {
                let of: Vec<String> = mine.iter().map(|(e, avg, top)| format!("{e} {avg:.0} % ({top:.0})")).collect(); // English for everybody
                parts.push(format!("{who} {}", of.join(", ")));
            }
        }
        if parts.is_empty() && self.read > 0 {
            parts.push("under 1 %".into()); // English for everybody
        }
        parts.push(format!("window drawn {:.0} times a second ({:.0})", self.drawn.0 / self.n.max(1) as f64, self.drawn.1)); // English for everybody
        parts.join("; ")
    }
}

/// the names perf.rs gives
pub const WHO: [&str; 3] = ["Echo", "recorder", "jobs"];

/// one more minute; `now` = None: this PC can't say (Linux)
pub fn minute(prev: Option<&Reading>, now: Option<&Reading>, secs: f64) {
    let load = prev.zip(now).map(|(p, n)| used(p, n, n.when.duration_since(p.when).as_secs_f64()));
    let drawn = DRAWN.swap(0, Ordering::Relaxed) as f64 / secs.max(1.0);
    SUM.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Sum::default).add(load, drawn);
}

/// the first minute isn't measured
pub fn skip() {
    DRAWN.store(0, Ordering::Relaxed);
}

/// for the log every ten minutes; starts over
pub fn take() -> String {
    SUM.lock().unwrap_or_else(|e| e.into_inner()).take().map(|s| s.line()).unwrap_or_default()
}

/// for a log that is sent before the ten minutes are over: "4 min: ..."
pub fn so_far() -> String {
    SUM.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|s| s.n > 0).map(|s| format!("{} min: {}", s.n, s.line())).unwrap_or_default() // English for everybody
}

#[cfg(not(windows))]
pub fn read(_procs: &[Proc], _at: u64) -> Option<Reading> {
    None
}

#[cfg(windows)]
pub fn read(procs: &[Proc], at: u64) -> Option<Reading> {
    use windows_sys::Wdk::Graphics::Direct3D::*;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION};
    let cards = crate::gpumem::Cards::now()?;
    let mut r = Reading { when: Instant::now(), at, procs: vec![], ran: vec![] };
    for &(pid, start, who) in procs {
        // SAFETY: the handle is only for asking, and closed below.
        let h = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid) };
        if h.is_null() {
            continue;
        }
        r.procs.push((pid, start));
        for card in &cards.0 {
            let ask = |what, node: u32| {
                // SAFETY: a zeroed question with the process handle opened above; the call only fills in the answer, which belongs to `what`.
                unsafe {
                    let mut s: D3DKMT_QUERYSTATISTICS = std::mem::zeroed();
                    (s.Type, s.AdapterLuid, s.hProcess) = (what, card.AdapterLuid, h);
                    s.Anonymous.QueryProcessNode.NodeId = node;
                    (D3DKMTQueryStatistics(&raw mut s) >= 0).then_some(s.QueryResult)
                }
            };
            // a card this process never used answers with an error
            let Some(a) = ask(D3DKMT_QUERYSTATISTICS_PROCESS_ADAPTER, 0) else { continue };
            // SAFETY: the answer to PROCESS_ADAPTER is ProcessAdapterInformation, to PROCESS_NODE ProcessNodeInformation.
            let nodes = unsafe { a.ProcessAdapterInformation.NodeCount }.min(64);
            for node in 0..nodes {
                let Some(n) = ask(D3DKMT_QUERYSTATISTICS_PROCESS_NODE, node) else { continue };
                // SAFETY: as above.
                let time = unsafe { n.ProcessNodeInformation.RunningTime }.max(0) as u64;
                if time > 0 {
                    let luid = (card.AdapterLuid.HighPart as u32 as u64) << 32 | card.AdapterLuid.LowPart as u64;
                    r.ran.push(Ran { pid, start, who, node: (luid, node), engine: engine(card.hAdapter, luid, node), time });
                }
            }
        }
        // SAFETY: opened above, closed once.
        unsafe { CloseHandle(h) };
    }
    (!r.procs.is_empty()).then_some(r)
}

/// what a part of the card is for; asked once
#[cfg(windows)]
fn engine(card: u32, luid: u64, node: u32) -> &'static str {
    use windows_sys::Wdk::Graphics::Direct3D::*;
    static KNOWN: Mutex<BTreeMap<(u64, u32), &'static str>> = Mutex::new(BTreeMap::new());
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()).entry((luid, node)).or_insert_with(|| {
        // SAFETY: `card` is an open handle from Cards; the answer goes into `m`, whose size is given.
        let kind = unsafe {
            let mut m: D3DKMT_NODEMETADATA = std::mem::zeroed();
            m.NodeOrdinalAndAdapterIndex = node;
            let mut q = D3DKMT_QUERYADAPTERINFO {
                hAdapter: card,
                Type: KMTQAITYPE_NODEMETADATA,
                pPrivateDriverData: &raw mut m as *mut _,
                PrivateDriverDataSize: std::mem::size_of::<D3DKMT_NODEMETADATA>() as u32,
            };
            if D3DKMTQueryAdapterInfo(&mut q) >= 0 { m.NodeData.EngineType } else { DXGK_ENGINE_TYPE_OTHER }
        };
        match kind {
            DXGK_ENGINE_TYPE_3D => "3D",
            DXGK_ENGINE_TYPE_VIDEO_DECODE => "video decode", // English for everybody
            DXGK_ENGINE_TYPE_VIDEO_ENCODE => "video encode", // English for everybody
            DXGK_ENGINE_TYPE_VIDEO_PROCESSING => "video processing", // English for everybody
            DXGK_ENGINE_TYPE_COPY => "copy",
            _ => "other",
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ticks: u64, ran: &[(u32, u64, &'static str, u32, &'static str, f64)]) -> Reading {
        Reading {
            when: Instant::now(),
            at: ticks,
            procs: ran.iter().map(|r| (r.0, r.1)).collect(),
            ran: ran.iter().map(|&(pid, start, who, node, engine, s)| Ran { pid, start, who, node: (1, node), engine, time: (s * 1e7) as u64 }).collect(),
        }
    }

    #[test]
    fn only_what_the_card_did_in_this_minute_counts() {
        let old = at(1000, &[(1, 10, "Echo", 0, "3D", 500.0), (1, 10, "Echo", 5, "video encode", 100.0)]);
        let new = at(1600, &[
            (1, 10, "Echo", 0, "3D", 506.0),
            (1, 10, "Echo", 5, "video encode", 112.0),
            // a part Echo hadn't used before, and two copies on the same encoder that started meanwhile
            (1, 10, "Echo", 2, "video decode", 3.0),
            (7, 1100, "jobs", 5, "video encode", 20.0),
            (8, 1200, "jobs", 5, "video encode", 16.0),
            // ran before, but couldn't be read then: its hours aren't this minute's
            (9, 20, "jobs", 0, "3D", 9000.0),
        ]);
        let l = used(&old, &new, 60.0);
        let pct = |w, e| l.get(&(w, e)).map(|p| p.round());
        assert_eq!((pct("Echo", "3D"), pct("Echo", "video encode"), pct("Echo", "video decode")), (Some(10.0), Some(20.0), Some(5.0)));
        assert_eq!((pct("jobs", "video encode"), pct("jobs", "3D")), (Some(60.0), Some(0.0)));
    }

    #[test]
    fn a_card_with_two_encoders_shows_the_busier_one() {
        let old = at(0, &[(1, 0, "Echo", 5, "video encode", 0.0), (1, 0, "Echo", 6, "video encode", 0.0)]);
        let new = at(600, &[(1, 0, "Echo", 5, "video encode", 6.0), (1, 0, "Echo", 6, "video encode", 30.0)]);
        assert_eq!(used(&old, &new, 60.0).into_values().map(f64::round).collect::<Vec<_>>(), [50.0]);
    }

    #[test]
    fn the_line_names_who_and_what() {
        let mut s = Sum::default();
        s.add(Some(Load::from([(("Echo", "3D"), 2.0), (("Echo", "video encode"), 10.0), (("jobs", "video encode"), 60.0), (("jobs", "copy"), 0.2)])), 4.0);
        s.add(Some(Load::from([(("Echo", "3D"), 6.0), (("Echo", "video encode"), 10.0)])), 120.0);
        assert_eq!(s.line(), "Echo 3D 4 % (6), video encode 10 % (10); jobs video encode 30 % (60); window drawn 62 times a second (120)");
        // Linux: only the window. A card that has nothing to do says that
        let (mut l, mut w) = (Sum::default(), Sum::default());
        l.add(None, 0.0);
        w.add(Some(Load::new()), 0.0);
        assert_eq!((l.line().as_str(), w.line().as_str()), ("window drawn 0 times a second (0)", "under 1 %; window drawn 0 times a second (0)"));
    }

    /// this PC: whatever it has, the answer is sane
    #[cfg(windows)]
    #[test]
    fn the_card_can_be_asked() {
        let me = [(std::process::id(), 0, "Echo")];
        if let (Some(a), Some(b)) = (read(&me, 0), read(&me, 0)) {
            assert!(used(&a, &b, 60.0).values().all(|p| (0.0..=100.0).contains(p)));
        }
        assert!(read(&[], 0).is_none());
    }
}
