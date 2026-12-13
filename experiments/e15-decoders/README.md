# E15 — How much does GStreamer's decoder choice cost?

Can smaller system decoders reduce the Linux player's resident memory
without increasing CPU, losing frames or changing decoded samples?

## Setup

Debian 13, Xeon Platinum 8573C with four cores of quota and 16 GiB,
GStreamer 1.26.2, Rust 1.100.1 and stock GPUI 0.3.16. Xvfb at 1280×800,
Mesa lavapipe, no GPU or sound card. The muted player uses the automatic
audio fallback. No native overlay, GPUI patch or planar feature. Both
children used the same writable cache and the same verified H.264/AAC
excerpt of *Big Buck Bunny*, © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Both sides run the **same executable**. The baseline lets GStreamer
choose the system defaults (avdec_h264 and avdec_aac here). The second
child process raises the rank of openh264dec and faad for this probe
only. Never override an application's plugin ranks from the library.
A different system may have hardware decoders, different plugin
priorities or a different build of libav.

The stored runs used the default-path E13 binaries from 972522f,
before adding the diagnostic hooks. GStreamer's factory debug output
confirmed both candidate decoders. Use the current build for a repeat
with explicit decoder preflight. The preflight checks the video and
audio factories and the negotiated sink format. E11's backend probe
also requests timing statistics. The full player runs without statistics
during measurement.

Install NumPy for the sample check and supply the listed GStreamer
plugins separately. On an isolated Linux software test host, run from
the repository root. Set SERVER_PID to the Xvfb PID to include its CPU
in a separate field.

```sh
scripts/fetch-real-clips.sh --sample
export CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64
cargo build --release --locked -p gpui-av-lab --example backend --example pacing
python3 -m unittest discover -s experiments/e15-decoders
bash experiments/e15-decoders/run.sh /tmp/gpui-av-e15
python3 experiments/e15-decoders/sync.py --check avdec_aac
```

Use a new output directory. [E13](../e13-reference/) describes the
lifecycle probe and [E11](../e11-backend/) describes the windowless
probe. Fresh processes in AB, BA, AB, BA order. Three seconds warmup
then ten seconds of playback each. CPU is process time as a percentage
of one core. RSS is resident process memory sampled at the end, including
shared pages. It is neither unique memory nor peak allocation. The
post-release sample follows player removal by 500 ms with the application
still running. Values are medians except total reported drops across 40 s
per build. No physical scanout, power or speaker latency measurements.

## Results

[Full controls](player.jsonl) at 800×530 with an 800×450 picture.

| Metric | System default | OpenH264 + FAAD |
| --- | ---: | ---: |
| CPU | 34.27% | 35.42% |
| RSS | 170.36 MiB | 147.48 MiB |
| Pictures/s | 23.90 | 23.95 |
| Total drops | 3 | 3 |
| First picture | 420.63 ms | 284.23 ms |
| Worst observed clock offset | 70.81 ms | 25.74 ms |
| Paused CPU | 0.65% | 0.38% |
| Paused seek p95 | 55.17 ms | 55.60 ms |
| RSS after release | 165.80 MiB | 135.81 MiB |

RSS fell in every pair, while CPU increased in three pairs. In a
separate mapping inspection the default player mapped libavcodec,
libavfilter and several speech synthesis libraries. The alternative
process did not map libavcodec during that check. Library loading can
affect retained RSS long after a session ends. Do not attribute that
entire difference to frame buffers or extrapolate it to a second player
in a process that has already loaded libav.

[Audio only](audio.jsonl) disables video decoding. [Unmounted video](backend.jsonl)
keeps the decoder playing with no picture element. Both recorded zero
image copies. Neither measures displayed frames.

| Metric | Audio default | FAAD | Video default | OpenH264 + FAAD |
| --- | ---: | ---: | ---: | ---: |
| CPU | 1.18% | 1.43% | 4.33% | 4.96% |
| RSS MiB | 54.16 | 30.53 | 66.09 | 42.51 |
| Playing event ms | 133.37 | 65.54 | 155.38 | 88.18 |
| Seek event ms | 1.89 | 3.43 | 28.82 | 34.55 |
| Paused CPU | 0.22% | 0.30% | 0.20% | 0.15% |
| RSS after release MiB | 54.49 | 30.81 | 68.04 | 43.53 |

## Output equivalence and decision

The [full file check](quality.json) compared hashes in order for every
640×360 I420 frame from explicit GStreamer decoders. All 1,440 pictures
matched. This checks pixel bytes only. It does not check timestamps,
color metadata or the monitor.

The 22,050 Hz stereo float audio differed. avdec_aac returned 1,325,095
samples per channel and faad returned 1,325,056. Both first buffers
had PTS zero in separate GStreamer identity traces. At 1, 10, 40 and 56
seconds the left channel's best cross-correlation within ±2,048 samples
placed the matching signal 1,024 samples later in the avdec_aac stream.
That's **46.44 ms** of relative timing difference despite only 39 samples
of total length difference. The aligned overlap had RMS difference
0.0000088 across the two channels. This comparison establishes neither
an absolute lip-sync reference nor which decoder is correct. To see
the original timestamps, run the audio pipeline from verify.py with
`identity silent=false ! fakesink sync=false` replacing fdsink and
`GST_DEBUG=identity:7`.

### Known timing reference

[The synchronization probe](sync.py) generates four temporary four-second
MP4s using system FFmpeg 7.1.5 with libx264 and AAC. A white frame and a
50 ms tone start together at seconds 1, 2 and 3. Run both decoder pairs
without a GPUI window and convert segment timestamps to running time
using GStreamer identity before matching buffers to their timestamps.
Compare the first sample above 0.1 absolute amplitude with the start of
the corresponding bright frame. Negative means audio leads video.

| Sample rate | MP4 edit list | Default error ms | Alternative error ms |
| --- | --- | ---: | ---: |
| 22,050 Hz | yes | +0.045 to +0.091 | −46.395 to −46.349 |
| 22,050 Hz | no | +0.017 to +0.063 | −46.423 to −46.377 |
| 48,000 Hz | yes | +0.042 | −21.292 |
| 48,000 Hz | no | −0.028 | −21.361 |

[All 12 events](sync.json) per pair are recorded. The default pair
passes the 1 ms fixture tolerance and the alternative fails
(`--check faad`). The tolerance only checks generated decoded onsets,
well above the threshold crossing delay, before real output devices.
It is not a perceptual or speaker latency threshold. The offset is
consistent with one AAC frame. This does not isolate which component
handles priming differently. Do not compensate all sources by a constant.

Keep system priorities. The RAM improvement came with higher CPU and
a measurable timing regression. Gate future decoder changes on this
fixture and repeat with real devices before making a playback claim.

## Read the negotiation log

Set `GPUI_AV_GSTREAMER_STATS=1` before opening media. A decoder line
reports a negotiated static output pad. The appsink line reports the
image input after any conversion. The suffix indicates the allowed
formats. A BGRA result with `appsink-i420-or-bgra` means negotiation
selected the packed fallback. `appsink-bgra` means the pipeline only
offered packed output. Unknown or dynamic decoder pads may have no
entry. A track change can produce additional entries. Caps describe
the negotiated memory contract. GPU decoding, surface import, copying
and compositor scanout each require separate verification.

## Credits and licensing

The experiment uses the system runtime through public GStreamer APIs.
No codecs, plugins, media or third-party implementation code are bundled.
The diagnostics use GStreamer's [playbin element setup](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-base/gst/playback/gstplaybin2.c)
(© 2007 Wim Taymans, 2011 Sebastian Dröge, 2013 Collabora Ltd.) and
[caps features](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gstreamer/gst/gstcapsfeatures.c)
(© 2013 Collabora Ltd., Sebastian Dröge), both LGPL-2.0-or-later.
The distinction between decoder and renderer capabilities follows
Mohamed A.'s [Alhazen output negotiation](https://github.com/alhazen-rs/alhazen-core/blob/a623cbe54a221bc51a4a6884ce39deb70e8538a2/src/output.rs)
(Apache-2.0, Copyright 2026 Mohamed A.) and Daniel Bohan Zhu's
[gpui-media Linux plane handling](https://github.com/zhu0210/gpui-media/blob/e093688e578f53afcaa51710155f0faf1628a6b6/src/linux.rs)
(Apache-2.0 option). See [E9](../e9-renderer/) for license and NOTICE links.

- GStreamer libav [video](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-libav/ext/libav/gstavviddec.c)
  and [audio](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-libav/ext/libav/gstavauddec.c)
  wrappers, LGPL-2.0-or-later, © 1999 Erik Walthinsen and for audio
  © 2012 Collabora Ltd., Sebastian Dröge. The underlying FFmpeg build
  has [its own licensing conditions](https://ffmpeg.org/legal.html).
- [GStreamer OpenH264 decoder](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-bad/ext/openh264/gstopenh264dec.cpp),
  © 2014 Ericsson AB, BSD-2-Clause. [Cisco OpenH264](https://github.com/cisco/openh264/tree/v2.6.0/codec/decoder),
  Debian libopenh264-8 2.6.0+dfsg-2, © 2004–2013, 2022 Cisco Systems,
  BSD-2-Clause with per-file exceptions. Patent terms for Cisco's
  binaries are separate from the source license.
- [GStreamer FAAD wrapper](https://github.com/GStreamer/gstreamer/blob/1.26.2/subprojects/gst-plugins-bad/ext/faad/gstfaad.c),
  © 2003 Ronald Bultje, 2006 Tim-Philipp Müller, LGPL-2.0-or-later.
  The installed plugin identifies as GPL. [FAAD2](https://github.com/knik0/faad2/tree/2.11.2/libfaad),
  Debian libfaad2 2.11.2-1, GPL-2.0-or-later, © 2002–2005 M. Bakker,
  Ahead Software AG and Nero AG. “Code from FAAD2 is copyright (c) Nero AG, www.nero.com”.
  These licenses were checked against the upstream plugin headers,
  gst-inspect and Debian copyright files. This is a comparison of
  installed system components and supplies no redistribution rights.
