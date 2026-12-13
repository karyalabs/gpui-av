# gpui-av-player

A GPUI view for a single `gpui_av::VideoPlayer`. It fills the space its
parent gives it. You choose the source, the backend and when to play.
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

The crates are unpublished. For an existing GPUI app, pin all three
crates to the same Git revision. This combination was tested in a
separate Linux application with stock `gpui-pre` 0.3.12. Keep your
app's existing GPUI platform and window setup.

```toml
[dependencies]
gpui = { package = "gpui-pre", version = "=0.3.12", default-features = false }
gpui-av = { git = "https://github.com/karyalabs/gpui-av.git", rev = "d3e31de3ccf2d691fe211a12c00665690ee0fcea" }
gpui-av-platform = { git = "https://github.com/karyalabs/gpui-av.git", rev = "d3e31de3ccf2d691fe211a12c00665690ee0fcea" }
gpui-av-player = { git = "https://github.com/karyalabs/gpui-av.git", rev = "d3e31de3ccf2d691fe211a12c00665690ee0fcea" }
```

To work against a sibling checkout, replace the Git and revision fields
on **all three** dependencies with the corresponding local paths, such
as `gpui-av-player = { path = "../gpui-av/crates/gpui-av-player" }`.
Mixing sources can create two distinct `VideoPlayer` types. Check for
duplicates with `cargo tree -d`.

Call `gpui_av_platform::init(cx)` once at startup. In the parent constructor,
create the entities once and retain the view as a field.

```rust
use gpui::{AppContext, Entity};
use gpui_av::{Source, VideoPlayer};
use gpui_av_player::PlayerView;

let player = cx.new(|cx| VideoPlayer::new(Source::file(path), cx));
let view: Entity<PlayerView> = cx.new(|cx| PlayerView::new(player.clone(), cx));
player.update(cx, |player, _| player.play());
```

In the parent's render method, use `div().size_full().child(self.view.clone())`.
Set the parent's height or give it a flex allocation. Dropping the last
handle to the view and player releases the playback session. Removing
the view alone leaves an independently retained player running.

The controls stay below the video so the browser overlay can share the
layout. File paths are for desktop apps. In a browser use a URL and the
web backend, where playback may need a user gesture. The buttons cycle
through tracks the backend reports. Use `VideoPlayer::set_subtitles` for
sidecar files.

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
