# gpui-av

Audio and video playback for [GPUI](https://www.gpui.rs) apps, using each platform's own
decoders: AVFoundation on macOS, Media Foundation on Windows, GStreamer on
Linux, and the browser on the web.

A Karya Labs community project; not part of or endorsed by Zed.

**Preparing 0.1.0 for Linux, macOS and Windows.** Matty is the first
consumer. See the [release checklist](docs/spec.md), [candidate notes](CHANGELOG.md)
and [desktop checks](docs/desktop-release.md). The crates are
unpublished. Renderer experiments are [on hold](docs/research.md).

## Add playback to an existing GPUI app

Use one media dependency for custom controls or standalone audio.
The desktop workspace uses Rust 1.100.1 and stock `gpui-pre` and
`gpui-pre-platform` 0.3.16. Keep your GPUI source and version consistent
across the app. Pin the tested Git revision in your lockfile.

```toml
[dependencies]
gpui-av-platform = { git = "https://github.com/karyalabs/gpui-av" }
```

```rust
use gpui_av_platform::{Source, audio_player, media_player, video};

// Keep the returned entity in your view.
let source = Source::file(path);
let player = if voice_note {
    audio_player(source, cx)
} else {
    media_player(source, cx)
};
player.update(cx, |p, _| p.play());

// For video, render inside a sized parent
video(&player).size_full()
```

The helpers use your registered backend or choose the platform default.
Use `player.update(cx, |p, cx| p.close(cx))` when dismissing a preview.
Subscribe to `PlayerEvent::StateChanged` for errors and completion.
See the runnable [video](crates/gpui-av-platform/examples/play.rs) and
[windowless audio](crates/gpui-av-platform/examples/listen.rs) examples.
The following controls are optional.

## Desktop prerequisites

Build with the [GPUI platform dependencies](https://www.gpui.rs/) for your OS.
No GPUI patch, overlay or bundled codec is required for the desktop examples.

| System | Runtime |
| --- | --- |
| Linux | GStreamer 1.x with the plugins for your files. Authenticated HTTP(S) also requires libsoup 3. |
| macOS | AVFoundation. Install GStreamer separately for additional codec support. |
| Windows | Media Foundation and a working audio output. Windows N editions may need the Media Feature Pack. GStreamer is an optional fallback. |

For the Linux playback checks on Ubuntu or Debian, install the runtime
packages below. The checks also use FFmpeg to prepare local fixtures.

```sh
sudo apt-get install gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
    gstreamer1.0-plugins-bad gstreamer1.0-libav libsoup-3.0-0 ffmpeg
```

Use `Source::file(path)` after downloading an attachment, as Matty does.
For streaming, pass a URL to `Source::url` and set request headers with
`.header("Authorization", value)`. Keep tokens out of logs. See the
[network checks](docs/desktop-release.md#network-sources) for limitations.
Handle [errors](crates/gpui-av/src/error.rs) by kind. Create a fresh
player after replacing a failed source or refreshing credentials.

## Play attachments in a message list

Use [AttachmentPlayer](crates/gpui-av-player/README.md#attachments) to open
a video or voice note on click. Switching files pauses the previous one
by default. If the host caches old handles, use
`AttachmentPlayer::default().release_on_close()` to release each
previous session permanently on switch or dismissal.
The example below uses the same movie for a video and an audio-only row.

```sh
scripts/fetch-real-clips.sh --sample
clip="clips/real/Big Buck Bunny.mp4"
cargo run --release -p gpui-av-player --example attachments -- "$clip" --audio "$clip"
```

## Embed a player with controls

Add [`gpui-av-player`](crates/gpui-av-player/README.md) to a GPUI app
for an embeddable view with a timeline, captions, track selection, volume
and keyboard controls. It uses the platform backend automatically unless
your app has registered its own.

```rust
// In the host constructor, keep the view as a field.
let view = cx.new(|cx| gpui_av_player::PlayerView::from_source(source, cx));
let player = view.read(cx).player().clone();

// In render, give the player a sized parent.
div().size_full().child(self.view.clone())
```

The app owns the playback policy. Use `player.update(cx, |p, _| p.play())`
to start automatically. To try the [standalone example](crates/gpui-av-player/examples/player.rs)
with the sample below, run

```sh
scripts/fetch-real-clips.sh --sample
cargo run -p gpui-av-player --example player -- "clips/real/Big Buck Bunny.mp4"
```

For one local video in a standard Linux build, use
`Source::file(path).prefer_low_memory()` or pass `--low-memory` after
the path in the example. GStreamer can shorten decoded read-ahead for
small H.264 MP4s or limit decoder workers for small H.264 MKVs. This
leaves network buffering, audio-only sources and color conversion alone.
[E58](experiments/e58-queue/) measured a median paired saving of
1.56 MiB for MP4 with controls and sound. CPU rose in five of eight
pairs. Other backends can ignore the preference.

Two experimental Cargo features on `gpui-av-player` and
`gpui-av-platform` can reduce memory use on stock GPUI. Cargo features
apply across the build. Neither requires a GPUI patch or overlay.

- `gstreamer-planar` keeps normal buffering. On 64-bit Linux it can
  delay color conversion until the player needs a picture for a small
  local H.264 MP4. BGRA remains available as a fallback. In [eight
  Linux pairs](experiments/e50-planes/) the median paired saving was
  2.14 MiB with controls and sound. CPU results varied.
- `gstreamer-low-memory` also shortens the decoded queue on eligible
  local SD H.264 MP4s. [E41](experiments/e41-combined/) measured
  about 4 MiB saved with an earlier build. For small local H.264 MKVs
  up to 30 fps it can limit decoder workers. [E53](experiments/e53-workers/)
  saved 7.99 MiB in the median matched player comparison with equal
  frame counts. Full-player CPU, seek time and clock drift increased.
  Both paths are experimental.

```sh
cargo run --release -p gpui-av-player --features gstreamer-planar --example player -- "clips/real/Big Buck Bunny.mp4"
```

On a local Linux X11 display, append `--overlay` after the file path to
try the lower-CPU [native presenter](crates/gpui-av-player/README.md#lower-cpu-use-on-a-local-x11-desktop).
It suits a rectangular player without content drawn over the picture.

## Audio only

Use the compact transport for a voice message or keep just the playback
entity for your own UI. Either option can play the soundtrack of a movie.

```rust
use gpui_av_player::{PlayerView, Source, audio_player};

// With built-in controls
let voice = cx.new(|cx| PlayerView::audio(Source::file(path), cx));

// Or without a window or view
let music = audio_player(Source::url(url), cx);
music.update(cx, |player, _| player.play());
```

Try `cargo run -p gpui-av-player --example audio -- song.wav`.
For a standalone process with no window, run
`cargo run -p gpui-av-platform --example listen -- song.wav`.
The [listen example](crates/gpui-av-platform/examples/listen.rs)
uses GPUI's headless event loop and exits on completion or failure.
In an existing GPUI app, keep using your app's event loop.
See [attachment integration and platform details](crates/gpui-av-player/README.md).

## Build your own controls

```rust
// Once, at startup: the right backends for this platform, tried in order.
gpui_av_platform::init(cx);

// A player, from a file or a URL with the headers it needs.
let source = Source::url(url).header("Authorization", token);
let player = cx.new(|cx| VideoPlayer::new(source, cx));
player.update(cx, |player, _| player.play());

// In render:
video(&player).object_fit(ObjectFit::Contain).size_full()
```

If playback is occasional, call `gpui_av_platform::init_on_demand(cx)`
in place of `init(cx)`. It keeps the same backend order and waits to
load GStreamer until a player tries it. This avoids a plugin scan for
unused players and files handled by the system backend. The first
GStreamer open can take longer, especially with a cold registry.
Keep the default for frequent playback. Warm Linux video trials showed
more dropped frames with on-demand loading. See [E62](experiments/e62-loading/)
for both Linux and Windows measurements.

A whole app that plays a file or a URL is
[`crates/gpui-av-platform/examples/play.rs`](crates/gpui-av-platform/examples/play.rs)
(about 80 lines):

```sh
cargo run -p gpui-av-platform --example play -- film.mkv
```

`gpui-av-platform` uses AVFoundation on macOS, Media Foundation on Windows,
GStreamer on Linux and the browser on the web. On macOS and Windows,
GStreamer can provide a desktop fallback. Matroska
and WebM, which AVFoundation and some browsers do not open, are remuxed to
MP4 as they play (`gpui-av-remux`, nothing is decoded) so the platform's
own decoders still play them. Each backend is a cargo feature. To choose your own order, or add a backend of your own,
build a `gpui_av::Fallback` and pass it to `gpui_av::set_default_backend`.

## Try it

Try a one-minute excerpt from [Big Buck Bunny](https://www.bigbuckbunny.org/)
© Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/),
via [MediaElement](https://github.com/mediaelement/mediaelement-files).

```sh
scripts/fetch-real-clips.sh --sample
cargo run -p gpui-av-lab
```

Click the timeline to jump or drag to preview a time and release to seek.
Blue shows playback progress, grey shows buffered ranges and amber shows
the pending seek. The timeline appears once the clip has a known length.

The lab also plays any folder of videos, natively or in a browser:

```sh
cargo run --release -p gpui-av-lab -- ~/Movies   # macOS

scripts/web setup            # once: the wasm toolchain pieces
scripts/web serve ~/Movies   # then open http://127.0.0.1:8090/
```

`scripts/fetch-real-clips.sh` fetches Blender's open films for judging
playback by eye and ear; `scripts/make-clips.sh` makes the synthetic clips
the bench uses. No video is committed here.

Part of [Karya Labs](https://github.com/karyalabs), alongside
[Matty](https://github.com/karyalabs/matty) and
[gpuicn](https://github.com/karyalabs/gpuicn).

## Layout

- `docs/spec.md`: the plan of record.
- `crates/gpui-av`: the API: the `VideoPlayer` entity, the `video()` element
  and the public `Backend` trait. No `unsafe`, no platform types.
- `crates/gpui-av-player`: optional controls around an existing player entity.
- `crates/gpui-av-avfoundation`: the macOS backend (AVFoundation).
- `crates/gpui-av-web`: the web backend (a `<video>` element kept over the
  GPUI element, on top of the canvas).
- `crates/gpui-av-gstreamer`: the Linux backend (GStreamer, loaded at run
  time). It also builds for macOS and Windows, where it is used if
  GStreamer is installed. Hosted Windows CI exercises standalone WAV fallback.
- `crates/gpui-av-mediafoundation`: the Windows backend (Media
  Foundation's media engine).
- `crates/gpui-av-platform`: picks the platform's backends in one call;
  its `play` example is the quick start.
- `crates/gpui-av-remux`: Matroska and WebM to fragmented MP4 (and HLS),
  in pure Rust, for AVFoundation and browsers.
- `lab/`: `gpui-av-lab`, the playground. `cargo run -p gpui-av-lab -- clips/`
  plays a folder. With no arguments it plays films from `clips/real` or
  waits for you to pick a test pattern if the folder has no films.
- `scripts/`: the web build and its server (`web`, `serve.py`), the clip
  scripts, and a dev-only virtual screen for measuring on a Mac in use.
- `experiments/`: one folder per experiment, each with a README holding the
  question, setup, result and numbers.

## License

MIT
