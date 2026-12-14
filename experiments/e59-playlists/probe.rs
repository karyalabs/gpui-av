// Appended to a temporary copy of proxy.rs by measure.py.
pub(crate) fn measure() {
    use std::fmt::Write as _;
    use std::hash::{DefaultHasher, Hash, Hasher};

    struct NoNetwork;
    impl Fetch for NoNetwork {
        fn get(&self, _: &str, _: Option<(u64, Option<u64>)>) -> io::Result<HttpResponse> {
            unreachable!()
        }
    }

    let shared = Shared {
        fetch: Box::new(NoNetwork),
        table: Mutex::default(),
        prefix: "/test".into(),
        stop: Arc::new(AtomicBool::new(false)),
        failure: Mutex::default(),
    };
    let query = std::env::args().nth(1).unwrap();
    let suffix = match query.as_str() {
        "bare" => String::new(),
        "signed" => format!("?expires=12345&signature={}", "x".repeat(160)),
        _ => unreachable!(),
    };
    let mut digest = DefaultHasher::new();
    let base = "https://media.example/live/stream.m3u8";
    // Six two-second segments per refresh. Advance by two segments.
    for first in (0..20_000).step_by(2) {
        let mut list = format!("#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{first}\n");
        for n in first..first + 6 {
            writeln!(list, "#EXTINF:2,\n{n:05}.ts{suffix}").unwrap();
        }
        let out = rewrite_playlist(&list, base, |url| shared.local_path(url));
        out.hash(&mut digest);
        for n in first..first + 2 {
            let upstream = shared.table.lock().unwrap().urls[n].clone();
            let url: &str = &upstream;
            url.hash(&mut digest);
        }
    }
    let table = shared.table.lock().unwrap();
    assert_eq!(table.urls.len(), 20_004);
    assert_eq!(table.numbers.len(), table.urls.len());
    for (i, entry) in table.urls.iter().enumerate() {
        let url: &str = entry;
        assert_eq!(table.numbers.get(url), Some(&i));
    }
    let status = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    let rss = status
        .lines()
        .find_map(|line| line.strip_prefix("Rss:"))
        .unwrap();
    println!(
        "{} {}",
        digest.finish(),
        rss.split_whitespace().next().unwrap()
    );
    drop(std::hint::black_box(table));
}
