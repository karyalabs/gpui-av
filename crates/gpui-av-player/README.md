# gpui-av-player

Audio and video controls for GPUI. Video fills its parent and audio uses
only the height of the controls. You choose the source, the backend and when to play.
Keeping your own player handle lets your app seek, select tracks and
subscribe to errors without going through the controls.

## Run the example

From the repository root on a desktop with the native playback backend
installed (GStreamer on Linux), run

```sh
scripts/fetch-real-clips.sh --sample
cargo run -p gpui-av-player --example player -- "clips/real/Big Buck Bunny.mp4"
```

The sample is *Big Buck Bunny*, © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
You can also pass a file or URL of your own.

## Embed in a desktop app

In an existing GPUI app add one dependency. The crates are unpublished.
Keep your current GPUI platform setup. Pin the Git commit in Cargo.lock.

```toml
# For the workspace version, gpui-pre = "=0.3.12"
gpui-av-player = { git = "https://github.com/karyalabs/gpui-av.git" }
```

For a host pinned to **gpui-pre 0.3.16** such as Matty, use this line
instead. That snapshot implements IntoElement for every Element.
The feature omits the corresponding implementation in gpui-av.

```toml
gpui-av-player = { git = "https://github.com/karyalabs/gpui-av.git", features = ["gpui-0-3-16"] }
```

A separate Linux app used Matty's GPUI 0.3.16 patches and Rust 1.100.1
to play the sample in a clipped message-sized container. Check for
multiple versions of gpui-pre with `cargo tree -d`. Other snapshots
between the two tested versions may have API differences.

### Attachments

Create one view on demand when a user opens a downloaded attachment.
For example, use the completed local path from Matty's
[`DownloadState::Done`](https://github.com/karyalabs/matty/blob/1a62f9c60f1132418312f9d83c6513b74ec2635f/crates/matty-sync/src/download.rs).
Keep it in the host, outside the render method. This avoids creating
a decoder for every message or handing chat credentials to the player.

```rust
use gpui::{App, AppContext, Entity};
use gpui_av_player::{PlayerView, Source};

fn open_attachment(path: std::path::PathBuf, voice: bool, cx: &mut App) -> Entity<PlayerView> {
    let source = Source::file(path);
    let view = cx.new(|cx| if voice {
        PlayerView::audio(source, cx)
    } else {
        PlayerView::from_source(source, cx)
    });
    let player = view.read(cx).player().clone();
    player.update(cx, |p, _| p.play());
    view
}
```

The helpers respect an existing default backend. Otherwise they use
the platform backend without modifying application globals. For a custom
session use `PlayerView::new(existing_player, cx)`.

In the parent's render method, use `div().size_full().child(self.view.clone())`.
Set the parent's height or give it a flex allocation. Dropping the last
handle to the view and player releases the playback session. Removing
the view alone leaves an independently retained player running.

The controls stay below the video so the browser overlay can share the
layout. File paths are for desktop apps. In a browser use a URL and the
web backend, where playback may need a user gesture. The buttons cycle
through tracks the backend reports. Use `VideoPlayer::set_subtitles` for
sidecar files.

### Standalone audio

```sh
cargo run -p gpui-av-player --example audio -- song.wav
cargo run -p gpui-av-player --example audio -- "clips/real/Big Buck Bunny.mp4"
```

To build your own music player, keep an entity without mounting a view.

```rust
use gpui_av_player::{Source, audio_player};
let player = audio_player(Source::file(path), cx);
player.update(cx, |p, _| p.play());
```

Use `pause()`, `seek(Duration)`, `position()` and `state()` on that entity.
For a custom backend, `Source::audio_only()` carries the same request.
The compact view omits picture, captions and fullscreen. GStreamer
disables video and text, skips video/image decoders and uses no frame
appsink. Windows requests Media Foundation audio-only mode. macOS
omits the AVFoundation video output. Browsers use an HTML audio element.
System players control internal decoding. Mixed files may still require
reading and demultiplexing the entire file. This uses the same installed
media runtime as video playback.

## Lower CPU use on a local X11 desktop

For a single opaque rectangular picture with no menus or GPUI elements
covering it, allow GStreamer to present through a native child window.
The controls stay in GPUI. Try it from a checkout with

```sh
cargo run --release -p gpui-av-player --example player -- "clips/real/Big Buck Bunny.mp4" --overlay
```

```rust
let view = cx.new(|cx| PlayerView::new(player.clone(), cx).with_native_overlay());
```

With custom controls, use `video(&player).prefer_native_overlay(true)`.
Check `player.presenter()` after paint for `"overlay"`. GPUI no longer
receives per-picture repaints while the overlay is active. Use a timer
for a playback clock as PlayerView does.

The child follows rectangular clipping and resizing. It sits above the
GPUI scene, so keep the default presenter for overlapping menus, multiple
views of one player, transparency, rounded masks and in-scene captures.
Use `VideoPlayer::set_subtitles` for sidecar files. That and selecting a
text track restore the GPUI image path so captions can draw. A separate
`captions(...).subtitles(...)` element cannot signal the player to do this.
Wayland and unsupported displays keep the regular backend.

[Measurements and reproduction](../../experiments/e2-gstreamer/x11-overlay/README.md)

## Keyboard

Focus the player by clicking in it. Shortcuts apply only while it has focus.

| Key | Action |
| --- | --- |
| Space | Play or pause |
| Left / Right | Seek five seconds when the duration is known |
| Home | Seek to the start |
| Up / Down | Change volume by five percentage points and unmute |
| M / L | Toggle mute or repeat |
| F / Escape | Toggle or leave fullscreen when enabled |

For a dedicated video window, opt in with
`PlayerView::new(player, cx).with_window_fullscreen()`. This acts on the
whole host window. An embedded view leaves window management to its host
by default.
