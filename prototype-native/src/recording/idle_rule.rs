//! When "Pause when idle" pauses the recording. Windows doesn't count a controller as input, so a game played with a
//! gamepad looked idle after a few minutes: a game or a voice call never counts as away.

/// `min` = the setting (0 = never), `idle` = seconds since the last key or mouse move; `in_call` is only asked when
/// everything else says pause (it looks at the voice apps).
pub fn pauses(min: u32, idle: u64, game_open: bool, in_call: impl FnOnce() -> bool) -> bool {
    min > 0 && idle >= min as u64 * 60 && !game_open && !in_call()
}

#[cfg(test)]
mod tests {
    use super::pauses;

    #[test]
    fn only_a_pc_nobody_uses_pauses() {
        assert!(pauses(10, 600, false, || false));
        assert!(!pauses(10, 599, false, || false), "not yet");
        assert!(!pauses(0, 99_999, false, || false), "Never");
        assert!(!pauses(10, 3600, true, || false), "a game played with a controller");
        assert!(!pauses(10, 3600, false, || true), "a voice call");
        assert!(!pauses(10, 5, false, || panic!("no need to look for a call")));
    }
}
