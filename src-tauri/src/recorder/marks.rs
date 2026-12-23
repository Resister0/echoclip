//! Marks on clips and long recordings: plain bookmarks and the typed marks auto-clips add (kind + label, e.g.
//! "death" / "Death"), their JSON in <thumbs>/<stem>.marks.json and the lines of a long recording's marks.txt.

use super::SEG;

/// A mark on a clip or a long recording: a plain bookmark (`k` and `l` empty) or the kind of moment an auto-clip
/// marked (`k` = icon kind such as "death" / "headshot", `l` = its label).
#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub t: f64,
    pub k: String,
    pub l: String,
}

impl Bookmark {
    pub fn plain(t: f64) -> Bookmark {
        Bookmark { t, k: String::new(), l: String::new() }
    }
    pub fn typed(t: f64, k: &str, l: &str) -> Bookmark {
        Bookmark { t, k: k.into(), l: l.into() }
    }
    /// Rounded to `dec` decimals. A plain bookmark saves as a bare number (clips saved before typed marks still
    /// open); a typed one as {"t":18.39,"k":"death","l":"Death"} in the same list.
    fn value(&self, dec: i32) -> serde_json::Value {
        let p = 10f64.powi(dec);
        let t = (self.t * p).round() / p;
        if self.k.is_empty() {
            serde_json::Number::from_f64(t).map_or(serde_json::Value::Null, serde_json::Value::Number)
        } else {
            serde_json::json!({ "t": t, "k": self.k, "l": self.l })
        }
    }
    fn from_value(v: &serde_json::Value) -> Option<Bookmark> {
        match v {
            serde_json::Value::Number(n) => Some(Bookmark::plain(n.as_f64()?)),
            serde_json::Value::Object(o) => {
                let t = o.get("t")?.as_f64()?;
                let k = o.get("k").and_then(|x| x.as_str()).unwrap_or("");
                let l = o.get("l").and_then(|x| x.as_str()).unwrap_or("");
                Some(if k.is_empty() { Bookmark::plain(t) } else { Bookmark::typed(t, k, l) })
            }
            _ => None,
        }
    }
    /// The list saved in <thumbs>/<stem>.marks.json.
    pub fn parse_list(json: &str) -> Vec<Bookmark> {
        serde_json::from_str::<serde_json::Value>(json)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .map(|a| a.iter().filter_map(Bookmark::from_value).collect())
            .unwrap_or_default()
    }
    pub fn list_json(marks: &[Bookmark]) -> String {
        serde_json::Value::Array(marks.iter().map(|m| m.value(2)).collect()).to_string()
    }
    /// One line of a long recording's marks.txt: plain = 18.390, typed = JSON {"t":18.39,"k":...,"l":...}.
    pub fn to_line(&self) -> String {
        if self.k.is_empty() {
            format!("{:.3}", self.t)
        } else {
            self.value(3).to_string()
        }
    }
    pub fn from_line(line: &str) -> Option<Bookmark> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        if line.starts_with('{') {
            serde_json::from_str::<serde_json::Value>(line).ok().and_then(|v| Bookmark::from_value(&v))
        } else {
            line.replace(',', ".").parse::<f64>().ok().map(Bookmark::plain)
        }
    }
}

/// Where bookmark presses and auto-clip marks (unix seconds) land in a recording, in seconds from its start. `ends` =
/// when each of its pieces was finished. A hole between two pieces (the recorder was paused or restarted) isn't in the
/// video, so it doesn't count. `left` = when the pieces were finished that had to be left out of the video.
pub(super) fn mark_times_of(ends: &[f64], left: &[f64], marks: &[Bookmark]) -> Vec<Bookmark> {
    let seg = SEG as f64;
    let mut at = 0.0;
    let mut spans: Vec<(f64, f64, f64)> = Vec::new(); // from, to (unix), to (in the video)
    for (i, &end) in ends.iter().enumerate() {
        let gap = if i == 0 { seg } else {
            // 23 Dec 2026: a single piece left out leaves a gap of just 4 s, which counted as video: later marks came 2 s late
            let out = left.iter().filter(|&&t| ends[i - 1] < t && t < end).count();
            end - ends[i - 1] - seg * out as f64
        };
        let len = if gap <= 0.0 { 0.0 } else if gap > seg * 2.0 { seg } else { gap };
        at += len;
        spans.push((end - len, end, at));
    }
    let mut out: Vec<Bookmark> = marks.iter().filter_map(|m| {
        let t = m.t;
        let &(from, to, at) = spans.iter().find(|s| t <= s.1)?;
        if spans.first().is_some_and(|f| t < f.0) {
            return None;
        }
        // pressed in a hole: the first picture after it
        Some(Bookmark { t: ((at - (to - t.max(from))) * 100.0).round() / 100.0, k: m.k.clone(), l: m.l.clone() })
    }).collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

#[cfg(test)]
mod mark_tests {
    use super::{mark_times_of, Bookmark};
    fn plain(ts: &[f64]) -> Vec<Bookmark> { ts.iter().map(|&t| Bookmark::plain(t)).collect() }
    fn times(ms: &[Bookmark]) -> Vec<f64> { ms.iter().map(|m| m.t).collect() }
    #[test]
    fn marks_follow_the_video() {
        // pieces of 2 s from 100 to 106, a hole, then 206 to 210
        let ends = [102.0, 104.0, 106.0, 208.0, 210.0];
        assert_eq!(times(&mark_times_of(&ends, &[], &plain(&[101.0, 105.5]))), vec![1.0, 5.5]);
        assert_eq!(times(&mark_times_of(&ends, &[], &plain(&[150.0, 207.0, 209.0]))), vec![6.0, 7.0, 9.0]);
        // before the first and after the last piece: not in the video
        assert!(mark_times_of(&ends, &[], &plain(&[50.0, 211.0])).is_empty());
        assert!(mark_times_of(&[], &[], &plain(&[1.0])).is_empty());
        // pieces that come a little late or early don't add up to a drift
        assert_eq!(times(&mark_times_of(&[102.0, 104.3, 106.0], &[], &plain(&[106.0]))), vec![6.0]);
    }
    #[test]
    fn a_left_out_piece_moves_no_mark() {
        // the piece that ended at 106 isn't in the video, whatever the file times wobble by
        for later in [107.998, 108.0, 108.002] {
            let ends = [102.0, 104.0, later, later + 2.0];
            assert_eq!(times(&mark_times_of(&ends, &[106.0], &plain(&[103.0, later + 1.0]))), vec![3.0, 7.0], "{later}");
        }
        // two in a row, and one at the edge of a pause
        assert_eq!(times(&mark_times_of(&[102.0, 108.0], &[104.0, 106.0], &plain(&[107.0]))), vec![3.0]);
        assert_eq!(times(&mark_times_of(&[102.0, 206.0], &[104.0], &plain(&[205.0]))), vec![3.0]);
    }
    #[test]
    fn marks_keep_their_kind_through_a_recording() {
        let ends = [102.0, 104.0, 106.0];
        let marks = vec![Bookmark::typed(101.0, "knock", "Knocked out"), Bookmark::plain(105.5)];
        let out = mark_times_of(&ends, &[], &marks);
        assert_eq!(out, vec![Bookmark::typed(1.0, "knock", "Knocked out"), Bookmark::plain(5.5)]);
    }
    #[test]
    fn bookmarks_roundtrip_and_keep_old_files() {
        // clips saved before typed marks: a plain list of numbers
        assert_eq!(Bookmark::parse_list("[18.39,18.9]"), vec![Bookmark::plain(18.39), Bookmark::plain(18.9)]);
        // mixed list: plain + typed, rounded to 2 decimals in the list JSON
        let list = vec![Bookmark::plain(18.396), Bookmark::typed(12.3456, "headshot", "Double head")];
        let json = Bookmark::list_json(&list);
        assert!(json.starts_with("[18.4,{"), "{json}");
        assert_eq!(Bookmark::parse_list(&json), vec![Bookmark::plain(18.4), Bookmark::typed(12.35, "headshot", "Double head")]);
        // recording lines: old plain lines and typed JSON lines in the same marks.txt
        assert_eq!(Bookmark::from_line("18.390"), Some(Bookmark::plain(18.39)));
        let b = Bookmark::typed(7.1234, "death", "Death");
        let line = b.to_line();
        assert!(line.starts_with('{') && line.contains("\"death\"") && line.contains("\"Death\""), "{line}");
        assert_eq!(Bookmark::from_line(&line), Some(Bookmark::typed(7.123, "death", "Death")));
        assert_eq!(Bookmark::from_line(""), None);
        assert!(Bookmark::parse_list("not json").is_empty());
    }
}
