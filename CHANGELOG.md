# Release notes

## 0.1.0 candidate (unreleased)

The first desktop release is for applications embedding playback in an
existing GPUI view. The examples use stock `gpui-pre` 0.3.16. All eight
library crates are still unpublished. Use the [setup instructions](README.md#add-playback-to-an-existing-gpui-app)
and commit the application's lockfile.

- Use `gpui-av-platform` for `media_player`, standalone `audio_player`,
  the video element, state changes, seek completion, looping, track
  selection and captions. Applications can supply their own controls.
- Optional `gpui-av-player` provides controls and one active attachment.
  Choose `release_on_close()` to release the previous decoder even if a
  view still holds its handle. Closing a player is permanent.
- Applications can open local files or URLs. Authenticated GStreamer
  playback requires libsoup 3. Malformed headers fail before opening a
  decoder. Library diagnostics omit source URLs and header values.
- On macOS, closing during a seek cancels the pending operation so
  AVFoundation can release the playback item. Open players on the main
  thread. A fully covered GPUI window can keep playing audio while
  drawing pauses until the window becomes visible again.
- On local GStreamer playback, switching between audio tracks with
  different sample rates now flushes queued samples before activating
  the new input. Network streams and switches during pending seeks
  keep the regular playbin path.
- Windows handles paused seeks and looping before the first paint and
  checks local MP4 media boxes for explicit overruns. Standalone audio
  can use the GStreamer fallback when native output is unavailable.

### Compatibility and verification

[Matty](https://github.com/karyalabs/matty/pull/1996) uses its own GPUI
pin and downloads attachments through its authenticated sync client.
The separate [packaged consumer](docs/desktop-release.md) uses stock GPUI.
Device output, formats and track support depend on installed components.
See the [release evidence](docs/spec.md#candidate-evidence) before relying
on a particular platform. Muted CI cannot verify audible sound or lip sync.
The browser backend, HDR, renderer patches and performance experiments are
outside this desktop release.
