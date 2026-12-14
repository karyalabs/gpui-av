//! What the process costs: CPU time and memory. A browser page cannot read
//! either, so on the web both are `None`.

use std::time::Duration;

/// CPU time this process has used, on all threads, since it started.
#[cfg(not(target_family = "wasm"))]
pub fn cpu_time() -> Option<Duration> {
    Some(cpu_time::ProcessTime::try_now().ok()?.as_duration())
}

/// The process's resident memory, in bytes.
#[cfg(not(target_family = "wasm"))]
pub fn resident_memory() -> Option<u64> {
    // Ask Linux for the same aggregate RSS directly. Reading every
    // mapping into a string can itself grow the process under test.
    #[cfg(target_os = "linux")]
    if let Ok(rollup) = std::fs::read_to_string("/proc/self/smaps_rollup")
        && let Some(bytes) = rss_bytes(&rollup)
    {
        return Some(bytes);
    }
    Some(memory_stats::memory_stats()?.physical_mem as u64)
}

/// CPU time this process has used: not readable in a browser.
#[cfg(target_family = "wasm")]
pub fn cpu_time() -> Option<Duration> {
    None
}

/// The process's resident memory: not readable in a browser.
#[cfg(target_family = "wasm")]
pub fn resident_memory() -> Option<u64> {
    None
}

#[cfg(target_os = "linux")]
fn rss_bytes(rollup: &str) -> Option<u64> {
    rollup
        .lines()
        .find_map(|line| line.strip_prefix("Rss:"))?
        .trim()
        .strip_suffix(" kB")?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn reads_only_resident_kibibytes() {
    assert_eq!(
        rss_bytes("Pss: 1 kB\nRss:    42 kB\nSwap: 2 kB"),
        Some(43008)
    );
    for malformed in ["Pss: 1 kB", "Rss: 1 MB", "Rss: 18446744073709551615 kB"] {
        assert_eq!(rss_bytes(malformed), None);
    }
}
