//! Compare the actual file reads through the same BufReader used by GStreamer.
use gpui_av_remux::mp4_video_info;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::time::Instant;

struct Counted(File, usize);
impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1 += n;
        Ok(n)
    }
}
impl Seek for Counted {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }
}

fn main() {
    let path = std::env::args_os().nth(1).unwrap();
    let count: usize = std::env::args().nth(2).unwrap().parse().unwrap();
    let mut file = Counted(File::open(path).unwrap(), 0);
    let start = Instant::now();
    let mut expected = None;
    for i in 0..count {
        let info = mp4_video_info(&mut BufReader::new(&mut file)).unwrap();
        if i == 0 {
            expected = info;
        }
        assert_eq!(info, expected);
    }
    let ns = start.elapsed().as_nanos() / count as u128;
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let peak = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    println!("{} {ns} {peak} {expected:?}", file.1 / count);
}
