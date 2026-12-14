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
You can also pass a file or URL of your own. For an individual local
video on Linux, append `--low-memory` after the path. The same option
in an app is `Source::file(path).prefer_low_memory()`. GStreamer can
reduce read-ahead for small H.264 MP4s and decoder parallelism for
small H.264 MKVs. This can increase CPU use or seek latency. Other
sources and backends keep their existing behavior.

## Embed in a desktop app

In an existing GPUI app add one dependency. The crates are unpublished.
Keep your current GPUI platform setup. Pin the Git commit in Cargo.lock.

```toml
# In an app using gpui-pre and gpui-pre-platform 0.3.16
gpui-av-player = { git = "https://github.com/karyalabs/gpui-av.git" }
```

This workspace uses Rust 1.100.1 and stock GPUI 0.3.16 from crates.io.
Use the same versions in your app. No GPUI patch section is needed.
The earlier `gpui-0-3-16` feature is accepted for compatibility and
no longer required. Check for duplicate GPUI versions with `cargo tree -d`.

Hosts still on 0.3.12 can pin gpui-av to
`1c0f3425047987ad38d49c212c57a4c48393f799` until they upgrade.

### Attachments

For chat, store one `AttachmentPlayer<Id>` in the parent view. Use a
unique attachment ID, including when a message has several files. Rows
can ask for a view every render without opening a decoder.

```rust
use gpui_av_player::{AttachmentPlayer, Source};

// Once, as a field of the parent view.
let mut playback = AttachmentPlayer::<String>::default();

// In the click handler, after the file has been downloaded.
let source = Source::file(path);
playback.open(id.clone(), if voice { source.audio_only() } else { source }, cx);
cx.notify();

// In render, inside the matching row. Give video a height.
let row = div().children(playback.view_for(&id));

// On dismissal or when leaving the channel.
playback.close(cx);
cx.notify();
```

Opening another file pauses the old player before starting the new one.
Mute and volume carry over. Open the same ID again to retry a download.
By default, another handle can resume the old session. If your app
keeps old views in a cache, use this configuration to release playback
resources on switch, retry or dismissal even while those handles live.

```rust
let mut playback = AttachmentPlayer::<String>::default().release_on_close();
```

For direct video or audio handles, call
`player.update(cx, VideoPlayer::close)`. This ends playback for every
handle to that entity. A closed view renders no controls or picture.
The player keeps its media information and final statistics. Create a
new player to reopen the source. Use `pause()` for a resumable stop.
Hosts matching every playback state need to handle the new
`PlaybackState::Closed` variant.
Scrolling a row out of view leaves playback running. The timeline
timer stops when the controls are fully clipped or removed from layout,
even if the host retains the view. It resumes when the controls return
and video frames are not already updating the timeline.
See the [runnable attachment list](examples/attachments.rs).

For a single embedded player, create one view on demand.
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
