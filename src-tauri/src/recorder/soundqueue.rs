//! One turn of a sound source (desktop, microphone, an app) in the recorder's sound loop: what waits in its queue goes into
//! this turn's piece. The loop comes round every 10 ms, but a game that keeps every core busy lets it run only about three
//! times a second (a Valorant clip on a player's PC, 24 Dec 2026). The queue was cut to 300 ms at each turn, so a turn that
//! came 330-500 ms after the last one lost the rest: 88 holes of 10-200 ms in half a minute. Now a slow turn keeps what it
//! needs itself and 300 ms on top. Turns up to 150 ms lose nothing the old way and are handled exactly as before, so nothing
//! changes on a PC that keeps up (a test compares the two).
//! What a capture itself loses can't be saved here: the queues hold 2 s (audio.rs `cap_queue`), Windows holds 100 ms for an
//! app's own sound (winutil.rs) and its thread has normal priority.

use std::collections::VecDeque;

/// Adds the waiting sound to `into` at volume `v`. `prime` = the samples that wait before a source starts to play (Windows
/// hands sound over in bursts), `most` = what may wait, `ch` = channels.
/// Gives back how many samples were skipped to catch up.
pub(super) fn play(q: &mut VecDeque<f32>, v: f32, into: &mut [f32], primed: &mut bool, prime: usize, most: usize, ch: usize) -> usize {
    let slow = into.len() > most / 2;
    let over = q.len().saturating_sub(if slow { into.len() + most } else { most });
    q.drain(..over);
    let starts = !*primed;
    if starts {
        if q.len() < prime.min(most / 2) {
            return 0; // still filling: silence
        }
        *primed = true;
    }
    // A sound card whose clock runs a little fast fills this queue within minutes, and from then on every clip had its
    // sound that much after the picture (Windows, Dec 2026). Sound waiting longer than needed is skipped a few samples at
    // a time, too little to hear.
    let skip = super::audio::backlog_skip(q.len(), into.len(), prime, ch);
    q.drain(..skip);
    // In a slow turn a source that starts leaves its 40 ms waiting: played to the last sample, each slow turn after it had a
    // small hole.
    let had = if slow && starts { q.len().saturating_sub(prime) / ch.max(1) * ch.max(1) } else { q.len() };
    let k = had.min(into.len());
    // The sound goes to the end of the piece, so it lines up with "now". Only one that was playing and stops within a slow
    // turn goes on where it was: at the end, the last bit of a message's ping came a whole turn later than the rest. Not
    // after a freeze: the queues keep only the newest 2 s, and those belong at the end.
    let at = if slow && !starts && into.len() <= 3 * most { 0 } else { into.len() - k };
    for (x, s) in into[at..].iter_mut().zip(q.drain(..k)) { *x += s * v; }
    // only when the queue runs completely dry it waits for 40 ms again
    if q.is_empty() { *primed = false; }
    skip
}

#[cfg(test)]
mod tests {
    use super::play;
    use std::collections::VecDeque;

    const CH: usize = 2;
    const MS: usize = 48 * CH; // samples in a millisecond
    const PRIME: usize = 40 * MS;
    const MOST: usize = 300 * MS;

    /// The loop's turns come `turns` ms apart, a source delivers a 1 all the time in 10 ms packets. Milliseconds of silence
    /// in the sound after the first second.
    fn holes(turns: &[usize]) -> usize {
        let (mut q, mut primed, mut out) = (VecDeque::new(), false, Vec::new());
        let (mut now, mut sent) = (0, 0);
        for t in turns {
            now += t;
            while sent + 10 <= now { q.extend(std::iter::repeat_n(1.0f32, 10 * MS)); sent += 10; }
            let mut piece = vec![0.0f32; t * MS];
            play(&mut q, 1.0, &mut piece, &mut primed, PRIME, MOST, CH);
            out.extend(piece);
        }
        out[1000 * MS..].iter().filter(|x| **x == 0.0).count() / MS
    }

    #[test]
    fn a_loop_that_seldom_gets_a_turn_keeps_all_the_sound() {
        // the distances measured in the player's clip
        let clip: Vec<usize> = [343, 363, 330, 505, 334, 364, 330, 348, 322, 430, 333, 365, 698, 447, 329].repeat(6);
        assert_eq!(holes(&clip), 0);
        // slow from the first turn, and slow after a calm start
        assert_eq!(holes(&[335; 60]), 0);
        assert_eq!(holes(&[vec![10; 300], vec![1500; 5], vec![10; 100], vec![410; 20]].concat()), 0);
        assert_eq!(holes(&[10; 500]), 0, "as always");
        // slow and normal turns in any order
        let mut seed = 3u32;
        for _ in 0..20 {
            let mixed: Vec<usize> = (0..400).map(|_| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; [10, 10, 10, 45, 80, 335, 500][seed as usize % 7] }).collect();
            assert_eq!(holes(&[vec![10; 100], mixed].concat()), 0);
        }
    }

    #[test]
    fn what_waited_too_long_still_goes() {
        let (mut q, mut primed) = (VecDeque::from(vec![1.0f32; 2000 * MS]), true);
        let mut piece = vec![0.0f32; 10 * MS];
        play(&mut q, 0.5, &mut piece, &mut primed, PRIME, MOST, CH);
        assert!(q.len() <= MOST, "{} ms still waiting", q.len() / MS);
        assert!(piece.iter().all(|x| *x == 0.5), "at the source's volume");
    }

    #[test]
    fn a_source_that_starts_or_stops_waits_for_40_ms() {
        let (mut q, mut primed) = (VecDeque::from(vec![1.0f32; 30 * MS]), false);
        let mut piece = vec![0.0f32; 10 * MS];
        play(&mut q, 1.0, &mut piece, &mut primed, PRIME, MOST, CH);
        assert!(!primed && piece.iter().all(|x| *x == 0.0) && q.len() == 30 * MS, "still filling");
        q.extend(vec![1.0f32; 10 * MS]);
        play(&mut q, 1.0, &mut piece, &mut primed, PRIME, MOST, CH);
        assert!(primed && piece.iter().all(|x| *x == 1.0) && q.len() == 30 * MS);
        // the app goes quiet, then it waits again. Its last sound: at the end of a turn that came in time, as always,
        // and right after the sound before it in a slow one
        for (turn, at) in [(100, 70), (200, 0)] {
            let (mut q, mut primed) = (q.clone(), primed);
            let mut long = vec![0.0f32; turn * MS];
            play(&mut q, 1.0, &mut long, &mut primed, PRIME, MOST, CH);
            assert!(!primed && long.iter().enumerate().all(|(i, x)| (*x == 1.0) == (at * MS..(at + 30) * MS).contains(&i)), "a turn of {turn} ms");
        }
    }

    /// Windows sends nothing while an app is quiet, so a ping comes on its own. Wherever it falls between slow turns, it
    /// comes out whole, in one piece, once, and not later than such a turn plus the 40 ms.
    #[test]
    fn a_ping_between_slow_turns_stays_in_one_piece() {
        for turn in [160usize, 335, 700] {
            for from in (1000..1000 + turn).step_by(10) {
                for long in [40usize, 100, 450] {
                    let (mut q, mut state, mut out, mut now, mut sent) = (VecDeque::new(), false, Vec::new(), 0, 0);
                    while now < 1000 + 6 * turn + 2 * long {
                        now += turn;
                        while sent + 10 <= now {
                            if sent >= from && sent < from + long { q.extend((0..10 * MS).map(|i| ((sent - from) * MS + i + 1) as f32)); }
                            sent += 10;
                        }
                        let mut piece = vec![0.0f32; turn * MS];
                        play(&mut q, 1.0, &mut piece, &mut state, PRIME, MOST, CH);
                        out.extend(piece);
                    }
                    let at = out.iter().position(|x| *x != 0.0).unwrap();
                    assert!((0..long * MS).all(|i| out[at + i] == (i + 1) as f32), "torn: turn {turn}, ping {from}+{long}");
                    assert!(out[at + long * MS..].iter().all(|x| *x == 0.0) && q.is_empty(), "more than the ping: turn {turn}, ping {from}+{long}");
                    assert!(at / MS >= from && at / MS <= from + turn + 40, "at {} ms: turn {turn}, ping {from}+{long}", at / MS);
                }
            }
        }
    }

    /// a turn as it was up to 2.0.62
    fn play_before(q: &mut VecDeque<f32>, v: f32, into: &mut [f32], primed: &mut bool, prime: usize, most: usize, ch: usize) {
        while q.len() > most { q.pop_front(); }
        if !*primed {
            if q.len() < prime.min(most / 2) { return; }
            *primed = true;
        }
        let skip = super::super::audio::backlog_skip(q.len(), into.len(), prime, ch);
        q.drain(..skip);
        let k = q.len().min(into.len());
        let at = into.len() - k;
        for x in into[at..].iter_mut() { *x += q.pop_front().unwrap_or(0.0) * v; }
        if q.is_empty() { *primed = false; }
    }

    /// On a PC that keeps up nothing may change, whatever the device: turns 10-150 ms apart, packets of any size, bursts,
    /// pauses (Windows sends nothing while an app is quiet), a clock that runs fast, mono and stereo, 44.1 and 48 kHz.
    #[test]
    fn a_pc_that_keeps_up_gets_the_same_sound_to_the_last_sample() {
        let mut seed = 7u32;
        let mut rnd = |n: usize| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed as usize % n };
        for case in 0..400 {
            let ch = 1 + case % 2;
            let rate = if case % 4 < 2 { 48000 } else { 44100 };
            let ms = |t: usize| rate * t / 1000 * ch;
            let (prime, most) = (rate * ch * 40 / 1000, rate * 3 / 10 * ch);
            let (mut a, mut b) = (VecDeque::new(), VecDeque::new());
            let (mut pa, mut pb, mut owed, mut n, mut quiet) = (false, false, 0usize, 0u32, 0usize);
            for turn in 0..600 {
                let t = 10 + if rnd(10) == 0 { rnd(141) } else { rnd(6) };
                if quiet > 0 { quiet -= 1; } else { owed += ms(t) + if case % 5 == 0 { ch } else { 0 }; }
                if rnd(150) == 0 { quiet = rnd(60); }
                // delivered at once, or kept back for a burst of up to 100 ms
                if rnd(1 + case % 4) == 0 || owed > ms(100) {
                    for _ in 0..owed / ch * ch { n += 1; let s = (n % 9973) as f32 / 9973.0 + 0.001; a.push_back(s); b.push_back(s); }
                    owed = 0;
                }
                let (mut x, mut y) = (vec![0.25f32; ms(t)], vec![0.25f32; ms(t)]);
                play_before(&mut a, 0.7, &mut x, &mut pa, prime, most, ch);
                play(&mut b, 0.7, &mut y, &mut pb, prime, most, ch);
                assert!(x == y && a == b && pa == pb, "case {case}, turn {turn}");
            }
        }
    }

    #[test]
    fn after_a_slow_turn_the_sound_is_as_close_to_the_picture_as_before() {
        // each sample is the time it was played at, in ms: how late it stands in the sound
        let late = |f: &dyn Fn(&mut VecDeque<f32>, &mut [f32], &mut bool)| {
            let (mut q, mut primed, mut now, mut sent, mut worst) = (VecDeque::new(), false, 0usize, 0usize, 0i64);
            for (i, t) in [vec![10; 200], vec![450; 6], vec![1900], vec![10; 3000]].concat().into_iter().enumerate() {
                now += t;
                while sent + 10 <= now { for s in sent * MS..(sent + 10) * MS { q.push_back((s / MS) as f32); } sent += 10; }
                let mut piece = vec![0.0f32; t * MS];
                f(&mut q, &mut piece, &mut primed);
                if i > 210 { worst = worst.max(now as i64 - 1 - piece[t * MS - 1] as i64); }
            }
            worst
        };
        let new = late(&|q, p, on| { play(q, 1.0, p, on, PRIME, MOST, CH); });
        let old = late(&|q, p, on| play_before(q, 1.0, p, on, PRIME, MOST, CH));
        assert!(new <= old.max(50), "{new} ms late now, {old} ms before");
    }

    #[test]
    fn after_a_freeze_no_sound_comes_before_its_picture() {
        for freeze in [1000usize, 2100, 5000, 14600] {
            let (mut q, mut primed, mut now, mut sent) = (VecDeque::new(), false, 0usize, 0usize);
            for t in [vec![10; 100], vec![freeze], vec![10; 100]].concat() {
                now += t;
                while sent + 10 <= now { for s in sent * MS..(sent + 10) * MS { q.push_back((s / MS + 1) as f32); } sent += 10; }
                super::super::audio::cap_queue(&mut q, 48000, CH);
                let mut piece = vec![0.0f32; t * MS];
                play(&mut q, 1.0, &mut piece, &mut primed, PRIME, MOST, CH);
                for (i, x) in piece.iter().enumerate().step_by(MS) {
                    assert!(*x == 0.0 || *x as usize - 1 <= now - t + i / MS, "{} ms early after {freeze} ms", *x as usize - 1 - (now - t + i / MS));
                }
            }
        }
    }
}
