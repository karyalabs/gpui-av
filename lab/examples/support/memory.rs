//! Optional Linux memory breakdown. Sample outside timed playback and idle windows.
use serde_json::Value;

pub fn snapshot() -> Option<Value> {
    if !cfg!(target_os = "linux") || std::env::var_os("GPUI_AV_MEMORY").is_none() {
        return None;
    }
    parse(&std::fs::read_to_string("/proc/self/smaps_rollup").ok()?)
}

fn parse(rollup: &str) -> Option<Value> {
    // Values in procfs use kB to mean KiB. Never include address ranges.
    let kib = |name: &str| -> Option<u64> {
        let line = rollup.lines().find_map(|line| line.strip_prefix(name))?;
        line.trim().strip_suffix(" kB")?.parse().ok()
    };
    let private = kib("Private_Clean:")?.checked_add(kib("Private_Dirty:")?)?;
    Some(serde_json::json!({
        "rss_kib": kib("Rss:")?,
        "private_kib": private,
        "pss_kib": kib("Pss:")?,
        "anonymous_pss_kib": kib("Pss_Anon:"),
        "file_pss_kib": kib("Pss_File:"),
        "shmem_pss_kib": kib("Pss_Shmem:"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_private_pages_and_preserves_missing_fields() {
        let raw =
            "Pss_File: 16 kB\nPrivate_Dirty: 12 kB\nPss: 28 kB\nRss: 44 kB\nPrivate_Clean: 4 kB";
        let row = parse(raw).unwrap();
        assert_eq!(row["private_kib"], 16);
        assert_eq!(row["pss_kib"], 28);
        assert_eq!(row["file_pss_kib"], 16);
        assert!(row["anonymous_pss_kib"].is_null());
        assert!(parse(&raw.replace("12 kB", "12 MB")).is_none());
        assert!(parse("Rss: 10 kB").is_none());
    }
}
