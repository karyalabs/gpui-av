//! Shared checks for the E28 embedded subtitle fixture.
use gpui_av::VideoPlayer;

pub fn check(player: &VideoPlayer, expected: &str) {
    assert_eq!(player.info().text_track, Some(0));
    assert_eq!(player.text().as_deref(), Some(expected));
}

/// Linux foreground thread only. This includes voluntary switches unrelated to polling.
pub fn switches() -> Option<u64> {
    std::fs::read_to_string("/proc/thread-self/status")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))?
        .trim()
        .parse()
        .ok()
}
