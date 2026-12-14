# E1: AVFoundation and GPUI's surface on macOS

## Question

Does `AVPlayer` + `AVPlayerItemVideoOutput`, drawn with GPUI's `surface`,
play 1080p60 smoothly inside a GPUI window, with sound, behind the public
`gpui_av::Backend` trait?

## Setup

- 2026-11-13, MacBook Pro, Apple M4 Max, 48 GB, macOS 27.2 (26B123),
  built-in 120 Hz display. Rust 1.99.1, gpui-pre 0.3.12,
  objc2-av-foundation 0.3.2, objc2-core-video 0.3.2 (the version
  gpui-pre uses, so `CVPixelBuffer` is the same type).
- The code is the real backend, not a throwaway: `crates/gpui-av-avfoundation`.
- Clips from `scripts/make-clips.sh` (ffmpeg 8 `testsrc2` + `sine`, H.264
  High, AAC, BT.709 limited range, faststart). The smoothness clip is
  `h264-1920x1080-60fps.mp4`, 60 s, 72 MB.
- Run with the example, release build:

  ```sh
  scripts/make-clips.sh clips
  cargo build --release -p gpui-av-avfoundation --example avfoundation
  /usr/bin/time -l target/release/examples/avfoundation --quit-after 61 clips/h264-1920x1080-60fps.mp4
  target/release/examples/avfoundation --seek-test clips/h264-1920x1080-60fps.mp4
  target/release/examples/avfoundation --header "Authorization: Bearer test-token" http://127.0.0.1:8765/ok/clip.mp4
  ```

  Add `--muted` for long runs. The example logs state changes, media info, position, frames presented
  and dropped, and window frames per second, and with `--quit-after`
  prints a summary. CPU and peak memory come from `/usr/bin/time -l`,
  memory over time from `ps` every 5 s.
- HTTP: a local Python server (not committed) that serves the clips with
  range requests, answers 401 without `Authorization: Bearer test-token`,
  403 and 404 on other paths, and logs every request's headers. For the
  seek test it was throttled to 4 MB/s so seeking had to open new ranges.
- "Dropped" is counted by the session: when the frame it takes from the
  output is more than one frame duration (the track's `minFrameDuration`)
  after the previous one while playing, the frames between count as
  dropped. Seeks and loops do not count.

## Result

**Yes.** 1080p60 plays with sound, every frame shown, at about a sixth of
one core.

| 1080p60 H.264, 60 s, local file | |
|---|---|
| Frames presented / dropped | 3600 / 0 (0.00%) |
| Frames per second while playing | 59.2 (the 60 s includes the start) |
| Window frames per second | 120 (GPUI redraws at the display rate) |
| CPU | 11.5 s over 61 s (5.9 user + 5.7 sys): ~19% of one core; `ps` showed 16 to 19% |
| Memory | RSS ~109 MB, flat through the run; peak footprint 375 MB (includes IOSurfaces) |
| Time to first frame | 195 to 240 ms from creating the player (local file, cold process) |
| Seek to the middle (local, paused frame ready) | 85 ms |
| Sound | coreaudiod holds an `audio-out BuiltInSpeakerDevice` assertion for the player's PID |

Loop (`--loop`, same clip): stopped after about 3 minutes rather than 10
(the test tone was playing aloud). RSS sampled every 30 s went
107.7, 107.6, 107.7, 107.8, 108.1, 108.4, 108.8 MB, crossing two loops: no
sign of a leak, but the 10 minute check (POC criterion 3) is still to run,
muted, in the lab's bench.

Correctness (all through the example):

| Case | Result |
|---|---|
| 1280x720, 1920x1080 30 fps | Plays; `MediaInfo` 20 s, size, limited range, BT.709 |
| Rotation tag 90° (`h264-1280x720-rotate90`) | Shows portrait; `natural_size` 720x1280, `Cw90`; TTFF 300 ms |
| moov at the end, no colour tags | Plays; range `Limited`, matrix `None` (not in the file, so not guessed) |
| HTTP with `Authorization` and `X-Test` | Plays; all 28 requests carried both headers, ranges after a seek included |
| HTTP seek at 4 MB/s | `Buffering` then `Playing`; settled in 1.6 s (bandwidth-bound) |
| No auth (401) | `Failed(Unauthorized)` |
| 403 | `Failed(Unauthorized)`, see note 3 |
| 302 to another host, then 403 | `Failed(Unauthorized)`; see note 5 on the headers |
| 404 | `Failed(NotFound)` |
| Server down | `Failed(Network)` |
| Missing file | `Failed(NotFound)` at once, from `open` |
| Truncated file | Plays to the cut, then `Failed(Decode)` |
| Random bytes as `.mp4` | `Failed(Decode)` |
| MKV | `Failed(Unsupported)` (the E7 gap) |
| FFV1 in MOV (no decoder) | `Failed(Unsupported)`: "no decoder for the FFV1 track" |

### Bench (2026-11-12, gpui-av-lab)

The lab's `--bench` played the tier A corpus (`corpus/tier-a.json`, from
`scripts/make-clips.sh`) on the same MacBook Pro (M4 Max, macOS 27.2,
built-in 120 Hz display), muted, release build, 5 s per clip (60 s for the
1080p60 clip), then a timed seek. Numbers are from one clean run each;
"window fps" is how often the lab's window drew.

```sh
scripts/make-clips.sh clips
cargo run --release -p gpui-av-lab -- --bench corpus/tier-a.json --clips clips --out bench-file.json
scripts/serve.py --port 8765 --token <token> --log clips &
cargo run --release -p gpui-av-lab -- --bench corpus/tier-a.json \
    --base-url http://127.0.0.1:8765/private/ --header "Authorization: Bearer <token>" --out bench-http.json
cargo run --release -p gpui-av-lab -- --soak 600 clips/h264-1920x1080-60fps.mp4 --out soak.json
```

**Local files:** 15 of 15 pass.

| Clip | Outcome | First frame ms | Seek ms | Video fps | Window fps | Dropped % | Max drift ms | CPU % |
|---|---|---|---|---|---|---|---|---|
| h264-1280x720.mp4 | played | 239 | 62 | 29.4 | 120 | 0.0 | 11.4 | 33 |
| h264-1920x1080.mp4 | played | 76 | 73 | 29.4 | 120 | 0.0 | 6.5 | 33 |
| h264-1920x1080-60fps.mp4 | played | 74 | 95 | 59.9 | 120 | 0.0 | 7.9 | 36 |
| h264-720x1280-portrait.mp4 | played | 73 | 69 | 29.4 | 119 | 0.0 | 11.7 | 33 |
| h264-1280x720-rotate90.mp4 | played | 139 | 70 | 29.6 | 120 | 0.0 | 11.0 | 35 |
| h264-1280x720.mov | played | 74 | 68 | 29.6 | 120 | 0.0 | 9.0 | 33 |
| hevc-1920x1080.mp4 | played | 75 | 74 | 29.4 | 120 | 0.0 | 8.9 | 35 |
| h264-1280x720-vfr.mp4 | played | 68 | 58 | 19.8 | 120 | 0.0 | 8.5 | 32 |
| h264-1280x720-noaudio.mp4 | played | 32 | 31 | 30.0 | 120 | 0.0 | 9.2 | 33 |
| aac-audio-only.m4a | played | – | – | – | – | – | – | 4 |
| h264-1280x720-moov-at-end.mp4 | played | 76 | 67 | 29.6 | 120 | 0.0 | 7.5 | 33 |
| broken-truncated.mp4 | failed, Decode | – | – | – | – | – | – | – |
| broken-not-media.mp4 | failed, Decode | – | – | – | – | – | – | – |
| unsupported-ffv1.mov | failed, Unsupported | – | – | – | – | – | – | – |
| missing.mp4 | failed, NotFound | – | – | – | – | – | – | – |

**HTTP, with `Authorization`:** 15 of 15 pass. (Run with an earlier
script, `serve-clips.py`, which asked for the token on every path; it has
since been folded into `scripts/serve.py`, where `/private/` asks for it.)

| Clip | Outcome | First frame ms | Seek ms | Video fps | Window fps | Dropped % | Max drift ms | CPU % |
|---|---|---|---|---|---|---|---|---|
| h264-1280x720.mp4 | played | 189 | 73 | 29.4 | 120 | 0.0 | 9.9 | 34 |
| h264-1920x1080.mp4 | played | 75 | 90 | 29.4 | 120 | 0.0 | 9.4 | 31 |
| h264-1920x1080-60fps.mp4 | played | 72 | 89 | 59.9 | 120 | 0.0 | 8.5 | 36 |
| h264-720x1280-portrait.mp4 | played | 65 | 70 | 29.6 | 120 | 0.0 | 11.5 | 32 |
| h264-1280x720-rotate90.mp4 | played | 139 | 75 | 29.6 | 120 | 0.0 | 10.7 | 35 |
| h264-1280x720.mov | played | 71 | 65 | 29.6 | 120 | 0.0 | 10.2 | 33 |
| hevc-1920x1080.mp4 | played | 81 | 71 | 29.6 | 120 | 0.0 | 8.1 | 34 |
| h264-1280x720-vfr.mp4 | played | 73 | 58 | 19.8 | 120 | 0.0 | 7.3 | 32 |
| h264-1280x720-noaudio.mp4 | played | 30 | 28 | 30.0 | 120 | 0.0 | 10.9 | 33 |
| aac-audio-only.m4a | played | – | – | – | – | – | – | 4 |
| h264-1280x720-moov-at-end.mp4 | played | 53 | 73 | 29.6 | 120 | 0.0 | 5.6 | 34 |
| broken-truncated.mp4 | failed, Decode | – | – | – | – | – | – | – |
| broken-not-media.mp4 | failed, Decode | – | – | – | – | – | – | – |
| unsupported-ffv1.mov | failed, Unsupported | – | – | – | – | – | – | – |
| missing.mp4 | failed, NotFound | – | – | – | – | – | – | – |

Over HTTP, all 45 requests carried the token and all were range
requests. Without the header, every clip, the broken ones included, ended
in `Failed(Unauthorized)` (the server checks the token before the file).

"Max drift" is the largest gap between a frame's item time and the
player's clock (AVPlayer's clock follows the audio) when the frame was
taken, ignoring 250 ms after a seek, loop or resume. It includes the
frame being taken for the next vsync, up to one 120 Hz refresh early.
The first clip's first frame (190 to 240 ms) includes AVFoundation's
first use in the process; later clips take 30 to 80 ms. The audio-only
clip has no frames, so no first frame, rate or seek. The rotated clip
(140 ms) goes through a video composition. CPU is about a third
of a core here against a fifth in the play example: the lab redraws its
stats text with every window frame.

**Soak:** the 1080p60 clip looped for 600 s. Resident memory went from
112.3 to 113.4 MB (+1.1 MB; range 110.7 to 114.3 MB, no trend). CPU 33%
of one core. 35,600 frames shown, 295 dropped (0.82%): 258 in the 5 s
after the window opened and 37 in the last 5 s, none in the 585 s between
(nine loops). Max drift 15.3 ms. Final state `Playing`.

**Runs that measured the Mac, not the player.** This Mac was in use
during the runs. When another window covers the lab's, macOS throttles
the window's drawing: in one run of three clips the window drew at 15
frames a second and then not at all (two clips timed out); in one full
HTTP run the 1080p60 clip dropped 35% with the window drawing slower;
in one file run a clip took 5.7 s to its first frame. Repeated with the
window in front, each was normal. That is the likeliest explanation for
the one 30 fps run above too. Bench results now carry `window_fps`, so
such a run shows for what it is.

### What it took

1. **GPUI's surface takes one pixel format and one matrix.** The Metal
   renderer in gpui-pre-apple 0.3.12 refuses anything but
   `kCVPixelFormatType_420YpCbCr8BiPlanarFullRange` and converts with a
   hard-coded full-range BT.601 matrix. Most video is limited-range BT.709.
   The output therefore asks AVFoundation for `420f` *and* for BT.601 colour
   properties (`AVVideoColorPropertiesKey`): the frames come out as
   `420f`, `ITU_R_601_4`, `ITU_R_709_2` transfer (checked on the buffers'
   attachments), so colours are right, at the cost of a conversion pass
   VideoToolbox does on the GPU. `MediaInfo.color` still reports what the
   file says (limited, BT.709), read from the track's format description.
   A zero-copy path for limited-range or BT.709 frames needs GPUI's shader
   to read the buffer's attachments: an upstream change (risk R2).
2. **Rotation.** `paint_surface` cannot rotate. For a track with a
   rotation tag the session sets an `AVVideoComposition` built from the
   asset, which applies the track's transform. Unrotated video has no
   composition.
3. **HTTP status.** A 401 surfaces as `NSURLErrorDomain -1013`, a 404 as
   `-1100`, but a 403 comes back as "Cannot Open, this media may be
   damaged" (`AVFoundationErrorDomain -11829`, `OSStatus -12848`) with no
   status anywhere, and `AVPlayerItem.errorLog` is empty for progressive
   download. When an HTTP source fails with a vague error, the session asks
   the server for two bytes with the same headers and reports by that
   status. The probe refuses redirects, so it never sends the headers
   anywhere but the URL the app gave. (Behind a redirect, the same 403
   arrives as `NSURLErrorDomain -1102` / `OSStatus -12660`, which map
   directly.)
4. **Undecodable tracks play as nothing.** AVPlayer "plays" an FFV1 file to
   the end without a picture or an error. The session checks
   `AVAssetTrack.isDecodable` when the item is ready and fails with
   `Unsupported`.
5. **Request headers use an unexported-in-headers key.**
   `AVURLAssetHTTPHeaderFieldsKey` is exported by AVFoundation (it is in
   the SDK's `.tbd`) but declared in no public header, so it is linked by
   hand. It works and every request carries the headers, but App Store
   review has rejected it in the past. **It also follows redirects with
   the headers:** on a 302 from `127.0.0.1` to `localhost`, AVFoundation's
   first request to the new host had no `Authorization`, but its retry did.
   So a server that redirects to another host (a CDN) gets the app's
   credentials. The documented alternative, an
   `AVAssetResourceLoaderDelegate` with a custom scheme doing the HTTP
   ourselves, fixes both and lets the backend decide per redirect. **Done
   2026-11-13 (R6), see "Request headers through our own loader" below.**
6. **Build.** Xcode 26+ ships without the Metal compiler, and gpui-pre-apple
   compiles its shaders in `build.rs`. The example uses gpui-pre-platform's
   `runtime_shaders` feature, so nothing in this repo needs the Metal
   toolchain. Apps that build GPUI's shaders ahead of time need
   `xcodebuild -downloadComponent MetalToolchain`.

### Request headers through our own loader (R6, 2026-11-13)

A URL with headers now gets a made-up scheme (`gpuiav-http`), so
AVFoundation asks the backend's `AVAssetResourceLoaderDelegate` for every
byte range; the backend fetches each with `NSURLSession`, carrying the
headers and `Range`, and streams the bytes back. NSURLSession drops
`Authorization` on every redirect, so the loader puts the headers back on
redirects to the source's origin and leaves them off anywhere else. A URL
without headers keeps AVPlayer's own loading; `AVURLAssetHTTPHeaderFieldsKey`
is no longer used.

Checked by a test with no window (`cargo test -p gpui-av-avfoundation
--test http`, in CI on macOS): a headless GPUI app plays a clip it writes
with Apple's encoder, through the public `VideoPlayer`, from a local
server. With the header the clip plays and seeks and every request carries
the header and a range; without it, `Unauthorized`; a missing file,
`NotFound`; a same-origin redirect keeps the header; a redirect to another
host drops it and keeps the range (the target answers 400 to any
`Authorization`, as signed storage URLs do); a connection cut mid-range
does not hang; an HLS playlist with headers is `Unsupported`.

With `GPUI_AV_CLIPS=clips` the same test plays the tier A corpus over
`/private/`, `/moved/` and `/hop/`, and without the token. All 15 clips
behave as on a local file (11 play and seek; truncated and random bytes
`Decode`; FFV1 `Unsupported`; missing `NotFound`), without the token every
one is `Unauthorized`, and of 390 requests none reached the other host
with the header. Timings, time to `Playing` and to `Seeked`, before the old
option was removed, same run:

| Path | To `Playing` (ms) | Seek (ms) |
|---|---|---|
| Old header option, `/private/` | 25–85, median 45 | 31–138, median 81 |
| Our loader, `/private/` | 27–69, median 66 | 34–90, median 82 |
| Our loader, `/moved/` (same origin) | 25–69, median 66 | 31–132, median 76 |
| Our loader, `/hop/` (another host) | 25–71, median 66 | 35–136, median 80 |

So the loader costs about 20 ms before playback starts, likely the
separate content information request AVFoundation makes first, and
nothing on seeks. Two things it took: AVFoundation passes a delegate's
error on only as a 16-bit OSStatus, so the loader's HTTP statuses travel
as codes -31000 minus the status; and Apple's advice to turn off
`automaticallyWaitsToMinimizeStalling` when a delegate loads the media is
followed.

### The trait

- **Added `Session::stats()`** (frames presented and dropped, default
  zero) and `VideoPlayer::stats()`. Nothing else could report drops, and
  the lab's overlay and bench need them.
- **Stats vanished on failure** (the player dropped its session, and
  `stats()` read zero). Fixed: the player keeps the last counts.
- **`Stats::max_drift`** was added for the bench; this backend fills it
  (see Bench).
- **A failure found at `open` emits no event**, since the player starts in
  `Failed`. Fine for the API, but every app (the example included) has to
  check `state()` right after creating the player as well as subscribing.
- **No frame timing from GPUI.** The session picks the frame for "now"
  from the host clock during paint; the frame is shown at the next vsync.
  At 120 Hz that is at most 8 ms early. A display-link timestamp in
  `Placement` or `Window` would let a session aim at the vsync.
- **State through polling.** The session polls the player every 20 ms on
  GPUI's foreground executor (plus notifications for the end and for
  failures) instead of key-value observing, which needs an Objective-C
  subclass. State changes can be up to 20 ms late; it costs nothing
  measurable.

### Not settled

- **One run at 30 fps.** Most likely macOS throttling a covered window
  (see Bench), not the backend; not reproduced on purpose.
- **Drift is measured against AVPlayer's clock**, which follows the audio
  device, not by listening; a person should still check lip sync on a
  real film (`scripts/fetch-real-clips.sh`).
- **Pixel aspect ratio** is not applied to `natural_size`; no tier A clip
  has non-square pixels.
- Audio was confirmed by the system's audio assertion for the process, not
  by ear.

## Next

- Spec: E1 answered yes; the AVFoundation backend is the macOS backend of
  the POC. Decisions recorded in section 7.
- The lab (L0) took this backend as is; its bench numbers are above.
- Upstream candidates for GPUI: let `paint_surface` take limited-range and
  BT.709 NV12 (read the buffer's attachments), which would remove the
  conversion pass.
