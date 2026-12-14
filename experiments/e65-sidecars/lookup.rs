//! Run as a Linux lab example. Each process loads one sidecar.
use cpu_time::ProcessTime;
use gpui_av::Subtitles;
use std::{hint::black_box, time::Duration};
fn main() {
    let file = std::env::args().nth(1).unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    let start = ProcessTime::now();
    let track = Subtitles::parse(&text).unwrap();
    let parse = start.elapsed().as_micros();
    let cues = track.cues();
    let span = cues.last().unwrap().start.as_millis() as u64 + 1000;
    let max = cues.iter().map(|c| c.end - c.start).max().unwrap();
    let sorted = cues.is_sorted_by_key(|c| c.end);
    let mut expected = None;
    for mode in ["public", "ordered", "duration"] {
        let mut digest = 0u64;
        let start = ProcessTime::now();
        for i in 0..20000 {
            let t = black_box(Duration::from_millis((i * 137539) % span));
            let mut visit = |c: &gpui_av::Cue| {
                digest = digest
                    .wrapping_mul(31)
                    .wrapping_add(c.start.as_millis() as u64 + i);
            };
            if mode == "public" {
                track.at(t).for_each(visit);
            } else {
                let end = cues.partition_point(|c| c.start <= t);
                let first = if mode == "ordered" {
                    if sorted {
                        cues[..end].partition_point(|c| c.end <= t)
                    } else {
                        0
                    }
                } else {
                    t.checked_sub(max)
                        .map_or(0, |min| cues[..end].partition_point(|c| c.start <= min))
                };
                cues[first..end]
                    .iter()
                    .filter(|c| c.end > t)
                    .for_each(&mut visit);
            }
        }
        let ns = start.elapsed().as_nanos() / 20000;
        if let Some(check) = expected {
            assert_eq!(digest, check);
        }
        expected = Some(digest);
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let peak = status
            .lines()
            .find_map(|l| l.strip_prefix("VmHWM:"))
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        println!("{mode} {parse} {ns} {peak} {digest}");
    }
}
