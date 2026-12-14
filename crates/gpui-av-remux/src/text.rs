//! Text tracks inside an MP4 (3GPP timed text, `tx3g`, which ffmpeg calls
//! `mov_text`), read as cues: for players that leave them out (Media
//! Foundation's MP4 source drops them entirely).

use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::time::Duration;

use crate::fragments::{box_header, child, children, read_body, u32_at, u64_at, version_flags};

/// The longest `moov` read into memory.
const MAX_MOOV: u64 = 64 * 1024 * 1024;
/// More samples than this in one text track is not a subtitle track.
const MAX_SAMPLES: usize = 1_000_000;

/// A text track of an MP4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mp4TextTrack {
    /// The track's ID in the file.
    pub id: u32,
    /// Its ISO 639-2 language, when it states one (not `und`).
    pub language: Option<String>,
    /// Its cues in order; an empty sample (a gap) is left out.
    pub cues: Vec<Mp4Cue>,
}

/// One cue of an [`Mp4TextTrack`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mp4Cue {
    /// When the text appears.
    pub start: Duration,
    /// When it goes.
    pub end: Duration,
    /// The text, lines split by `\n`, with styling left out.
    pub text: String,
}

/// The 3GPP timed text tracks of a (not fragmented) MP4, in file order:
/// none for a file without any, or one that is not an MP4. Only the
/// `moov` and the text samples are read.
pub fn mp4_text_tracks<R: Read + Seek>(reader: &mut R) -> io::Result<Vec<Mp4TextTrack>> {
    let Some(length) = find_moov(reader)? else {
        return Ok(Vec::new());
    };
    let moov = read_body(reader, length)?;
    let mut tracks = Vec::new();
    for (kind, trak) in children(&moov) {
        if kind != b"trak" {
            continue;
        }
        let Some(table) = text_track(trak) else {
            continue;
        };
        let mut cues = Vec::new();
        for sample in &table.samples {
            if sample.size < 2 {
                continue;
            }
            reader.seek(SeekFrom::Start(sample.offset))?;
            let body = read_body(reader, u64::from(sample.size.min(64 * 1024)))?;
            let length = usize::from(u16::from_be_bytes([body[0], body[1]]));
            let Some(text) = body.get(2..2 + length) else {
                continue;
            };
            let text = decode(text);
            if text.trim().is_empty() {
                continue;
            }
            let at =
                |ticks: u64| Duration::from_secs_f64(ticks as f64 / f64::from(table.timescale));
            cues.push(Mp4Cue {
                start: at(sample.start),
                end: at(sample.start + sample.duration),
                text,
            });
        }
        tracks.push(Mp4TextTrack {
            id: table.id,
            language: table.language,
            cues,
        });
    }
    Ok(tracks)
}

/// The colour a (not fragmented or fragmented) MP4's first video track
/// states in its `colr` box (`nclx`), as ISO/IEC 23091-2 code points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mp4Colour {
    /// Colour primaries.
    pub primaries: u16,
    /// Transfer characteristics.
    pub transfer: u16,
    /// Matrix coefficients.
    pub matrix: u16,
    /// Full range (0 to 255 for 8 bits) rather than limited.
    pub full_range: bool,
}

/// The `nclx` colour of the MP4's first video track, when it states one:
/// GStreamer 1.24's MP4 demuxer drops its full-range flag, and its caps
/// then win over the right ones from the H.264 or HEVC parser.
pub fn mp4_video_colour<R: Read + Seek>(reader: &mut R) -> io::Result<Option<Mp4Colour>> {
    Ok(mp4_video_info(reader)?.and_then(|info| info.colour))
}

/// Fields from the first video sample description, in a single moov scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mp4VideoInfo {
    /// Visual sample entry type, e.g. avc1.
    pub format: [u8; 4],
    /// Coded width in pixels.
    pub width: u16,
    /// Coded height in pixels.
    pub height: u16,
    /// Optional nclx description.
    pub colour: Option<Mp4Colour>,
}

/// Read the first video description without loading sample tables or media.
pub fn mp4_video_info<R: Read + Seek>(reader: &mut R) -> io::Result<Option<Mp4VideoInfo>> {
    let Some(length) = find_moov(reader)? else {
        return Ok(None);
    };
    let mut movie = Movie { reader, at: 0 };
    let mut tracks = 0..length;
    while let Some(mut track) = movie.child(&mut tracks, b"trak")? {
        let Some(mut media) = movie.child(&mut track, b"mdia")? else {
            continue;
        };
        let Some(handler) = movie.child(&mut media.clone(), b"hdlr")? else {
            continue;
        };
        // hdlr: version and flags, pre-defined, then the handler type.
        if handler.end - handler.start < 12 || movie.read::<4>(handler.start + 8)? != *b"vide" {
            continue;
        }
        for kind in [b"minf", b"stbl", b"stsd"] {
            let Some(child) = movie.child(&mut media, kind)? else {
                return Ok(None);
            };
            media = child;
        }
        // Skip the full box flags and entry count, then take only the first entry.
        media.start += 8;
        let Some((format, mut entry)) = movie.next(&mut media)? else {
            return Ok(None);
        };
        if entry.end - entry.start < 78 {
            return Ok(None);
        }
        let [a, b, c, d] = movie.read(entry.start + 24)?;
        entry.start += 78;
        return Ok(Some(Mp4VideoInfo {
            format,
            width: u16::from_be_bytes([a, b]),
            height: u16::from_be_bytes([c, d]),
            colour: movie.colour(entry)?,
        }));
    }
    Ok(None)
}

// Track the current offset so BufReader can seek within its existing
// buffer. Each search is bounded by its parent, without allocating a
// buffer sized by the file. Offsets start over at the moov body.
struct Movie<'a, R> {
    reader: &'a mut R,
    at: u64,
}

impl<R: Read + Seek> Movie<'_, R> {
    fn jump(&mut self, offset: u64) -> io::Result<()> {
        if self.at != offset {
            if let Some(delta) = offset.checked_signed_diff(self.at) {
                self.reader.seek_relative(delta)?;
            } else {
                // Only possible for top-level boxes in a very large file.
                self.reader.seek(SeekFrom::Start(offset))?;
            }
            self.at = offset;
        }
        Ok(())
    }

    fn read<const N: usize>(&mut self, offset: u64) -> io::Result<[u8; N]> {
        self.jump(offset)?;
        let mut data = [0; N];
        self.reader.read_exact(&mut data)?;
        self.at += N as u64;
        Ok(data)
    }

    fn next(&mut self, parent: &mut Range<u64>) -> io::Result<Option<([u8; 4], Range<u64>)>> {
        let left = parent.end.saturating_sub(parent.start);
        if left < 8 {
            return Ok(None);
        }
        self.jump(parent.start)?;
        // Even a malformed extended header must stay inside its parent.
        let mut bounded = self.reader.take(left);
        let header = box_header(&mut bounded, left);
        self.at = parent.end - bounded.limit();
        match header {
            Ok(Some((kind, _, size))) => {
                parent.start += size;
                Ok(Some((kind, self.at..parent.start)))
            }
            Ok(None) => Ok(None),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof && bounded.limit() == 0 => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn child(&mut self, parent: &mut Range<u64>, kind: &[u8; 4]) -> io::Result<Option<Range<u64>>> {
        while let Some((found, body)) = self.next(parent)? {
            if found == *kind {
                return Ok(Some(body));
            }
        }
        Ok(None)
    }

    fn colour(&mut self, mut entry: Range<u64>) -> io::Result<Option<Mp4Colour>> {
        while let Some(body) = self.child(&mut entry, b"colr")? {
            let size = body.end - body.start;
            if size < 4 || self.read::<4>(body.start)? != *b"nclx" {
                continue;
            }
            if size < 11 {
                return Ok(None);
            }
            let [a, b, c, d, e, f, range] = self.read(body.start + 4)?;
            return Ok(Some(Mp4Colour {
                primaries: u16::from_be_bytes([a, b]),
                transfer: u16::from_be_bytes([c, d]),
                matrix: u16::from_be_bytes([e, f]),
                full_range: range & 0x80 != 0,
            }));
        }
        Ok(None)
    }
}

fn find_moov<R: Read + Seek>(reader: &mut R) -> io::Result<Option<u64>> {
    let file_length = reader.seek(SeekFrom::End(0))?;
    let mut movie = Movie {
        reader,
        at: file_length,
    };
    let mut file = 0..file_length;
    let mut first = true;
    while let Some((kind, body)) = movie.next(&mut file)? {
        if first
            && !matches!(
                &kind,
                b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip"
            )
        {
            return Ok(None);
        }
        if &kind == b"moov" {
            let length = body.end - body.start;
            return Ok((length <= MAX_MOOV).then_some(length));
        }
        first = false;
    }
    Ok(None)
}

struct Table {
    id: u32,
    timescale: u32,
    language: Option<String>,
    samples: Vec<Sample>,
}

struct Sample {
    offset: u64,
    size: u32,
    start: u64,
    duration: u64,
}

/// The sample table of a `trak` that holds 3GPP timed text.
fn text_track(trak: &[u8]) -> Option<Table> {
    let tkhd = child(trak, b"tkhd")?;
    let (version, _) = version_flags(tkhd)?;
    let id = u32_at(tkhd, if version == 1 { 20 } else { 12 })?;
    let mdia = child(trak, b"mdia")?;
    let mdhd = child(mdia, b"mdhd")?;
    let (version, _) = version_flags(mdhd)?;
    let (timescale, language_at) = if version == 1 {
        (u32_at(mdhd, 20)?, 32)
    } else {
        (u32_at(mdhd, 12)?, 20)
    };
    if timescale == 0 {
        return None;
    }
    let packed = u16::from_be_bytes(mdhd.get(language_at..language_at + 2)?.try_into().ok()?);
    let language: String = [10u16, 5, 0]
        .iter()
        .map(|shift| char::from(((packed >> shift) & 0x1f) as u8 + 0x60))
        .collect();
    let language = (language.chars().all(|letter| letter.is_ascii_lowercase())
        && language != "und")
        .then_some(language);
    let stbl = child(child(mdia, b"minf")?, b"stbl")?;
    // stsd: version and flags, entry count, then the first entry's box.
    let stsd = child(stbl, b"stsd")?;
    if stsd.get(12..16)? != b"tx3g" {
        return None;
    }
    let durations = entries(child(stbl, b"stts")?, 2)?;
    let chunks = entries(child(stbl, b"stsc")?, 3)?;
    let stsz = child(stbl, b"stsz")?;
    let fixed = u32_at(stsz, 4)?;
    let count = u32_at(stsz, 8)? as usize;
    if count > MAX_SAMPLES {
        return None;
    }
    let sizes: Vec<u32> = if fixed != 0 {
        vec![fixed; count]
    } else {
        (0..count)
            .map(|index| u32_at(stsz, 12 + 4 * index))
            .collect::<Option<_>>()?
    };
    let offsets: Vec<u64> = match child(stbl, b"stco") {
        Some(stco) => entries(stco, 1)?
            .into_iter()
            .map(|entry| u64::from(entry[0]))
            .collect(),
        None => {
            let co64 = child(stbl, b"co64")?;
            let count = u32_at(co64, 4)? as usize;
            (0..count.min(MAX_SAMPLES))
                .map(|index| u64_at(co64, 8 + 8 * index))
                .collect::<Option<_>>()?
        }
    };
    // Each sample's offset: chunks hold runs of samples back to back.
    let mut samples = Vec::with_capacity(count);
    let mut sample = 0usize;
    for (chunk, &chunk_offset) in offsets.iter().enumerate() {
        let chunk_number = chunk as u32 + 1;
        let per_chunk = chunks
            .iter()
            .rev()
            .find(|entry| entry[0] <= chunk_number)
            .map_or(0, |entry| entry[1]);
        let mut offset = chunk_offset;
        for _ in 0..per_chunk {
            let Some(&size) = sizes.get(sample) else {
                break;
            };
            samples.push(Sample {
                offset,
                size,
                start: 0,
                duration: 0,
            });
            offset += u64::from(size);
            sample += 1;
        }
    }
    let mut start = 0u64;
    let mut index = 0usize;
    'durations: for entry in durations {
        for _ in 0..entry[0] {
            let Some(sample) = samples.get_mut(index) else {
                break 'durations;
            };
            sample.start = start;
            sample.duration = u64::from(entry[1]);
            start += u64::from(entry[1]);
            index += 1;
        }
    }
    Some(Table {
        id,
        timescale,
        language,
        samples,
    })
}

/// A full box's entries of `width` 32-bit fields each, after its count.
fn entries(data: &[u8], width: usize) -> Option<Vec<Vec<u32>>> {
    let count = u32_at(data, 4)? as usize;
    if count > MAX_SAMPLES {
        return None;
    }
    (0..count)
        .map(|index| {
            (0..width)
                .map(|field| u32_at(data, 8 + 4 * (index * width + field)))
                .collect()
        })
        .collect()
}

/// A sample's text: UTF-16 after its byte order mark, else UTF-8.
fn decode(text: &[u8]) -> String {
    let text = match text {
        [0xfe, 0xff, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(text).into_owned(),
    };
    text.replace("\r\n", "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    fn full(kind: &[u8; 4], version: u8, body: &[u8]) -> Vec<u8> {
        let mut data = vec![version, 0, 0, 0];
        data.extend_from_slice(body);
        boxed(kind, &data)
    }

    fn words(values: &[u32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    }

    fn sample(text: &[u8]) -> Vec<u8> {
        let mut out = (text.len() as u16).to_be_bytes().to_vec();
        out.extend_from_slice(text);
        out
    }

    /// An MP4 whose one track is 3GPP timed text: "Hello" from 0 to 1 s, a
    /// gap to 2 s, then two lines in UTF-16 to 3.5 s, at a timescale of
    /// 1000, in French.
    fn clip() -> Vec<u8> {
        let samples = [
            sample(b"Hello"),
            sample(b""),
            sample(&[0xfe, 0xff, 0, b'A', 0, b'\n', 0, b'B']),
        ];
        let ftyp = boxed(b"ftyp", b"isom\0\0\0\0isom");
        let mdat_start = ftyp.len() as u32 + 8;
        let mdat = boxed(b"mdat", &samples.concat());
        // "fra", five bits a letter after subtracting 0x60.
        let language =
            ((b'f' - 0x60) as u16) << 10 | ((b'r' - 0x60) as u16) << 5 | (b'a' - 0x60) as u16;
        let mut mdhd = words(&[0, 0, 1000, 3500]);
        mdhd.extend_from_slice(&language.to_be_bytes());
        mdhd.extend_from_slice(&[0, 0]);
        let stsd = full(
            b"stsd",
            0,
            &[words(&[1]), boxed(b"tx3g", &[0; 38])].concat(),
        );
        let stts = full(b"stts", 0, &words(&[2, 2, 1000, 1, 1500]));
        let stsc = full(b"stsc", 0, &words(&[2, 1, 2, 1, 2, 1, 1]));
        let sizes: Vec<u32> = samples.iter().map(|sample| sample.len() as u32).collect();
        let stsz = full(b"stsz", 0, &[words(&[0, 3]), words(&sizes)].concat());
        let second_chunk = mdat_start + sizes[0] + sizes[1];
        let stco = full(b"stco", 0, &words(&[2, mdat_start, second_chunk]));
        let stbl = boxed(b"stbl", &[stsd, stts, stsc, stsz, stco].concat());
        let minf = boxed(b"minf", &stbl);
        let mdia = boxed(b"mdia", &[full(b"mdhd", 0, &mdhd), minf].concat());
        let tkhd = full(b"tkhd", 0, &words(&[0, 0, 7, 0, 3500]));
        let trak = boxed(b"trak", &[tkhd, mdia].concat());
        let moov = boxed(b"moov", &trak);
        [ftyp, mdat, moov].concat()
    }

    #[test]
    fn visual_entry_geometry_is_independent_of_colour() {
        let video = |entry: &[u8]| {
            let mut body = words(&[1]);
            body.extend(boxed(b"avc1", entry));
            let stsd = full(b"stsd", 0, &body);
            let hdlr = full(b"hdlr", 0, b"\0\0\0\0vide");
            let minf = boxed(b"minf", &boxed(b"stbl", &stsd));
            let mdia = boxed(b"mdia", &[hdlr, minf].concat());
            io::Cursor::new(boxed(b"moov", &boxed(b"trak", &mdia)))
        };
        let mut entry = vec![0; 78];
        entry[24..26].copy_from_slice(&640u16.to_be_bytes());
        entry[26..28].copy_from_slice(&360u16.to_be_bytes());
        assert!(mp4_video_info(&mut video(&entry[..77])).unwrap().is_none());
        let info = mp4_video_info(&mut video(&entry)).unwrap().unwrap();
        assert_eq!(info.format, *b"avc1");
        assert_eq!((info.width, info.height), (640, 360));
        assert!(info.colour.is_none());
        entry.extend(boxed(b"colr", b"nclx\0\x01\0\x01\0\x01\x80"));
        let colour = mp4_video_colour(&mut video(&entry)).unwrap().unwrap();
        assert!(colour.full_range);
        assert_eq!(
            mp4_video_info(&mut video(&entry)).unwrap().unwrap().colour,
            Some(colour)
        );
    }

    fn video_track(entry: &[u8]) -> Vec<u8> {
        let mut descriptions = words(&[1]);
        descriptions.extend(boxed(b"avc1", entry));
        let stsd = full(b"stsd", 0, &descriptions);
        let hdlr = full(b"hdlr", 0, b"\0\0\0\0vide");
        let minf = boxed(b"minf", &boxed(b"stbl", &stsd));
        // A handler after minf requires seeking back within the same track.
        boxed(b"trak", &boxed(b"mdia", &[minf, hdlr].concat()))
    }

    #[test]
    fn video_probe_skips_large_tables_and_non_video_tracks() {
        struct Counted(io::Cursor<Vec<u8>>, usize);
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

        let mut entry = vec![0; 78];
        entry.extend(boxed(b"colr", b"prof"));
        entry.extend(boxed(b"colr", b"nclx\0\x09\0\x10\0\x09\x80"));
        let mut audio = full(b"hdlr", 0, b"\0\0\0\0soun");
        audio.extend(boxed(b"minf", &vec![0; 1024 * 1024]));
        let mut body = boxed(b"trak", &boxed(b"mdia", &audio));
        body.extend(video_track(&entry));
        body.extend(boxed(b"free", &vec![0; 1024 * 1024]));
        let mut file = boxed(b"ftyp", b"isom");
        file.extend(boxed(b"mdat", &vec![0; 1024 * 1024]));
        file.extend(1u32.to_be_bytes());
        file.extend(b"moov");
        file.extend((16 + body.len() as u64).to_be_bytes());
        file.extend(body);
        let mut reader = io::BufReader::new(Counted(io::Cursor::new(file), 0));
        let colour = mp4_video_colour(&mut reader).unwrap().unwrap();
        assert_eq!(
            (colour.primaries, colour.transfer, colour.matrix),
            (9, 16, 9)
        );
        assert!(colour.full_range);
        assert!(reader.get_ref().1 <= 32 * 1024);
    }

    #[test]
    fn video_probe_respects_parent_boundaries_and_first_video_track() {
        let mut entry = vec![0; 78];
        entry.extend(1u32.to_be_bytes());
        entry.extend(b"colr"); // Missing extended size. The next track is not part of colr.
        let mut following = vec![0; 78];
        following.extend(boxed(b"colr", b"nclx\0\x01\0\x01\0\x01\x80"));
        let tracks = [video_track(&entry), video_track(&following)].concat();
        let mut file = io::Cursor::new(boxed(b"moov", &tracks));
        let info = mp4_video_info(&mut file).unwrap().unwrap();
        assert_eq!(info.colour, None);

        // An invalid first entry must not silently pick the second track.
        let tracks = [video_track(&entry[..77]), video_track(&following)].concat();
        let mut file = io::Cursor::new(boxed(b"moov", &tracks));
        assert!(mp4_video_info(&mut file).unwrap().is_none());
    }

    #[test]
    fn malformed_child_does_not_consume_the_following_track() {
        let mut body = boxed(b"trak", &boxed(b"mdia", b"\0\0\0\x01hdlr"));
        body.extend(video_track(&[0; 78]));
        let mut file = io::Cursor::new(boxed(b"moov", &body));
        assert!(mp4_video_info(&mut file).unwrap().is_some());
    }

    #[test]
    fn reads_timed_text_cues() {
        let tracks = mp4_text_tracks(&mut io::Cursor::new(clip())).expect("read");
        let seconds = Duration::from_secs_f64;
        assert_eq!(
            tracks,
            vec![Mp4TextTrack {
                id: 7,
                language: Some("fra".into()),
                cues: vec![
                    Mp4Cue {
                        start: seconds(0.0),
                        end: seconds(1.0),
                        text: "Hello".into(),
                    },
                    Mp4Cue {
                        start: seconds(2.0),
                        end: seconds(3.5),
                        text: "A\nB".into(),
                    },
                ],
            }]
        );
    }

    #[test]
    fn other_files_have_none() {
        for data in [
            Vec::new(),
            b"not an mp4 at all".to_vec(),
            clip()[..40].to_vec(),
        ] {
            let tracks = mp4_text_tracks(&mut io::Cursor::new(data)).unwrap_or_default();
            assert!(tracks.is_empty());
        }
    }

    /// Reads the colour of a clip (`GPUI_AV_COLOUR_CLIP`), such as tier B's
    /// full-range H.264.
    #[test]
    #[ignore = "needs GPUI_AV_COLOUR_CLIP"]
    fn reads_ffmpeg_colour() {
        let path = std::env::var("GPUI_AV_COLOUR_CLIP").expect("GPUI_AV_COLOUR_CLIP");
        let mut file = std::fs::File::open(path).expect("open");
        let colour = mp4_video_colour(&mut file).expect("read");
        eprintln!("{colour:?}");
        assert!(colour.is_some());
    }

    /// Reads the clips ffmpeg writes with `-c:s mov_text`
    /// (`GPUI_AV_MOV_TEXT`).
    #[test]
    #[ignore = "needs GPUI_AV_MOV_TEXT"]
    fn reads_ffmpeg_clips() {
        let path = std::env::var("GPUI_AV_MOV_TEXT").expect("GPUI_AV_MOV_TEXT");
        let mut file = std::fs::File::open(path).expect("open");
        let tracks = mp4_text_tracks(&mut file).expect("read");
        eprintln!("{tracks:#?}");
        assert!(tracks.iter().any(|track| !track.cues.is_empty()));
    }
}
