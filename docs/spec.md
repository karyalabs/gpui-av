# gpui-av: spec

Status: experiment. Nothing here is a promise yet. This file is the plan of
record; change it in the same pull request as the work that changes the plan.

`gpui-av` is a community crate from Karya Labs, not part of Zed's GPUI.
The name says what it is: audio and video for GPUI. (Zed's own `gpui-media`
crate is unrelated macOS bindings.)

## Delivery order (December 2026)

**Goal.** Minimize the cost of each active and paused session. Deliver the
source cadence with all controls on stock GPUI at about 30% of one CPU
core, with less process memory than the paired baseline. For now, 30.x%
is acceptable. Report the median, how many individual runs used less
than 31% before rounding, and how many of those also had zero reported
drops. Evaluate memory, sync and picture delivery separately. No overlay, frame
skipping, smaller picture or silent removal of features to pass. Publish
separate software and physical GPU results. A windowless result only
describes a player without a mounted video element.

Work in this order. Close an item with linked measurements or tests.

1. [x] Separate the decoder from the window in the lab. Record playback,
   startup to Playing, paused CPU, seek completion and post-release RSS.
   [E11](../experiments/e11-backend/README.md) also tests returning to
   a paused video after seeking with the view removed.
2. [x] [Linux bus notifications](../experiments/e11-backend/notifications/README.md)
   reduced paused CPU for both video and audio. [E28](../experiments/e28-captions/)
   now collects embedded captions on demand. The 20 ms deadline remains
   for transitions and fallback. With captions, paused CPU fell from
   1.22% to 0.14% for the backend and 1.28% to 0.44% with controls.
   Active video measured 33.85% CPU and 185.96 MiB RSS with one drop
   in four runs of the captioned remux. Keep the original MP4 target
   separate. Seek, error and timed cue probes passed.
   [E66](../experiments/e66-paused/) tested parking paused local
   video until a bus event or command. Windowless paused CPU fell
   from 0.187% to 0.043%, but full player drops rose from 11 to 34
   and maximum drift increased in all eight pairs. Keep the timer.
   An empty stock X11 window took 124–127 voluntary foreground switches
   in two seconds without rendering its view. Separate window event
   processing from player redraws when measuring idle CPU.
   The 100-cycle teardown probe checks handle release, RSS and descriptors.
   [E43](../experiments/e43-audio/) verifies unmuted sample delivery
   through a private PulseAudio monitor. Original gpui-av used 1.46%
   CPU and 50.73 MiB RSS vs mpv 2.85% and 47.21 MiB. Both matched
   the reference soundtrack. In eight separate pairs, Linux local
   audio-only playback on a working bus watcher now sleeps between
   messages. Paused CPU fell from 0.187% to 0.061%, voluntary main
   thread switches from 70 to 8 and active CPU stayed at 1.74%.
   The final four audio pairs measured 1.58% CPU and 50.60 MiB RSS
   vs mpv 2.65% and 47.10 MiB. Including the instrumented sound
   server over eight seconds gave 2.19% vs 4.12% CPU. Both matched
   the soundtrack with no change in offset across five seconds.
   Keep video, network and watcher fallback deadlines. Confirm
   physical speaker timing independently.
   Keep profiling cold startup and retained memory. Limiting glibc arenas
   in one diagnostic flattened the growth over 100 opens. Do not change
   host allocator settings in the library. The combined E11
   changes measured 35.51% CPU in the full player with no RSS win.
3. [ ] Use the [E13 external baselines](../experiments/e13-reference/README.md)
   as well as gpui-av's previous release. In the Linux CPU-only run
   mpv x11 reached 24.05% CPU and 79.83 MiB RSS. That is a stronger
   software target than the 30% milestone. Do not compare across
   machines. Run the native video and audio references on real GPUs
   and sound devices before making a platform claim.
   [E40](../experiments/e40-native/) probes audio and visible video
   independently on each host. Require paired runs with matched audio
   and display routes before ranking players.
   On hosted macOS, audio used 43.19–43.42 MiB RSS with AVFoundation
   and 123.58–132.30 MiB with mpv null audio. Video overran the
   sampling window. Windows failed audio sink creation and a paused
   video seek. E40 now preserves completed phases through a failed
   seek or process exit and separates Windows event tracing from
   timing. On Windows the clock reached 4 s without a seek event
   or a new picture. Bounded frame requests after paused seeks gave
   20/20 completions and exact picture timestamps on Windows.
   Audio-only failed to create the media sink. Distinguish unavailable
   playback output from unsupported codecs. Check WASAPI and the
   platform fallback separately, then retest with physical speakers.
   The E40 audio probe waits up to 20 seconds for Playing before
   starting warmup. Hosted Windows GStreamer fallback reached Playing
   in 7.55 s with 2.03% CPU and 55.53 MiB RSS during playback. mpv
   WASAPI timed out. Keep physical sound delivery open. Windows video
   delivered 240/240 pictures and 20/20 exact seeks. Hosted macOS
   video again exceeded the time window and lost 29 pictures.
   [E63](../experiments/e63-cadence/) reconciled all 427 and 284 source
   intervals in two long hosted Mac runs with zero reported losses.
   Both missed the ten-second window. Read CPU at timer wake, record
   the independent RSS read interval and verify presentation timestamps
   against the pinned film. Keep late callbacks out of comparisons.
   [Mac follow-up](https://github.com/karyalabs/gpui-av/actions/runs/49266838588/job/151574656411)
   recorded a 24.94 s run even with the activity guard. Keep macOS
   timer lateness open.
   [E64](../experiments/e64-headers/) bounds temporary storage for
   local MP4 video metadata by seeking past unused sample tables.
   Bytes read fell from 45,258 to 16,384. A padded probe saved 32 MiB
   peak RSS. Eight paired stock player trials measured 31.79 → 34.24%
   CPU, 166.96 → 167.03 MiB and 15 → 6 drops. The CPU result flipped
   with run order. Count only the probe savings. Keep sustained CPU,
   RSS, sync and frame parity open.
   Profile visible decode, color conversion, copies, GPUI upload and
   composition separately. Compare native YUV, packed uploads and shared
   GPU buffers on the same device. Require frame parity, lower CPU and
   lower RSS across repeated paired runs before changing the default.
   [E9](../experiments/e9-renderer/README.md) covers competing designs.
   [E14](../experiments/e14-planar/) keeps late I420 conversion optional.
   Full-player CPU moved from 37.96% to 36.62% and RSS from 170.27 to
   169.35 MiB. Startup and paused seeks regressed. Test GPU plane import
   and the cost of retaining a decoder surface before expanding coverage.
   [E15](../experiments/e15-decoders/) measured 22.88 MiB lower full-player
   RSS using two different system decoders, with higher CPU. The alternate
   pair led video by 21–46 ms on synchronized flash and tone tests. Run
   the E15 decoded onset check before adopting decoder changes. Preserve
   system decoder choice. Use `GPUI_AV_GSTREAMER_STATS=1` to record the
   negotiated decoder, pixel format and memory features before testing
   GPU import. A memory feature alone cannot establish zero-copy.
   [E16](../experiments/e16-clipping/) unmounts fully clipped pictures
   while preserving the clock and a visible control strip. Clipped CPU
   fell from 17.67% to 5.41% with zero image submissions. Use a separate
   continuously visible run for the 30% milestone. Keep unmounted
   replacements distinct from visible frame loss in comparisons.
   [E17](../experiments/e17-lifetime/) compares automatic atlas cleanup
   and a GPUI consuming image accessor with one spare buffer. Keep the
   shipped path. Reusing 1,326 allocations out of 1,340 did not produce
   a CPU or memory win against it. GStreamer counts samples superseded
   between unmounted callbacks in `Stats::frames_unmounted`. Report
   both kinds of replacement immediately. The median drop count added
   on paused return fell from 254 to zero. Continue to count failed
   copies, late sink frames and boundary replacements as drops.
   [E18](../experiments/e18-composition/) measured the full player
   paused at 0.52% CPU, rising to 30.17% under forced 24 Hz redraws
   of the same picture and 8.70% when redrawing the empty window.
   Explicit mip level zero in the GPUI image shader raised median
   playback CPU from 36.21% to 40.48% and RSS from 170.31 to 171.15
   MiB. Keep stock sampling. [E19](../experiments/e19-opaque/)
   compared a second pipeline for verified opaque images. Median CPU
   fell from 37.05% to 36.18% pooled across eight pairs, but the repeat
   lost on CPU and RSS rose from 170.35 to 171.91 MiB overall. Keep
   stock blending. [E20](../experiments/e20-memory/) adds optional
   `gpui-av-gstreamer/short-queue` for local SD AVC. Backend RSS fell
   from 66.15 to 64.55 MiB. Full stock GPUI RSS fell from 170.69 to
   169.18 MiB over eight pairs. CPU moved from 41.28% to 40.83%,
   with mixed repeats and worse clock offset. Keep normal buffering.
   The same-host reference measured mpv x11 at 21.95% and 79.78 MiB
   vs the default player at 40.58% and 170.80 MiB. File-backed pages
   accounted for about 41 MiB of the 83 MiB proportional gap. Profile
   graphics and plugin initialization and the incremental cost of
   another session separately. [E21](../experiments/e21-residency/)
   measured 79.26 MiB additional proportional memory at window creation,
   4.80 MiB at backend registration and 63.31 MiB at first video playback.
   Explicit close reduced second playback PSS from 177.91 to 168.56 MiB
   while previous handles remained live. [E22](../experiments/e22-close/)
   adds optional Linux `gpui-av-gstreamer/deferred-stop`. After confirmed
   pause, one file pipeline can finish stopping on a GStreamer worker.
   Backend video p95 close fell from 11.49 to 0.75 ms. Full player
   median close fell from 5.41 to 1.45 ms for video and 3.61 to 0.68 ms
   for audio. Video CPU moved from 36.62% to 37.06% and RSS from
   175.74 to 173.22 MiB. Keep synchronous release by default. Check
   the 47.49 ms audio outlier, immediate device reuse, exit and slow
   hardware. Continue measuring presentation.
   [E10](../experiments/e10-texture-reuse/README.md) keeps the experimental
   patch optional. [E24](../experiments/e24-simple/) checks for plain
   image batches before shading. CPU fell in six of eight pairs with
   a median paired reduction of 5.16 points. RSS rose in every pair
   (median +1.07 MiB). Keep the patch experimental. In the repeat,
   llvmpipe workers alone used 23.93% of one core on stock GPUI.
   Whole-process CPU measured 43.76% stock, 36.28% patched and
   18.75% for mpv x11. Use E13's Linux thread probe to separate
   graphics and streaming work. Verify pipeline costs on physical
   GPUs before proposing a minimal upstream GPUI change.
   [E31](../experiments/e31-display/) compares the same sample with
   mpv with and without a window. Full stock CPU was 38.96% vs 21.70%
   and RSS 168.44 vs 79.52 MiB. Both dropped frames. Including Xvfb
   over eight seconds gave 43.25% vs 24.50%. Windowless video used
   3.83% vs 2.90% CPU. File-backed pages differed by 10.03 MiB of
   the 10.22 MiB proportional memory gap. Identify library costs by
   mapping before changing buffers. Keep visible composition and real
   GPU sharing separate from windowless playback. Audio-only CPU was
   0.99% vs 1.05% with no sound card, RSS 52.94 vs 46.05 MiB.
   [E32](../experiments/e32-relr/) tests packing Linux executable
   relocations with LLD and glibc. Stock GPUI full-player RSS fell
   from 170.61 to 169.50 MiB, windowless video from 66.33 to 64.91.
   Full CPU moved from 35.13% to 33.90% with one remaining drop.
   Windowless CPU rose from 4.33% to 4.82%. Keep this an optional
   application build choice given loader requirements, slower first
   picture and higher full-player p95 seek latency.
   [E33](../experiments/e33-interpolation/) tested linear coordinate
   interpolation for 2D images with constant homogeneous w. All four
   RGB fixtures matched. Over eight pairs CPU moved from 33.17% to
   33.08%, RSS from 170.33 to 170.51 MiB and both builds dropped
   five pictures. mpv x11 measured 17.90% and 79.91 MiB. Retain
   stock interpolation. Prioritize avoiding work across the whole
   picture over further coordinate arithmetic changes.
   [E34](../experiments/e34-hidden/) releases a hidden GStreamer
   image once a queued sample can replace it. Clipped RSS fell from
   170.88 to 164.92 MiB with no hidden submissions. CPU rose from
   7.33% to 7.92%. All eight returns showed the requested picture.
   Continuously visible playback still used 39.74% CPU with five
   reported drops. Check rapid remounts and shared GPU atlas behavior.
   [E35](../experiments/e35-accounting/) reproduced a gap between
   submissions and reported losses with a controlled 800 ms stall.
   Across two stalled runs per build, unexplained frames fell from 46
   to zero by including upstream video QoS on single-video streams.
   The new runs still lost 48 pictures. Audit the packet timestamp
   span alongside drops for visible comparisons. Never infer a speedup
   from a run that stalls or fails to deliver the source cadence.
   [E36](../experiments/e36-mappings/) attributes 7.90 MiB of the
   windowless video PSS gap to executable mappings, including the host
   and GPUI. The visible player used 38.41% CPU and 168.96 MiB RSS
   vs mpv x11 at 20.80% and 79.76 MiB. Three of 960 pictures were lost.
   LLVM and lavapipe alone occupied 25.38 MiB PSS. Separate the cost
   of a running GPUI host from the cost of adding playback. Continue
   profiling full-window composition and compare on physical GPUs.
   [E37](../experiments/e37-painter/) draws in scene order without
   GPUI's depth buffer. RSS fell in seven of eight pairs by a median
   3.18 MiB. Pooled CPU moved from 32.60% to 31.16%, but the repeat
   rose from 30.65% to 30.77% with one loss vs zero stock. Pooled
   seek p95 increased from 57.34 to 70.21 ms. Keep painter order
   experimental. Compare overdraw under opaque panels and captions
   before any upstream proposal. All five RGB fixtures matched.
   [E38](../experiments/e38-occlusion/) compared captioned playback
   in three layouts. Painter used less RSS in all 12 pairs but more
   CPU behind an opaque panel in all four pairs. Stock delivered
   960/960 there at 25.83% CPU. Open stock used 29.95% median CPU
   with two losses, so the full-player goal remains open. Keep stock
   depth testing. Verify moving panels and physical GPU overdraw.
   [E39](../experiments/e39-preroll/) skips the copy and wakeup for
   repeated GStreamer samples already accepted by a mounted view.
   Across four full sessions with 80 resumes per build, copies fell
   from 1,820 to 1,660. Active CPU was 30.47% vs 30.44%, RSS 170.09
   vs 170.08 MiB. Mean resume CPU rose from 71.13 to 72.74 ms.
   Keep the performance target open. Check one extra reported loss
   on a resume with four submissions across four packet intervals.
   [E41](../experiments/e41-combined/) exposes both short-queue and
   planar through the optional `gstreamer-low-memory` feature of the
   platform and player crates. Backend CPU moved from 4.07% to 3.56%
   and RSS from 66.23 to 62.15 MiB. One unmounted loss vs zero. With
   visible controls on stock GPUI, CPU moved from 33.80% to 29.59%,
   RSS from 170.04 to 165.82 MiB and submissions from 1,903 to 1,920
   of 1,920. RSS fell in all eight pairs, CPU in four. Three runs
   still exceeded 30%. Median seek p95 rose from 54.58 to 62.71 ms.
   Keep defaults and the sustained CPU target open.
   [E42](../experiments/e42-renderer/) repeated E41 with the combined
   GPUI shader and mask patch. RSS fell from 167.82 to 160.26 MiB.
   CPU moved from 31.48% to 31.13%, with four of eight pairs lower.
   Reported drops rose from 2 to 12 with one unexplained interval.
   Keep stock rendering. The E41 median below 30% did not repeat.
   [E44](../experiments/e44-sound/) aligns visible playback by scene
   with unmuted output verified at the virtual sink. Stock used 31.41%
   CPU and 168.35 MiB RSS vs mpv x11 at 19.30% and 80.71 MiB. Both
   reported two drops. In a separate four-pair trial E41 reduced RSS
   by a paired median of 1.13 MiB. CPU fell in two pairs and losses
   rose from one to four. Keep stock defaults. Measure cold audio
   clock startup separately from first picture and check physical sync.
   [E45](../experiments/e45-sampling/) combines verified opaque
   sampling with compact first mask pages. Across seven matched
   pairs, stock → patch CPU was 33.53% → 30.22% and RSS 168.57 →
   160.77 MiB. Losses were 21 → 10, with 18 stock losses in one
   run. Exclude one additional pair with a late start and three
   unexplained intervals. Eight RGB checks matched. Keep stock GPUI.
   Check the mask savings separately in populated hosts and measure
   opacity scan cost on higher resolutions before proposing upstream.
   [E46](../experiments/e46-buffered/) reuses the local file duration
   for buffered ranges. Per-call time fell from 28.61 to 0.036 µs.
   Stock player CPU moved from 37.63% to 33.19%, RSS from 166.33 to
   166.81 MiB and reported drops from 12 to 3. The isolated saving
   explains only a small part of the CPU difference. Two controlled
   foreground stalls reproduced three unexplained picture intervals
   each. The starting counter already included three replacements
   while the old picture remained on screen. Record both boundary
   clocks and keep stress runs separate. E45's exact cause is unknown.
   Remove the one-element SmallVec clone when constructing images in
   GStreamer, Media Foundation and the lab. A pointer regression check
   failed on d12713d and passes with a moved frame. Avoiding one copy
   of 640×360 BGRA per frame removes 21.09 MiB/s of copied payload at
   24 fps. The original media buffer still needs a copy and GPUI still
   uploads the image. [E47](../experiments/e47-frame-move/) found
   that per-frame copy time fell from 0.63 to 0.23 ms. Across eleven
   matched pairs with sound, stock player CPU moved from 32.81% to
   31.31%, RSS from 166.60 to 165.15 MiB and losses from 75 to 34.
   RSS fell in ten pairs. Large stalls on both builds make the CPU
   and delivery difference uncertain. Paused CPU and seek p95 rose
   slightly. All nine captioned picture checks matched. Keep measuring
   sustained playback. Run E40 on native session and engine changes.
   [Windows](../experiments/e40-native/#native-frame-move-verification)
   delivered 240/240 pictures and 20/20 exact seeks. The macOS video
   timer overran to 21.47 s despite no reported drops. The E40 probe now
   measures background timer completion and foreground resumption
   separately. Reject overruns in either wall or media time. Compare
   with a temporary macOS activity guard in separate ABBA diagnostics
   before attributing the delays to App Nap. In [E40's timing series](../experiments/e40-native/#hosted-timing-results)
   all five Mac samples finished within 163 ms of the target. The
   largest foreground wait was 112 ms. Leave the guard experimental.
   Windows submitted 240/240 pictures, but GStreamer audio fallback
   timed out after 39.91 s. [E51](../experiments/e51-loader/) lets GPUI
   handle commands while GStreamer scans plugins. With a fresh Linux
   registry, median player creation fell from 1,009 ms to 62 µs in four
   audio pairs. Playing improved by 37 ms paired, with one slower start.
   Active RSS rose by 0.16 MiB paired. No sustained CPU claim. Trace the
   remaining 157 ms polling gap and verify Windows audio independently.
   With visible controls and sound, first picture fell from 497 to 389 ms.
   CPU was 40.27% → 37.01%, RSS 166.98 → 166.92 MiB, drops 10 → 7.
   Paused CPU rose in all pairs. Seek p95 rose from 61 to 82 ms.
   [E51 follow-up](../experiments/e51-loader/#hosted-startup-and-timing)
   reached muted Windows fallback playback in 5.55 s. Native audio still
   lacked an endpoint. Three Mac timing runs stalled on foreground
   dispatch for 11–15 s, including both guarded runs. Check visibility.
   Unmuted Linux audio used 1.05% CPU and 51.80 MiB on a virtual sink.
   In [four fresh pairs](../experiments/e47-frame-move/#fresh-external-reference)
   with sound, mpv x11 used 19.10% CPU and 80.82 MiB RSS vs stock
   gpui-av at 30.69% and 165.30 MiB. GPUI submitted 954/958 pictures.
   This meets the interim CPU target for that series. Three of four
   individual runs qualified, each with a drop. In the larger E47
   comparison, five of eleven qualified after the change, three with
   no reported drops. Prioritize memory and reliable delivery over
   shaving the last fraction of a percentage point.
   [E48](../experiments/e48-direct/) bypassed GPUI's pending copy
   for dedicated BGRA images by staging immediately on the queue.
   In eight matched pairs CPU rose from 32.08% to 33.42%, active
   RSS from 165.17 to 165.79 MiB and seek p95 from 60.68 to 76.63 ms.
   Reported drops fell from 17 to 12. Keep deferred uploads. Recheck
   pressure from abandoned uploads before considering GPU trials.
   [E49](../experiments/e49-recycle/) revisited CPU allocation reuse
   after E47, preserving explicit atlas retirement. Across eight pairs
   98.6% of candidate copies reused storage, but CPU moved from 35.94%
   to 36.40%, active RSS from 167.10 to 167.74 MiB and reported drops
   from eight to nine. Keep stock GPUI. Prioritize avoiding copies
   over adding an upstream accessor to recycle their destination.
   [E50](../experiments/e50-planes/) isolates late I420 conversion
   with the ordinary queue. Offer optional `gstreamer-planar` on the
   platform and player crates. In four clean windowless pairs CPU
   fell from 4.57% to 3.45% and RSS from 66.28 to 64.56 MiB without
   drops. Paused CPU rose. With controls and sound, eight pairs gave
   36.95% → 35.52% CPU, 167.38 → 165.46 MiB and 27 → 8 losses.
   CPU rose in three of four repeat pairs. Keep default BGRA while
   testing other formats, startup and performance under load.
   [E52](../experiments/e52-mkv/) tested extending the experimental
   `gstreamer-low-memory` profile to SD AVC Matroska files with a
   bounded track probe and fewer workers. The verified stream copy
   used 6.45% → 5.20% CPU and 73.87 → 65.98 MiB without a view.
   Across seven matched visible pairs RSS fell from 175.68 to
   166.91 MiB. CPU rose from 35.62% to 36.36%, seek p95 from 52 to
   64 ms and drops from 9 to 13. One additional pair failed packet
   accounting. [E53](../experiments/e53-workers/) separated decoder
   and conversion limits. Keep automatic scheduling by default and
   limit only decoding on eligible MKV in the low-memory profile.
   That saved 8.15 MiB paired windowless and 7.99 MiB paired with
   controls. Both visible builds submitted 957/960. Full CPU rose
   from 38.49% to 39.91%, seek p95 from 58 to 73 ms and peak clock
   difference from 30 to 81 ms. Check lower-core devices and sync.
   [E54](../experiments/e54-stock/) checked the original MP4 with
   default settings. Across 20 pairs, CPU was 36.18% → 34.78%
   (+0.39 points paired) and RSS 166.47 → 166.80 MiB. Submissions
   fell from 4773/4800 to 4744/4800. Three runs contributed 40 of
   56 drops. Test controlled load and frame deadlines before claiming
   parity. All 800 seeks were exact. The CPU target remains open.
   [E55](../experiments/e55-drops/) separates reported losses by stage.
   All four losses in 960 fresh intervals on the instrumented build
   were pending replacements. Two foreground stalls produced 17
   replacements. Two process stalls produced 52 upstream and sink
   losses plus ten replacements. E54 has no breakdown. Check sample
   arrival spacing and paint delay before changing scheduling.
   [E56](../experiments/e56-handoff/) timed ten replacements in
   2,880 ordinary traced intervals. Five pictures waited under
   20.83 ms and five at least 40 ms. Three of the latter had no
   foreground mark. All ten came from three of twelve sessions.
   Keep one pending picture. Compare scheduling and render times
   under controlled load before increasing queue depth.
   [E57](../experiments/e57-workers/) compared default Mesa software
   rendering with one LLVMpipe worker per pool. CPU fell in all eight
   pairs (36.47% → 29.06%), RSS moved from 167.07 to 166.84 MiB
   and reported losses fell from 12 to 4. Worker CPU fell by 461 ms
   per eight seconds. Seek p95 rose in six pairs. Keep this setting
   diagnostic only. Preserve host policy and the default CPU target.
   In four more pairs, mpv x11 used 18.85% CPU and 80.92 MiB
   against gpui-av at 29.38% and 166.63 MiB with this setting.
   [E61](../experiments/e61-screen/) caught a black GL window despite
   238 submissions. Verify advancing screen pixels separately. With
   Xvfb shared memory disabled for both, Vulkan vs GL used 37.07% vs
   50.25% CPU, 167.87 vs 164.59 MiB RSS and lost 7 vs 5 of 960 frames.
   Retain stock adapter selection.
   [E58](../experiments/e58-queue/) isolates the short decoded queue
   with sound. Windowless CPU fell from 6.06% to 4.72% and RSS from
   66.18 to 64.53 MiB. Full player RSS fell from 167.04 to 165.61 MiB
   and losses from 15 to 6. CPU rose from 34.34% to 34.83%.
   Offer `Source::prefer_low_memory` per file on Linux with stock GPUI.
   Apply E20 to eligible MP4s and E53 to eligible MKVs. Keep ordinary
   buffering and conversion defaults. Test physical sync under load.
   One default E27 rerun produced 148 audio metadata diagnostics
   during audio-only playback. Keep track switching under test.
4. [ ] Test integrated and discrete GPU decode, mismatched adapters and
   device loss. Log the negotiated format, memory type and fallback reason.
   Verify 1080p60 and 4K using frame counts, A/V drift and peak GPU memory.
   Check PQ/HLG on an HDR screen, SDR tone mapping, UI white and moving
   between displays. Metadata detection alone does not qualify as HDR.
5. [ ] Run audio-only, captions, alternate tracks, seeking, looping,
   authenticated streaming, cancellation, bad input and offline recovery
   through each available backend. Include real audio output, first paint,
   p95 seek-to-picture and sync after seek. Publish failures by platform.
   [E62](../experiments/e62-loading/) adds optional `init_on_demand`.
   With fresh registries and no playback, Linux process CPU time in two
   seconds fell from 48.57 to 2.92 ms and RSS growth from 6.47 to 0.07 MiB.
   First picture rose from 906 to 981 ms and audio Playing from 691 to
   828 ms. Hosted Windows Media Foundation saved 4.34 MiB RSS with
   on-demand loading and no reported drops. CPU rose from 44.80% to
   47.95%. Warm Linux trials with sound lost 8 vs 47 frames across
   eight pairs. Keep preloading for frequent playback. Investigate
   outlier stalls and the macOS foreground delays in the native probe.
   [E60](../experiments/e60-fallback/) separates the requested backend,
   initial child and final child after asynchronous fallback. Record the
   timeout phase before attributing a Windows VP9 failure to a decoder.
   The Linux VP9 diagnostic passed on first open, retry and reopen.
   Windows fallback passed 19/19 tier B clips. VP9 first opens went
   from Media Foundation to GStreamer in about 2.26 s with a cold or
   cached registry. The original timeout remains unexplained.
   [E59](../experiments/e59-playlists/) shares one immutable URL between
   both proxy indexes and requests. With 20,004 synthetic HLS segments,
   median paired RSS fell about 1 MiB for short URLs and 4.66 MiB
   for signed URLs in two series. Short URL CPU results varied.
   Retained entries still grow with unique URLs until proxy shutdown.
   [E23](../experiments/e23-seeking/) batches paused local GStreamer
   seeks until the next foreground turn. Six requests in one update
   cost 55.23 ms of process CPU on average, down from 70.17 ms. P95
   to the target picture fell from 95.15 to 76.93 ms. All 160 measured
   seeks showed the requested timestamp. Track physical output and
   post-resume sync separately. Playback CPU and RSS did not improve.
   [E27](../experiments/e27-tracks/) verified local GStreamer subtitle
   selection before playback and mid-cue, alternate audio indices and
   looping with and without video. Reject missing tracks, refresh buffered
   local subtitles on a language change and keep up to eight timed cues
   so early arrivals do not replace the current line. Flushing audio
   changes triggered GStreamer diagnostics. Keep playbin's audio switch.
   Check audible transitions, concurrent seeks and streaming separately.
   [E29](../experiments/e29-preroll/) adds nonblocking text preroll
   and preserves finite local cues within the existing history on seek.
   The captioned full-player probe went from 72 missed lines to zero in
   80 paused seeks per build. Embedded pixels matched the sidecar at
   both captions and the gap. Keep cold seeks to unseen long captions
   and network seeks open. CPU and seek latency rose in this series.
   Investigate intermittent GStreamer audio metadata errors during
   E27 mixed-rate audio-only track switches and loops. E29 reproduced
   them on both builds despite correct reported track indices.
   [E36](../experiments/e36-mappings/) compares audio-only playback
   with mpv and adds a display-free [listen example](../crates/gpui-av-platform/examples/listen.rs).
   Headless GPUI reduced median audio RSS from 53.54 to 52.15 MiB
   across four pairs. CPU rose from 1.18% to 1.37%. Keep this launch
   mode for standalone processes that never open windows.
6. [ ] [Shared control design](../experiments/e12-transport/README.md)
   has an initial implementation. Keep the picture unobstructed, with
   a thin seek rail, buffered range, clear play target, aligned elapsed
   and remaining time, and secondary actions in overflow at narrow widths.
   Audio gets a single compact transport with no video canvas. Validate
   320/480/800 px, keyboard focus, screen reader labels, contrast, seek
   preview, loading and recovery. Compare idle redraws and full playback
   against the same-size blank panel. [E18](../experiments/e18-composition/)
   measured full vs blank at 38.35 vs 36.18% CPU and 168.40 vs
   158.72 MiB RSS during playback. Both had zero idle root renders.
   [E25](../experiments/e25-atlas/) isolated text and icon residency.
   Compact initial mask pages reduced incremental PSS for both groups
   from 10.72 to 6.11 MiB with text first and 10.97 to 6.23 MiB with
   icons first. A larger text sample saved less than 1 MiB. The full
   player used 163.93 MiB RSS vs 170.56 MiB stock, but CPU rose from
   36.12% to 37.04%. Adding the E24 shader gave 164.12 MiB and 36.33%.
   Keep both changes optional. Check larger font repertoires, high DPI,
   extra draw batches and GPU memory. Avoid per-frame UI animations.
   [E26](../experiments/e26-clock/) scopes the timeline timer to a
   visible transport. Across eight audio pairs, clipping the controls
   eliminated 39–40 redraws per ten seconds while playback continued.
   Median clipped CPU went from 4.06% to 1.41% and from 5.62% to 1.77%
   in two series. Every ten-second visible interval kept 40 updates.
   No reliable visible CPU or memory saving. Keep measuring continuous
   visible video separately.
7. [ ] **Matty last.** Exercise the shipped attachment API in a scrolling
   message list, check cancellation and credential boundaries on redirects,
   and verify resources return to baseline as rows leave the window.

Design credit for prioritizing transport controls by available width goes
to Alexey Novikov and 2dubs LLC's [Plays controls](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/src/block/controls_view.rs#L85-L154)
([MIT](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/LICENSE),
Copyright (c) 2026 2dubs LLC). No code or artwork copied.

## 0. Start here

**Where things stand (2026-11-15).** The proof of concept (section 5.2) is
done: the workspace, the `gpui-av` API crate, the macOS backend
(`gpui-av-avfoundation`), the web backend (`gpui-av-web`) and the lab
(`lab/`) exist (section 4.2), and the tier A corpus plays through one API
on macOS and in Chrome. E1 is answered: AVPlayer drawn with `surface`
plays 1080p60 with no dropped frames at about a fifth of a core. The web
backend (E3) plays the whole tier A corpus in Chrome, with flat memory
over 10 minutes and an overlay that follows resize, scroll and a move
between screens of different pixel ratio; Safari and Firefox are not run
yet. E6 is done (section 5): we write our own backends and borrow ideas
from `gpui-video-player`. E2 is answered (2026-11-13, real GPU numbers 2026-11-14):
the Linux backend (`gpui-av-gstreamer`) plays the tier A corpus and 4K
10-bit clips with NVDEC, but drawing through `RenderImage` costs about as
much CPU per frame as decoding. The fork-based E5 results are historical.
The workspace now uses stock GPUI (section 4.3). When gpui-av works, its player
moves into gpuicn (Karya Labs' GPUI component library) as a component, and
Matty uses it from there. Until then this repo stands alone: no other Karya
Labs repo depends on it, and nothing here needs Matty or gpuicn to build.

The first thing built was the proof of concept in section 5.2: two
platforms (macOS and the web), the real crate, the lab, and numbers.
Since 2026-11-15 the work ships continuously as small pull requests along
the roadmap in section 5.3, rather than pausing between experiments.

**Picking up work in a new thread.** Each experiment in section 5 is sized
for one thread. To start one, give the thread this repo and a prompt like:

> Run experiment E3 from `docs/spec.md` in karyalabs/gpui-av. Read
> `AGENTS.md` and the spec first. Work on a branch named after the
> experiment, put code and the write-up in `experiments/e3-<slug>/`, fold
> the answer into the spec, and open a pull request.

**What a finished experiment looks like.**

- A folder `experiments/<id>-<slug>/` with a README: Question, Setup
  (machine, OS, GPUI version, clip, how to run), Result (the answer, with
  numbers), Next (what changes in the spec). `experiments/e6-existing-crates`
  is the example to copy.
- Its row in the section 5 table marked done, with the date and a link.
- Any decision it settles added to section 7.

**Where each experiment can run.**

| Experiment | Needs |
|---|---|
| E0 | Access to a real Mattermost server with video attachments (hint: the files search API, `POST /api/v4/teams/{team_id}/files/search`, with terms like `ext:mp4`) |
| E1 | A Mac (AVFoundation, Metal) |
| E2 | Linux; a desktop with a GPU gives real numbers, a cloud container only gives CPU numbers. An OVH GPU instance works (`experiments/e2-gstreamer/ovh`) |
| E3, E4 | A browser; Chrome works in a cloud container, Firefox and Safari need a real machine |
| E5 | Linux with a Vulkan GPU (an OVH A10 for NVIDIA); historical patched build |
| E6 | Done |
| E7 | A Mac and Chrome; MKV clips from the corpus |
| E8 | A Mac with an HDR (XDR) display; HDR10 and HLG clips |
| E11 | What does unmounted playback cost? | [Backend and teardown measurements](../experiments/e11-backend/) |
| E12 | How much does the transport cost? | [Live control comparisons](../experiments/e12-transport/) |
| E13 | How does stock playback compare to an external player? | [Linux software results](../experiments/e13-reference/). Native hardware comparisons remain open. |
| E14 | Can we convert only displayed frames? | [Opt-in GStreamer comparison](../experiments/e14-planar/). Keep default BGRA pending stronger evidence. |
| L0 | Any desktop for the app; a Jellyfin server for that source (optional) |

Two traps from E6: test clips come from `scripts/make-clips.sh` (needs
ffmpeg with libx264), and in cloud sessions the sandbox may refuse to build
or run example code from third-party crates, so read their source instead.

**Terms used below.** *Decoder*: turns compressed video (H.264, HEVC, VP9,
AV1) into raw frames. *NV12*: the raw frame layout most decoders produce, a
full-size brightness plane plus a half-size colour plane. *Colour range*:
whether brightness runs 16 to 235 ("limited", almost all video) or 0 to 255
("full"); getting it wrong makes video look washed out or crushed.
*Surface*: GPUI's element that draws a decoder's frame straight from GPU
memory (macOS only today). *RenderImage*: GPUI's ordinary image, which
needs a CPU conversion and upload for every frame. *Zero-copy*: the frame
goes from decoder to screen without the CPU touching its pixels.
*A/V sync*: showing each frame when its timestamp matches the audio clock.

## 1. Why this exists

GPUI has no video player, and every GPUI app that shows media hits the same
wall. gpui-av is meant to be the general-purpose answer: whatever media an
app wants to play, not one app's needs. Matty (a Mattermost client on GPUI)
is the first user, because it needs video attachments, but it does not set
the limits of the crate. The crates that exist today are thin and each is locked to one old GPUI
snapshot (section 3.3).

The goal is a media layer for GPUI that feels like it belongs there: one typed
Rust API, the platform's own decoders underneath, and frames that reach the
GPU with as little copying as each platform allows.

## 2. Goals and non-goals

Goals, in order:

1. Play the media people actually have, on macOS, Linux and the web: common
   containers (MP4, MOV, WebM, MKV) and codecs (H.264, HEVC, VP9, AV1),
   short clips and long films, with play, pause, seek, volume, mute and
   loop, and sound and picture in sync. The first milestone is Matty's
   video attachments.
2. A small public API that does not leak platform types and has no `unsafe`
   in it.
3. Measure everything. Every claim about smoothness, CPU, memory or battery
   comes with a number from `experiments/`.
4. Stay usable across GPUI snapshot bumps (section 6, risk R1).

Windows joined the goals on 2026-11-15 (section 5.3): gpui-av is meant
for all of GPUI's platforms. Non-goals for now: camera, microphone or screen
capture, waveforms, scrubbing previews, a mini player, streaming protocols
(HLS, DASH), DRM, encoding, editing, and bundling any codec.

## 3. Background (verified 2026-11-10/11)

### 3.1 What GPUI gives us

Read from the `gpui-pre` 0.3.12 sources:

- `gpui::surface(CVPixelBuffer)` and `Window::paint_surface` exist on macOS
  and iOS only. Metal draws an NV12 buffer straight from the decoder with no
  copy. Zed uses it for LiveKit screen share.
- The wgpu renderer (Linux, web) skips `PrimitiveBatch::Surfaces` with the
  comment "not implemented". Windows has its own Direct3D 11 renderer whose
  `draw_surfaces` is an empty stub.
- What works everywhere: paint each frame as an `Arc<RenderImage>` and call
  `drop_image` on the previous one. That costs a YUV to BGRA conversion on
  the CPU plus a full texture upload per frame. Zed shows screen share this
  way off macOS.
- `gpui-pre-web` draws into one canvas, preferring WebGPU and falling back to
  WebGL2.

### 3.2 GPU import paths

- wgpu 30 (used by `gpui-pre-wgpu` 0.3.12) has
  `vulkan::Device::texture_from_dmabuf_fd` (gfx-rs/wgpu#9366): a way to show
  VA-API frames on Linux with no copy.
- wgpu's `Device::import_external_texture` for an `HTMLVideoElement` or
  `VideoFrame` (gfx-rs/wgpu#9936) is unreleased as of 2026-11-10, and is
  WebGPU only.
- Renderer changes must reach a published GPUI release before gpui-av
  can depend on them (section 4.3).
- Zed discussions #45866 (YUV surfaces on Linux/Windows) and #64849 (Windows
  external surfaces) have no maintainer reply.

### 3.3 Prior art

| Crate | Approach | Notes |
|---|---|---|
| gpui-video-player 0.1.3 (MIT) | GStreamer on every OS, surface on macOS, RenderImage elsewhere | Pins gpui-pre =0.3.9; Mac users must install GStreamer |
| alhazen-gpui / alhazen-core (Apache-2.0) | Pure-Rust decoders plus VideoToolbox | Targets gpui 0.2; forks pin old gpui-pre |
| ely-media (MIT) | Media components | Pins gpui-pre =0.3.10 |
| gpui_interop 0.2.1 (Apache-2.0) | dma-buf (NV12) on Linux, D3D shared textures on Windows | For the bite-gpui fork only |

Read these before writing the same thing again; contributing upstream to one
of them is a valid outcome of the experiments.

## 4. Architecture

```
            VideoPlayer (GPUI entity: state, events, commands)
                 |                                 |
        Backend (trait, per platform)       Presenter (how frames reach GPUI)
   AVFoundation | GStreamer | Web video     surface | RenderImage | DOM overlay
```

- **Backend.** Opens a source (file path or URL with auth headers), owns
  decode, audio output and the clock, and reports state. Backends are
  pluggable: each platform has a default, and an app can pick another one
  (or bring its own) through the public `Backend` trait, without platform
  types or `unsafe` in that trait. Backends:
  - macOS: `AVPlayer` + `AVPlayerItemVideoOutput`, giving `CVPixelBuffer`s.
  - Linux: GStreamer `playbin` with an `appsink`, loaded at run time so the
    app still builds and starts without GStreamer; without it every source
    fails as `Unsupported` (what to do then, such as opening the system
    player, is the app's choice).
  - Web: an `HTMLVideoElement`. Later, WebCodecs `VideoDecoder` plus a Rust
    MP4 demuxer for frames inside the canvas. Mediabunny (a demuxer and
    WebCodecs wrapper) is a candidate for that later web backend; not
    looked at yet.
- **Presenter.** Picks the cheapest path the platform has: `surface` on
  macOS; `RenderImage` on Linux; a DOM `<video>` placed over the element's
  bounds on the web (first cut; menus cannot draw over it). Zero-copy
  presenters for wgpu are a research track (section 5, E5), not a dependency.
- **Clock.** Audio is the master clock wherever the backend gives us one;
  video frames are shown when their timestamp is due and dropped when late.

### 4.1 API sketch (draft)

```rust
let player = cx.new(|cx| VideoPlayer::new(Source::url(url).header("Authorization", token), cx));
player.update(cx, |p, _| p.play());

// In render:
video(&player).object_fit(ObjectFit::Contain).size_full()

// State and events
enum PlaybackState { Loading, Ready, Playing, Paused, Buffering, Ended, Closed, Failed(Error) }
cx.subscribe(&player, |this, player, event: &PlayerEvent, cx| { /* ... */ });
```

Commands: `play`, `pause`, `close`, `seek(Duration)`, `set_volume(f32)`, `set_muted`,
`set_looping`. Queries: `position`, `duration`, `natural_size`, `state`,
`info`, `buffered`. Events: `StateChanged`,
`InfoChanged`, `Seeked`. Controls live in the separate, optional
`gpui-av-player` crate while the component is tried in GPUI apps ahead
of the planned gpuicn integration. The media crate stays independent
of the controls.

`VideoPlayer::close` releases an active or loading session for every
handle and reports `Closed` once. Stale callbacks cannot restart or
replace a closed session. Preserve the final stats and metadata, release
sidecar captions and let mounted views clear on repaint. A failed player
keeps its error. Use pause for resuming. `AttachmentPlayer` preserves
pause-on-switch by default and offers `release_on_close()` when a host
retains handles across switches.

### 4.2 How the crates fit (as built)

```
crates/gpui-av                the API; depends on the GPUI core crate only
crates/gpui-av-avfoundation   macOS backend (E1), depends on gpui-av
crates/gpui-av-web            web backend (E3), depends on gpui-av
crates/gpui-av-gstreamer      Linux backend (E2), depends on gpui-av
crates/gpui-av-mediafoundation Windows backend (S6), depends on gpui-av
crates/gpui-av-player         optional embeddable controls for an existing player
crates/gpui-av-platform       the platform's backends in one call (S2)
crates/gpui-av-remux          Matroska and WebM to fragmented MP4 (E7), no deps
lab/                          gpui-av-lab (L0), with its test-pattern backend
```

- **Backends depend on the API crate, not the other way round.** `gpui-av`
  knows no backend. An app picks one at startup with
  `gpui_av::set_default_backend`, or per player with
  `VideoPlayer::with_backend`; a player created with no backend set starts
  in `Failed`. `gpui-av-platform` is the facade that picks for the app:
  `gpui_av_platform::init(cx)` sets a `Fallback` over
  `gpui_av_platform::backends()`, which on macOS is AVFoundation then
  GStreamer, on Windows Media Foundation then GStreamer, on Linux and
  other desktops GStreamer, and in a
  browser the `<video>` backend without the service worker (an app that
  needs request headers there sets `WebBackend::with_service_worker`
  itself). Each backend is a cargo feature, on by default. On macOS
  GStreamer is looked for on the loader's path and then in Homebrew's,
  MacPorts' and the official framework's library folders; GStreamer on
  macOS and Windows builds and is checked to compile, but has not been
  played on those systems yet.
- **`Backend` is a factory, `Session` is one piece of media.**
  `Backend::open(source, events, cx)` returns a `Session`, which takes the
  commands (`play`, `pause`, `seek`, `set_volume`, `set_muted`,
  `set_looping`), answers `position`, and reports everything else (media
  info, state changes, finished seeks) through an `EventSink` that works
  from any thread. The backend is the source of truth for
  `PlaybackState`; the player mirrors it.
- **Backends can be chained.** `gpui_av::Fallback` is a backend made of
  other backends, tried in order: one that refuses a source as
  `Unsupported` or `OutputUnavailable` before the media is ready
  passes it to the next, which gets the commands given so far (play or
  pause, seek, volume, mute, looping) again. Any other failure is final,
  since a missing file or a refused token fails on every backend alike,
  and a backend that has the media ready keeps it. Media info is held
  back until then, so a player never shows a size from a backend that
  gave up. When every backend refuses, the error names each one and its
  reason. An unavailable output takes precedence over an unsupported
  format when all attempts refuse. `Session::backend_name` and `Session::presenter` let a session
  say which backend actually plays, and `VideoPlayer::backend_name`
  reports that. This is how an app plays media its platform's own
  decoder will not open (MKV on macOS through GStreamer, for example)
  without code of its own.
- **The presenter is `Session::paint`.** The `video()` element works out
  where the picture goes (object fit, from the reported natural size) and
  hands the session a `Placement` (the picture's bounds and the clip) plus
  GPUI's `Window`. The session presents however its platform does it best:
  `paint_surface` on macOS, `paint_image` for CPU frames, moving a DOM
  `<video>` on the web. That keeps `CVPixelBuffer` and browser types out of
  the trait, and it is why a backend written outside the crate can draw
  frames at all. By default, while the state is `Playing` or `Buffering` the element
  asks for a new window frame after every paint, and the session decides
  which decoded frame is due. A session whose platform shows the frames by
  itself says so (`Session::needs_frames` returns `false`, as the web
  backend's does): the window then draws only when something else
  changes, and an app that shows the position redraws on its own timer.
  A clocked decoder can also return `false` and call `EventSink::frame_ready`
  from its callback. This wakes the mounted video views without sending a
  player state change. GStreamer uses that path for playback and preroll,
  including seeks while paused. It signals only when its single pending
  picture slot goes from empty to full. A late view takes the newest
  picture. On the image path the new tile enters the atlas before the old
  one leaves, so a texture with room for both can stay allocated.
- **A failure at open is an event too.** When a backend refuses a source
  outright (or no backend is set), the player starts in `Failed` and a
  `StateChanged` with that failure follows once the code that created the
  player has had the chance to subscribe, so an app handles one path
  whether a failure is found at once or later.
- **A session knows when its picture shows.** `Session::mount` is called
  when the `video()` element starts showing the picture (it is on screen,
  has an area, and the picture's size is known) and returns a guard that
  the element keeps in GPUI's element state. GPUI drops that state at the
  end of the first frame that does not draw the element, so the guard's
  `Drop` is where a session takes down what it presents outside the
  window's scene: the web backend hides its `<video>` there. A session is
  dropped with its player, which covers the player going away.
  `Placement::clip` is the part of the element the window lets show (a
  scrolling parent may cut it); what a session paints into the window is
  clipped already, and an overlay clips itself to it.
- **Buffered ranges.** `Session::buffered` lists the stretches that can
  play without waiting for data, for a timeline to draw; empty means the
  session cannot tell. A local file is buffered from start to end. macOS
  reads `AVPlayerItem.loadedTimeRanges`, the web the element's
  `buffered`, and GStreamer playbin's buffering query (in time, or in
  percent of the length). The lab shows them in its stats panel.
- **Sidecar subtitles.** `gpui_av::Subtitles::parse` reads a sidecar WebVTT or
  SubRip file (telling them apart by WebVTT's header; notes, styles,
  regions and cue settings are skipped, inline markup is stripped) into
  cues sorted by start, and answers which cues show at a position.
  [E65](../experiments/e65-sidecars/) parses blocks without a line
  table and skips cues older than the longest duration. On 7,200
  nested cues, lookup CPU fell from 3.43 to 0.19 µs and peak probe
  RSS from 2,714 to 2,294 KiB. Captioned full-player CPU measured
  40.44 → 35.77%, RSS 168.89 → 168.52 MiB, drops 25 → 20. Startup
  slowed and the repeat lost more frames. Keep playback targets open.
  `captions(&player).subtitles(&subtitles)` is a plain element that shows the cue
  due at the player's position at the bottom of its parent, styleable
  like a `div`. It needs no backend support and works on every backend
  that draws into the window; it follows the position because the window
  draws every frame while a picture plays. On the web GPUI cannot draw
  over the `<video>` overlay, so there captions need the element's own
  text tracks (not built yet). The lab loads a `.vtt` or `.srt` with the
  same name as a clip file and shows it over the picture.
- **Tracks inside the media.** `MediaInfo::tracks` lists the audio and
  text tracks (kind, index among its kind, language and title as the
  container states them), with `audio_track` and `text_track` saying
  which play. `VideoPlayer::select_audio_track(index)` and
  `select_text_track(Option<index>)` choose (`Session::select_track`; a
  session that cannot switch ignores it), and the next `InfoChanged`
  carries the result. Text inside the media starts off on every backend.
  A chosen text track's cue reaches the app as text
  (`Session::text`, `VideoPlayer::text`), never burned into the picture,
  and `captions(&player)` draws it, so in-media and sidecar subtitles
  look the same and can be styled. GStreamer: playbin's `current-audio`
  and `current-text`, tags from `get-audio-tags`/`get-text-tags`, and
  playbin's `text-sink` set to an appsink read on the 20 ms poll (with
  `GST_PLAY_FLAG_NATIVE_VIDEO` playbin does not overlay text itself).
  macOS (`AVMediaSelectionGroup`), Windows (`IMFMediaEngineEx` stream
  selection) and the web (`audioTracks`, `textTracks`) list no tracks
  yet.
- **Stats.** `Session::stats` reports frames presented and dropped (zero
  for a session that cannot tell); `VideoPlayer::stats` passes them on for
  the lab's stats panel and bench, and keeps the last counts after a
  failure. `Backend::presenter` names how frames reach the screen
  (`surface`, `image`, `overlay`).
- **Embeddable controls (2026-12-13).** [`PlayerView`](../crates/gpui-av-player/)
  takes an existing `Entity<VideoPlayer>`. The host sets the backend,
  source, autoplay policy and sidecar subtitles. The view draws video
  and captions above the transport so controls stay clear of web overlays.
  The timeline previews the requested time and commits one seek on
  release. Native pictures drive updates. Audio-only playback and the
  browser overlay use a 250 ms timer while playing. Shortcuts are local
  to the focused view. Window fullscreen is opt-in. The shared video
  and audio strip now has embedded icons, a central play target, named
  actions and fixed-width elapsed and remaining clocks. Extra tracks
  wrap on small screens. Validate screen reader output and the cost of
  rendering icons on a real GPU before closing the design milestone.
- **The lab (L0, first part).** `lab/` is `gpui-av-lab`: a clip list (files,
  folders and URLs from the command line, plus built-in patterns), a
  backend switcher, the player with transport buttons, and a stats panel.
  The stats sit beside the picture, never over it, because on the web GPUI
  cannot draw on top of the video. Its test-pattern backend
  (`lab/src/test_pattern.rs`) uses only the public API: it draws a
  synthetic picture with `paint_image` against the wall clock, and takes
  sources such as `pattern://1920x1080?fps=60&duration=20`. The only
  platform `cfg` in the lab's view code is the list of backends
  (`lab/src/backends.rs`).
- **The bench (L0, second part).** `corpus/tier-a.json` is the manifest of
  the synthetic tier A corpus that `scripts/make-clips.sh` generates: each
  clip's size as shown, rotation, frame rate, duration, codecs, colour
  range, matrix and transfer function, and whether it must play or fail
  (and with which error kinds). `gpui-av-lab --bench corpus/tier-a.json` plays every clip in the
  lab's own window, muted, and writes JSON per clip and backend: outcome,
  time to first frame, seek time, frames shown and dropped, frame rate,
  drift, CPU, memory, what the backend reported, and how that compares
  with the manifest (match, mismatch, or unknown when the backend cannot
  tell). `--base-url` plays the same corpus over HTTP with `--header`.
  `--soak <seconds>` loops one clip and samples memory and CPU every five
  seconds (criterion 3). The process exits 0 only when everything passed.
- **Frame losses.** GStreamer reports decoder, orientation, conversion,
  sink, copy and replacement counts through `Stats::frame_drops`.
  The sum equals `frames_dropped` in the same snapshot. Offscreen
  replacements remain separate. Other backends return `None`.
- **Drift.** `Stats::max_drift` is the largest gap a session has seen
  between a frame's timestamp and its clock at the moment the frame was
  drawn; `None` when the session does not measure it.
- **macOS (E1).** GPUI's surface takes only full-range NV12 and converts
  with a fixed BT.601 matrix, so the AVFoundation backend asks
  `AVPlayerItemVideoOutput` to convert each frame to exactly that
  (`420f`, BT.601 colour properties). Rotated tracks go through an
  `AVVideoComposition`, since `paint_surface` cannot rotate. A URL with
  request headers loads through the backend's own
  `AVAssetResourceLoaderDelegate` (a made-up scheme, `NSURLSession` range
  requests carrying the headers): headers go to the source's origin only,
  so a redirect to another host gets none, and the headerless URL keeps
  AVPlayer's own loading. HLS with headers fails as `Unsupported` for now
  (section 6, R6). AVFoundation keeps only the low 16 bits of a delegate's
  error code, so the loader's HTTP statuses travel as codes -31000 minus
  the status.
  HDR media comes out of that conversion as a tone-mapped standard range
  picture, which is correct but not HDR: measured 2026-11-13 on a 4K
  59.94 fps 10-bit AV1 HDR10 file (PQ, BT.2020), a frame from this path
  matches Apple's own standard range rendition within 2 of 255 at six
  points, at 59.5 fps with no skipped frames and 7% of a core (without a
  window, so GPUI's drawing is not in that). A browser shows the same
  file in real HDR. GPUI's Metal layer is 8-bit without extended range
  and its surface takes only 8-bit NV12, so real HDR output on macOS
  is blocked on upstream support (E8). Keep the stock SDR path for now.
  The media info reports the transfer function
  (`Sdr`, `Pq`, `Hlg`), read from the track's format description, so an
  app can tell which files are affected.

  The standalone [GPUI Metal renderer](https://github.com/zed-industries/gpui/blob/main/crates/gpui_platform_apple/src/metal_renderer.rs)
  still uses a BGRA8 layer and expects 8-bit full-range bi-planar video.
  Start with a [GPUI discussion](https://github.com/zed-industries/gpui/discussions)
  about accepting 10-bit video with range, matrix, primaries and transfer
  metadata. The renderer needs extended dynamic range output and a way
  to handle changes in display headroom. Verify PQ and HLG against native
  playback on an HDR Mac, including moving the window to an SDR screen,
  before advertising HDR output. Keep renderer changes upstream.
- **Linux (E2).** `gpui-av-gstreamer` loads GLib and GStreamer 1.x with
  `dlopen` when the first source opens (a hand-written table of the few
  functions it calls), so it links nothing at build time; the crate
  builds on every desktop target and is tried on Linux only.
  `GStreamerBackend::is_available` tells an app whether GStreamer is
  there. The session is a `playbin` whose video sink is
  `videoflip video-direction=auto ! videoconvert ! appsink`
  with BGRA caps. The converter uses one thread for known AVC streams
  up to 720 × 576 pixels by area. All others retain automatic threading.
  We disable playbin's unused software color balance stage. Rotation,
  colorimetry correction and conversion to BGRA still run in the sink.
  The appsink's callback copies each frame into a `RenderImage` on
  GStreamer's thread and keeps only the newest; `paint` draws it with
  `paint_image` and frees the previous one. The appsink syncs to the
  pipeline clock (the audio clock), so a frame arrives when it is due;
  frames replaced before a paint, and those the sink drops for being late
  (QoS), count as dropped. State comes from the bus, read every 20 ms on
  the main thread, as macOS polls AVPlayer. Request headers no longer go into `souphttpsrc`'s `extra-headers`:
  libsoup sends those after a redirect to any host, dropping only
  `Authorization`, so a token in `X-Emby-Token` reached another origin
  (seen with GStreamer 1.24, 2026-11-16). A URL with headers now plays
  through `gpui_av_remux::HlsProxy` on `127.0.0.1`, which fetches with
  libsoup 3 itself (the `soup` module), following redirects by hand and
  sending the headers to the source's origin only, as the other backends
  do. The proxy streams media through, ranges included, and rewrites HLS
  playlists. When `souphttpsrc` opens the exact URL generated by our
  loopback server, we set its proxy to `direct://`. Otherwise a fixed
  `http_proxy` can intercept the local request even with `no_proxy` set.
  Upstream requests keep the system proxy policy.
  Dropping the proxy signals shutdown through `Fetch::cancel`. The
  GStreamer fetcher shares a single GIO cancellation token between the
  proxy, HTTP sends (including redirects) and body reads. It stays
  cancelled so a racing new request cannot restart the transfer.
  No request thread join on the UI thread. This does not interrupt
  blocked downstream writes. Other fetchers retain the default no-op.

  Linux regression check on Debian 13 with GLib 2.84.4 and libsoup
  3.6.5, using a loopback server that holds the socket open before
  headers or after a partial body. Both old clients timed out after
  three seconds. With cancellation, time from dropping the proxy to
  client EOF across twenty runs per case had medians of 0.44 ms in
  both cases and maxima of 2.12 ms and 1.33 ms respectively.
  This measures proxy shutdown only. Run
  `cargo test --workspace dropping_proxy_cancels -- --nocapture`
  with libsoup 3 installed. Credit the GNOME GLib and libsoup developers
  for [GCancellable](https://gitlab.gnome.org/GNOME/glib/-/blob/2.84.4/gio/gcancellable.c)
  and [SoupSession](https://gitlab.gnome.org/GNOME/libsoup/-/blob/3.6.5/libsoup/soup-session.c).
  The system libraries are loaded dynamically. Debian copyright notices
  list LGPL-2.1+ for GLib and LGPL-2+ with per-file exceptions for
  libsoup. No upstream source is bundled.
  Only without libsoup 3 do headers still go into
  `extra-headers` from playbin's `source-setup`; a source element without
  that property fails the media as `Unsupported`.
  Errors map from GStreamer's error domains, with the HTTP status read
  from souphttpsrc's debug text. GStreamer's demuxers end a file that is
  cut off without an error (the pipeline only says so when the clock
  reaches the stated length), so a picture that ends more than a second
  before the stated length fails as `Decode`. Colour comes from the
  decoder's caps (`colorimetry`), and is left out when the stream does
  not state it. Formats are whatever plugins the machine has: with the
  usual distribution packages that includes VP9, AV1, MKV and WebM, and
  FFV1 through gst-libav.
- **Windows (S6).** `gpui-av-mediafoundation` plays with Media
  Foundation's media engine (`IMFMediaEngine`, which also sits under the
  browser's `<video>` on Windows) in frame-server mode: the engine
  decodes (in hardware where it can), plays the sound and keeps the
  clock; on each paint `OnVideoStreamTick` says whether a new frame is
  due, and `TransferVideoFrame` copies it into a WIC bitmap in BGRA,
  which becomes a GPUI image (the same image path as Linux before E5).
  Engine events arrive on its own threads and go to the main thread
  through a channel. Errors map from the engine's code and the HRESULT
  behind it (file and HTTP statuses). Sources with request headers fail
  as `Unsupported` for now, so a `Fallback` passes them on; sending them
  needs our own `IMFByteStream`. Not reported yet: dropped frames,
  colour, rotation. Zero-copy (a D3D11 texture shared with GPUI's
  renderer) is the later step, as E5 is for Linux. Its tests run on a
  Windows runner in GitHub Actions when this crate or `gpui-av-remux`
  changes, or by hand (`.github/workflows/windows.yml`), never as part of
  `ci` and never blocking a merge. While the repository was private these
  runs used up the plan's included minutes (2026-11-16); it is public now,
  so hosted runners cost none.
- **The lab on Linux.** The lab opens GPUI windows on X11 and Wayland and
  defaults to the GStreamer backend. In the cloud sandbox it runs under
  Xvfb with Mesa's llvmpipe, which draws about 21 window frames a second:
  enough for correctness, not for frame counts or CPU.
- **The web (E3).** `gpui-av-web` plays a URL with one `HTMLVideoElement`
  per session, appended to the page and kept over the element's bounds
  with `position: fixed`: `paint` turns the `Placement` into a CSS box and
  a `clip-path`, measured against the window's canvas (found through the
  window's raw handle), and touches the style only when it changes. GPUI
  paints only when its own window changes, so the session also re-places
  the element when the page scrolls or resizes around the canvas. The
  element lets pointer events through to GPUI. The browser decodes, keeps
  audio and video in step and presents frames on its own, so
  `Stats::max_drift` is `None` and the frame counts come from
  `getVideoPlaybackQuality()`. Limits: GPUI cannot draw over the picture,
  and the overlay is not part of a canvas put into full screen.
  - *Request headers.* A `<video>` element cannot send them. With
    `WebBackend::with_service_worker(url)`, a source with headers plays
    from a made-up same-origin URL that a service worker
    (`gpui_av_web::SERVICE_WORKER_JS`, served by the app next to its page)
    answers by fetching the real URL with the headers and the element's
    `Range`. The worker keeps headers in memory only and asks the page for
    them again after the browser restarts it. Without the worker
    (`WebBackend::new()`, or a browser that will not run it) such a source
    fails with `Unsupported`; headers are never dropped. The real server
    must allow the page's origin (CORS) when it is another origin. On a
    redirect to another origin the browser drops `Authorization` by
    itself (checked in Chromium 153 with the test server's `/hop/` route:
    the clip plays and the token never reaches the second host); any
    other header crosses only if that origin's CORS preflight allows it.
  - *Errors.* A media element reports a 404, a 401 and an unknown format
    all as "source not supported", so on an error the backend requests
    the first byte of the URL itself and maps the HTTP status:
    `NotFound`, `Unauthorized`, `Network`, and otherwise `Unsupported` or
    `Decode` from the element's own code.
  - *What a browser does not tell.* Colour range and matrix, and the
    rotation tag (the browser applies it; the reported size is the
    rotated one). Whether there is an audio track comes from the track
    list (Safari), Firefox's flag, or Chrome's count of decoded audio
    bytes.
  - *Autoplay.* A browser refuses audible playback that no click or key
    press led to; the session then reports `Paused` and logs why.
  - *Cross-origin isolation.* GPUI's web build needs an isolated page
    (COOP and COEP headers), under which another origin's media must be
    served with CORS or `Cross-Origin-Resource-Policy`; the backend asks
    for CORS when the page is isolated.
- **The lab on the web.** `scripts/web serve [folder]` builds the lab for
  `wasm32-unknown-unknown` (nightly toolchain, as gpuicn and Matty) and
  serves it with `scripts/serve.py`, which also serves a folder of media
  with range requests, and the same media under `/private/` behind a
  bearer token. For redirects it has `/moved/` (to `/private/` on the
  same host), `/hop/` (to `/open/` under the server's other host name)
  and `/open/`, which refuses a request that still carries
  `Authorization`, as a signed storage URL does. The page's query string is the command line
  (`?bench=tier-a.json&base-url=clips/`, `?clip=<url>`, `?muted`); with no
  clip it lists the served folder, so any folder of videos can be played.
  An unattended run leaves its JSON on `window.gpuiAvLab` and offers it as
  a download. The lab's stage has two more arrangements for testing a
  presenter outside the scene: `Scroll` (the picture in a scrolling
  column) and `Hide` (the element gone, the player alive). The lab's
  entry (`lab/src/entry_native.rs`, `entry_web.rs`) and its backend list
  are the only code that differs per platform.
- **Media info** carries duration, natural size (as shown, rotation
  applied), whether there is video, and as optional values the rotation
  tag, whether there is audio, and colour range, matrix and transfer
  function (standard range, PQ or HLG, so an app can label HDR media): a
  backend leaves out what its decoder did not report, and never guesses.
  The transfer function describes the media, not the picture on screen.

### 4.3 Stock GPUI

The workspace uses Rust 1.100.1 and stock GPUI (`gpui-pre` 0.3.16) from crates.io.
The core, platform and renderer packages resolve to the same snapshot.
The wgpu renderer requests wgpu 30 and resolves to 30.0.2. Newer major
versions require a compatible GPUI release. No Git patches are applied.

Every Element now implements IntoElement. The legacy `gpui-0-3-16`
feature is a no-op. Opening a window returns a task. The lab waits for
it before starting unattended playback or measuring frame pacing.

The standard Linux path uploads BGRA images. The macOS path provides
full-range 8-bit NV12 to stock Metal. Historical experiments with fork-only
NV12, dmabuf and extended range rendering do not describe shipped features.
The optional X11 presenter uses standard GPUI and remains off by default.

GStreamer now drives repaints at picture delivery (2026-12-13,
[E2 frame pacing](../experiments/e2-gstreamer/frame-pacing/)).
With a 640×360 Big Buck Bunny excerpt in a GPUI view, median CPU on
software Vulkan fell from 100.9% to 55.1% of one core and the view drew
23.8 times a second instead of 58.6 (four dev runs per revision).
With optimized builds in the same setup, median CPU fell from 89.4%
to 45.2% of one core. The view rendered 23.85 times a second instead
of 60.49, while both builds presented 23.85 pictures a second.
Measuring physical presentation times still needs renderer support.

On Linux, an app with one opaque rectangular picture and no GPUI content
above it can opt into an X11 child window. Use
`video(&player).prefer_native_overlay(true)` or
`PlayerView::new(player, cx).with_native_overlay()`. GStreamer's
`Session::try_paint_overlay` places an input-transparent child during paint.
`Session::present_frame` consumes subsequent frame-ready events on the
UI thread without invalidating the GPUI view. The player controls use
their own 250 ms clock. The child follows the visible rectangle and goes
away on unmount or ordinary paint. Unsupported displays, subtitles set
on the player and active text tracks use normal composition. This stays
opt-in because GPUI menus and effects cannot cover the child.

In [E2's X11 comparison](../experiments/e2-gstreamer/x11-overlay/) the
same excerpt and host geometry on software Vulkan gave 35.7% of a core
for the image build and 11.3% with the child, presenting 23.75 and
24.00 pictures per second respectively. Including Xvfb, median CPU fell
from 37.9% to 14.1%. This run used a fresh baseline at `76a02f4`.
The results cover local X11 without GPU acceleration.

In the same experiment, limiting the control bar's fill to its own
rectangle reduced median process CPU in the standard 800×530 player
from 113.6% to 86.3% of a core. The picture area already has its
own opaque background. This change applies without enabling an overlay.

The [default player benchmark](../experiments/e2-gstreamer/default-player/)
then measured painting only the bars around the picture and limiting
libav H.264 decoding to one thread for known local SD MP4s. In four
pairs on software Vulkan, median process CPU fell from 91.1% to 61.1%
of one core and RSS from 195.5 to 185.8 MiB. Median drops rose from
1 to 3.5 per ten seconds. Larger and unknown sizes keep decoder defaults.

In the [stock GPUI comparison](../experiments/e2-gstreamer/stock-gpui/),
a fresh baseline at `1c0f342` used 54.4% of one core with the full
player. Upgrading GPUI and Rust reduced that to 41.2% with similar RSS
and one additional median drop per ten seconds. In a separate test on
0.3.16, the same player window with a blank panel used 36.0% versus
40.7% with live controls. These Linux results use software Vulkan.

The [conversion experiment](../experiments/e2-gstreamer/stock-conversion/)
compares two stock builds on the same full player. With the unused
balance stage disabled and small AVC conversion on the streaming thread,
median CPU changed from 37.36% to 36.38% and RSS from 188.87 to 189.09
MiB at 23.95 fps and 0.5 drops per ten seconds in both builds. Run
ranges overlap. See the delivery order above for current targets and results.

### Renderer direction under evaluation

[E9](../experiments/e9-renderer/) records the independent Plays,
gpui-media, Alhazen and Jellybeam reviews, authors, license checks,
implementation links and raw measurements. Treat the session boundary
as provisional. Keep playback timing separate from renderer ownership.
Negotiate accepted formats, device, color treatment and scene constraints
before decode and again when the display or device changes.

The next upstream prototype should reuse a window-owned video resource,
then evaluate direct sampling of imported planes. On software Vulkan,
reusing a packed texture cost 3.42 versus 3.76 ms of CPU per frame.
Direct NV12 drawing cost 4.82 versus 8.08 ms through an intermediate.
These exclude decode, BGRA conversion and the window. In the actual
player, deferring the copy until paint raised the median from 37.09%
to 37.85% at unchanged 23.90 fps. Keep the streaming-thread copy as
the control. Preserve ten-bit precision until tone mapping or verified
extended output. Do not use a native sibling view for inline chat video.
Require hardware tests before replacing the production path.

### Optional wgpu experiment

The [E10 patch](../patches/) is a checksum-pinned diff against the
published wgpu renderer. No public player API depends on it. The host
explicitly opts in with Cargo config. A single spare texture, up to
8 MiB per atlas, can follow an active replacement. Keep stock as the
default. Across eight full-player samples per build, CPU went from
42.24% to 40.09%, RSS from 188.35 to 188.87 MiB and submissions from
23.88 to 23.85 fps. The repeat showed more median drops with the patch.
The observed allocation reuse does not establish a general speedup.
Retest on physical hardware and remove the diff if upstream covers it.

### Audio-only playback and attachment lifecycle

For a chat list, store one `gpui_av_player::AttachmentPlayer<Id>` in
the parent. Inactive rows only look up their ID. Opening a file pauses
the previous session first, including when another part of the host
retains a handle. Preserve mute and volume across switches. A retry
creates a fresh view, isolating the new session from late events.
Use `close` when leaving the channel. The [example](../crates/gpui-av-player/examples/attachments.rs)
uses local files and supports compact audio and inline video.

`Source::audio_only()` requests sound without a picture. The same
transport handles playback state, seeking, looping and volume.
`gpui-av-player` exposes `audio_player` without a view, `PlayerView::audio`
with compact controls and `PlayerView::from_source` for attachments.
Each respects the application's backend override and otherwise constructs
a platform backend. Hosts create the active player on demand and release
the last entity when the attachment closes.

GStreamer stops autoplugging before video and image decoders. Media
Foundation uses its audio-only flag, AVFoundation skips its video output
and the web backend uses HTML audio. For a real Linux playback and seek
test, set `GPUI_AV_CLIP` to an absolute audio or movie path and run
`cargo test -p gpui-av-player audio_plays_and_seeks -- --ignored`.
Use `GST_DEBUG=GST_ELEMENT_FACTORY:4` with `--nocapture` to inspect the
decoder list.

## 5. Experiments

Each experiment is a folder under `experiments/` with a README holding the
question, the setup, the result and the numbers. An experiment answers one
question; when it is done, the answer is folded into this spec.

| ID | Question | Done when |
|---|---|---|
| E0 | What do real Mattermost videos look like (containers, codecs, sizes, lengths)? | A table from a sample of real attachments |
| E1 | macOS: does AVPlayer + `surface()` play 1080p60 smoothly inside a GPUI window? | A demo plays with sound; CPU and dropped frames measured. **Done 2026-11-13: yes**, 0 of 3600 frames dropped at ~19% of one core. See `experiments/e1-avfoundation` |
| E2 | Linux: GStreamer + RenderImage at 1080p: what does the per-frame copy cost? | CPU, memory and dropped frames at 720p and 1080p. **Done 2026-11-13 (sandbox, no GPU): tier A passes from files and over HTTP; the copies cost about 1.9 ms of CPU per 720p frame and 5 to 6 ms per 1080p frame, as much as software decoding. On an NVIDIA A10 (2026-11-14): tier A 15/15 and 4K/AV1/VP9 5/5 with NVDEC and in software; no drops up to 1080p60, flat memory over a 10 minute 1080p60 soak (0.4% dropped, 142% CPU); 4K 10-bit drops a third of its frames through the image path.** Wayland and VA-API on Intel/AMD are a listed gap. See `experiments/e2-gstreamer` |
| E3 | Web: a DOM `<video>` overlay that tracks a GPUI element through scroll, resize and close | Works in Chrome, Firefox and Safari. **Done for Chrome 2026-11-13:** tier A passes, memory flat over 10 minutes, overlay follows resize, scroll and a window moved between a 2x and a 1x screen. Safari and Firefox are not run: a listed gap. See `experiments/e3-web-overlay` |
| E4 | Web: WebCodecs frames drawn inside the canvas without an overlay | One clip plays in Chrome; cost measured against E3 |
| E5 | Zero-copy on wgpu | Historical NV12 and dmabuf experiments used a patched GPUI. Revisit when supported upstream. |
| E6 | Can we build on gpui-video-player or alhazen instead of writing backends? | **Done 2026-11-12: no; reuse ideas.** See `experiments/e6-existing-crates` |
| E7 | Containers the platform will not open (MKV on AVFoundation and in browsers): our own Rust demuxer feeding VideoToolbox / WebCodecs (Mediabunny on the web), or an optional GStreamer backend on macOS? | The MKV clips in the corpus play on macOS and in Chrome through the chosen path; cost measured. **Path chosen 2026-11-15: remux to fragmented MP4 in pure Rust (`gpui-av-remux`) and keep the platform player, fed through an HLS playlist on macOS and Media Source Extensions on the web.** In the sandbox every frame comes through, decoded video matches the source frame for frame, A/V sync is kept to the millisecond, and 30 MB remux in 0.08 s. In Chromium through MSE every Matroska and WebM clip it has decoders for plays and seeks; the AVFoundation HLS path and Safari and Firefox wait on the Mac check. See `experiments/e7-mkv-remux` |
| E8 | macOS HDR output | Stock GPUI uses standard range. The extended range experiment required a fork. |
| E9 | Which renderer boundary should replace the current one? | [Software comparisons and HDR probes](../experiments/e9-renderer/) complete. Physical GPU and HDR display tests remain open. |
| E10 | Can stock-compatible texture reuse improve the full player? | [Allocation reuse verified](../experiments/e10-texture-reuse/), performance mixed. Opt-in experiment only. |
| E15 | Can system decoder choice reduce the memory floor? | [Linux decoder comparison](../experiments/e15-decoders/). Keep system defaults. |
| E16 | Can playback avoid fully clipped uploads? | [GPUI clipping and paused return](../experiments/e16-clipping/), verified on Linux software Vulkan. |
| E17 | Can older image storage be reused profitably? | [CPU buffer and frame lifetime comparison](../experiments/e17-lifetime/). Keep explicit retirement and stock GPUI. |
| E18 | What does repainting an unchanged picture cost? | [Composition measurements and shader experiment](../experiments/e18-composition/). |
| E19 | Should verified opaque images skip blending? | [Pixel parity fixture and two paired series](../experiments/e19-opaque/). Keep the optional patch in the lab. |
| E20 | How much resident memory is private or file-backed? | [Linux memory, queue and mpv comparisons](../experiments/e20-memory/). Shorter decoded queue remains optional. |
| E21 | How much does a second player cost in one host? | [Retained video and audio handles](../experiments/e21-residency/). |
| L0 | Build `gpui-av-lab`, the playground and benchmark app (section 5.1) | Interactive mode and `--bench` play the tier A corpus from local and HTTP sources. **Done for tier A 2026-11-13**, natively and in a browser |

Order: E0 and E6 first (cheap, and they can cancel work), then E1 and E3
(the two biggest user groups after the web), then E2, E4 and E5. E7 follows E1
and E4, since it reuses their decode paths. L0 starts
with E1: its first backend is the E1 code, and every later experiment
reports its numbers through `--bench`.

E1, E3 and that first slice of L0 together make the proof of concept
(section 5.2), which came before everything else and is done
(2026-11-13).

Test clips come from `scripts/make-clips.sh` (ffmpeg's `testsrc2` and `sine`
sources) rather than being committed; the repo ignores video files.

### 5.1 The playground: `gpui-av-lab`

One app in this repo (`lab/`) is where gpui-av gets tried and measured.
Because gpui-av is general purpose, the lab tests the whole range of media
people have, not only Matty's. It is still a test bench, not a product: no
home screens, posters, resume or watch history. Features that belong in the
crate (audio track and subtitle selection, when they arrive) do get a plain
picker in the lab so they can be tested.

- **Interactive mode.** A clip list, the player, and a stats overlay:
  backend, presenter, fps, dropped frames, A/V drift, colour range and
  matrix. The backend can be switched at run time, which also exercises the
  pluggable `Backend` trait. When the duration is known the timeline shows
  progress and buffered ranges. A drag previews the time and seeks once on
  release, keeping paused clips paused. With no targets the desktop lab
  looks in `clips/real` first (`scripts/fetch-real-clips.sh --sample` fetches
  a CC BY 3.0 excerpt of Big Buck Bunny by the Blender Foundation). The
  built-in patterns remain available offline with `--backend test-pattern`.
- **`--bench` mode.** Plays a list of clips without a person and writes JSON
  per clip and backend: time to first frame, seek time, CPU, memory, dropped
  frames, A/V drift, and whether the reported metadata matched the
  manifest. Experiment READMEs quote these numbers.
- **Sources** are pluggable too: a local folder; plain HTTP with request
  headers (the Matty case: authenticated file URLs with range requests);
  and a Jellyfin server, which is a first-class source and the main home
  of the large corpus. The lab lists a Jellyfin library with filters by
  container, codec, resolution and HDR, taken from the metadata Jellyfin
  already probed for each file; that metadata also serves as the expected
  values for the bench, so the large corpus needs no hand-written manifest.
  Jellyfin is only used for direct play (`/Videos/{id}/stream?static=true`
  with its token header), and the test user has transcoding and remuxing
  turned off, so a failure shows our decoder coverage instead of being
  hidden by the server. HLS stays a non-goal for now.

**Corpus.** A manifest (in the repo) lists every clip with its expected
container, codec, size, frame rate, colour range, matrix, transfer,
rotation and duration, so the bench checks correctness as well as speed.
No video files are committed: synthetic clips come from
`scripts/make-clips.sh`, and public clips (Blender open films and similar)
are listed by URL and SHA-256 and fetched by a script
(`scripts/fetch-real-clips.sh`). The synthetic clips serve the bench; the
real films, with real picture and sound, serve people judging smoothness,
lip sync and colour by eye and ear (Arya, 2026-11-12), and any folder of
your own videos opens in the lab the same way. Arya hosts the same
files in Jellyfin.

Both tiers are first-class; tier A is listed first only because it is the
first milestone.

- **Tier A, Matty-like (first milestone).** Short MP4 and MOV from
  phones and screen recorders: H.264 and HEVC, portrait and rotation tags,
  variable frame rate, no audio, audio only, moov at the end vs faststart.
  E0 refines this tier from real attachments.
- **Tier B, coverage.** VP9 and AV1 (WebM and MP4), 4K and 60 fps, 10-bit,
  HDR10 and HLG, full range, BT.601/709/2020, odd sizes, non-square pixels,
  fragmented MP4, MKV, several audio tracks and 5.1, long files for seeking,
  truncated and corrupt files. A clip that fails on a backend is a coverage
  gap to close, not out of scope: AVFoundation and browsers do not open MKV,
  which E7 addresses. The bench reports a per-backend coverage table so the
  gaps stay visible.

A full Jellyfin client could be a showcase later, once gpui-av and the
gpuicn controls are stable. It is not the playground.

### 5.2 The proof of concept (POC)

Status: agreed 2026-11-12, done 2026-11-13. The workspace, the API crate,
the macOS backend, the interactive lab with its test-pattern backend, the
bench, and the web backend with the lab's web build are in (section 4.2).
Arya played their own videos in both and accepted it by eye and ear.
Chrome measured 2026-11-12 on the same Mac (Chrome 157, in a throwaway
profile, muted; tables in `experiments/e3-web-overlay`), against the
criteria below:
1. 1080p60 for 60 s: 0 of 3,569 frames dropped by Chrome's own count,
   same origin and through the header service worker. Met.
2. First frame 9 to 27 ms (to the first frame Chrome counts); seeks 14 to
   35 ms. Met.
3. 10 minute loop (on a virtual screen): the page's renderer 242 to
   254 MB, flat after the third minute; GPU process 110 to 112 MB; still
   playing. Met for memory; CPU cannot be read by the page and was not
   noted by hand.
4. Every playable tier A clip plays (H.264, HEVC, MP4, MOV) and matches
   size, duration and tracks; rotation is applied but not reported, and
   colour is unknown, as a browser does not say. Met.
5. Through the service worker every request carried the header and a
   `Range`; without it every clip ends in `Failed(Unauthorized)`. Met.
6. Missing file `NotFound`, truncated `Decode` (after a fix: Chrome ends
   such a file early instead of failing), random bytes and FFV1
   `Unsupported`; no hang. Met.
8. The lab switches between the web and test-pattern backends at run time
   in Chrome (the `<video>` element is removed and restored). Met.
9. The overlay stays aligned through window resizes and a scroll (cut at
   the stage's edges), hides with the element, and lets clicks and the
   wheel through to GPUI. Under an emulated pixel ratio change (headless
   Chrome, 2 to 1 to 1.5 and back) the picture stayed on the stage's
   edges. By hand (Arya, 2026-11-13): the lab's Chrome window dragged
   back and forth between the MacBook's 2x screen and a 1x monitor,
   stopping halfway too, kept the picture in place with no resize. Met.
10. The same lab code runs natively and in the page. Met.
Safari: not run (it could not be opened without disturbing the Mac's
user); Firefox: not installed. The soak and hand checks ran on a virtual
screen (`scripts/virtual-display`); its frame counts are not used, as an
unfocused window's canvas draws at about 26 a second there.

macOS measured 2026-11-12 with the lab's bench (M4 Max, macOS 27.2; tables
in `experiments/e1-avfoundation`), against the criteria below:
1. 1080p60 for 60 s: 0 of about 3,565 frames dropped (file and HTTP); max
   drift 8 to 17 ms against AVPlayer's clock. Met.
2. First frame 30 to 80 ms from a local file, 140 ms for the rotated clip
   (it goes through a video composition) and 190 to 240 ms for the first
   player in a process; seeks 30 to 95 ms, file or local HTTP. Met.
3. 10 minute loop of the 1080p60 clip: resident memory +1.1 MB with no
   trend, CPU 33% of a core (lab window included), 0.82% dropped, all in
   the first and last 5 s. Met; the web half is above.
4. All 11 playable tier A clips match the manifest's size, rotation,
   duration, tracks, colour range and matrix. Met on macOS.
5. Over local HTTP with a bearer token and range requests every clip
   plays and every request carries the header; without it every clip ends
   in `Failed(Unauthorized)`. Met on macOS.
6. Missing file `NotFound`, truncated and random bytes `Decode`, FFV1
   `Unsupported`; no panic, no hang. Met on macOS.
Caveat: runs where macOS throttled a covered lab window drop frames; the
bench records `window_fps` so they can be told apart.

**What it proves.** The architecture in section 4 works end to end on two
platforms that share almost nothing underneath: a real `gpui-av` crate
plays the tier A corpus through one public API, inside `gpui-av-lab`, on
macOS and in a browser, with numbers. In experiment terms the POC is E1,
E3 and the first slice of L0, with the code promoted into the crate instead
of thrown away. The POC is general-purpose in design and narrow in
coverage: nothing in its API may assume Matty, macOS or AVFoundation.

**In scope.**

- **Platforms:** macOS and the web (decided 2026-11-12). Chrome is the
  browser that gates the POC; Safari and Firefox are run and their results
  recorded, and a failure there is a listed gap, not a blocker. Linux is
  the next milestone.
- **Crates:** a Cargo workspace with `gpui-av` (the API: `VideoPlayer`
  entity, `video()` element, `Source`, the public `Backend` trait,
  `PlaybackState`, `PlayerEvent`), the AVFoundation and web backends each
  in their own crate, and `lab/`.
- **Backends and presenters:** on macOS, `AVPlayer` +
  `AVPlayerItemVideoOutput`, drawn with `surface()`. On the web, an
  `HTMLVideoElement` placed as a DOM overlay over the element's bounds.
  The app code that creates the player and the `video()` element is the
  same on both.
- **Pluggability:** a test-pattern backend that lives in the lab, outside
  the crate, and uses only the public `Backend` trait. It
  produces synthetic frames and a clock, and doubles as a test fixture.
- **Sources:** a file path (macOS), and a URL with request headers and
  range requests. A `<video>` element cannot send custom request headers,
  so on the web the POC must settle how a source with headers plays (a
  service worker that adds them is the first candidate) or, failing that,
  refuse such a source with a clear error. It never drops headers
  silently. A Jellyfin direct-play URL with its token header plays through
  that same HTTP source; library browsing, filters and Jellyfin metadata as
  bench expectations follow right after the POC.
- **Commands and queries:** `play`, `pause`, `seek`, `set_volume`,
  `set_muted`, `set_looping`; `position`, `duration`, `natural_size`,
  `state`; `object_fit` on the element.
- **Media:** tier A only. MP4 and MOV with H.264 or HEVC and AAC: landscape
  and portrait, rotation tags, variable frame rate, no audio, audio only,
  moov at the end and faststart. All clips come from
  `scripts/make-clips.sh` and are listed in the manifest.
- **Lab:** the clip list, the player, the stats overlay, the backend
  switcher, and `--bench` writing JSON per clip and backend. The lab also
  builds for the web, where the bench runs in the page and offers the same
  JSON as a download.

**Out of scope.** The Linux backend, WebCodecs frames inside the canvas
(E4), MKV (E7), tier B, zero-copy on wgpu (E5), `buffered`, audio track and subtitle selection, controls UI, the
move into gpuicn, publishing to crates.io, and E0 (the POC uses the
synthetic tier A; E0 refines it later).

**Acceptance criteria.** The POC is done when all of these hold on Arya's
MacBook Pro, natively and in Chrome on the same machine unless a criterion
says otherwise, with the numbers taken from the bench and recorded here.
The thresholds in 1 to 3 are starting guesses; the first measurements may
adjust them, in this file.

1. **Smooth playback.** A 1080p60 H.264 clip plays for 60 seconds with
   under 1% dropped frames and A/V drift within 40 ms. On the web, dropped
   frames come from the browser's own playback-quality counters, and drift
   is the browser's to keep, so only dropped frames are checked there.
2. **Responsiveness.** Time to first frame is under 300 ms from a local
   file on macOS and under 500 ms from the local test server in Chrome; a
   seek settles on the new frame in under 500 ms on both.
3. **Stability.** A 10 minute loop shows no memory growth; CPU and memory
   are recorded on macOS. The page cannot read them on the web, so there
   they are noted by hand from Chrome's task manager.
4. **Correctness.** Every tier A clip plays on both platforms. Reported
   size (as shown, so with the rotation applied) and duration match the
   manifest on both; the rotation tag, colour range and matrix match on
   macOS, and are reported as unknown on the web, where `<video>` does
   not expose them (amended 2026-11-13: the rotation tag joined that
   list; the rotated size still proves the browser applied it).
5. **HTTP.** A source with an auth header and range requests plays from a
   local test server on macOS, and a 401 ends in `Failed`. On the web, the
   same source either plays or is refused with a clear error, as settled
   under Sources above.
6. **Failure.** A missing file, a truncated file and an unsupported codec
   each end in `Failed(Error)` on both platforms: no panic, no hang.
7. **API hygiene.** The `gpui-av` API crate has `#![forbid(unsafe_code)]`
   and no platform types in its public items; `unsafe` and browser types
   live only in backend crates.
8. **Pluggability.** The lab switches between the platform's backend and
   the test-pattern backend at run time, on both platforms.
9. **Overlay.** On the web, the video stays aligned with its GPUI element
   through scroll, window resize and device-pixel-ratio change, and is
   removed when the element or the player goes away. Known limit, recorded
   and accepted for the POC: GPUI content cannot draw over the video.
10. **One app.** The lab's player view is one piece of code with no
    platform `cfg` in it; only backend selection differs per target.
11. **CI.** The workspace builds and its tests pass on macOS and for
    `wasm32-unknown-unknown`, against a pinned gpui-pre snapshot. While
    the crate is early (Arya, 2026-11-13), CI only checks formatting and
    that the workspace compiles on Linux; the macOS tests and the web
    build are run locally before a merge. Heavier CI comes back once
    there is more to protect.

The POC is done (2026-11-13): E1 and E3 are marked done, L0 is marked
done for tier A, and the next milestone is Linux (E2). Gaps carried
forward, none a blocker: Safari and Firefox not run, CPU during the Chrome
soak not noted, and 3 to 4% dropped frames on the variable frame rate
clip in Chrome, not yet explained.

### 5.3 After the POC: the roadmap (from 2026-11-15)

Arya, 2026-11-15: the POC is proven, so gpui-av ships continuously, one
small pull request at a time, merged when CI is green. The aim is unchanged
(section 2): a general-purpose media crate for every GPUI platform that
plays the vast majority of media people have and adds no latency of its
own. The order below puts first what makes the crate usable by anyone, then
what widens the media it plays, then new platforms. Measurement work that
waits on hardware (E5 step 2 needs an Intel or AMD Linux desktop, from
about 2026-11-24) runs beside it and blocks nothing here.

| Step | What ships | Status |
|---|---|---|
| S1 | `Fallback`: backends tried in order, so media one decoder refuses plays through another (section 4.2) | Done 2026-11-15 |
| S2 | A platform default: one crate whose `init(cx)` sets the right `Fallback` for the target (macOS: AVFoundation, then GStreamer where installed; Linux: GStreamer; web: the browser), each backend behind a cargo feature an app can turn off; the lab gains an "auto" entry | Done 2026-11-15; GStreamer not yet played on macOS or Windows |
| S3 | The public API made ready for others: docs on every item with runnable examples, a quick start in the README, `buffered`, and a check that the crates package for crates.io (publishing itself waits for Arya) | `buffered` done 2026-11-15 (macOS part compiled, not yet run on a Mac); `gpui-av` packages and builds alone on stock gpui-pre; a runnable quick start (`gpui-av-platform`'s `play` example, run under Xvfb with GStreamer) and the README's quick start done 2026-11-15; compiled examples on the crate, `VideoPlayer`, `PlayerEvent`, `Source`, `Error`, `video()` and `Subtitles` done 2026-11-15; examples for writing a backend (`Backend`, a whole session in one compiled example), `captions()` and picking tracks by language (`MediaInfo::tracks`) done 2026-11-16. Every crate packages and its package builds (2026-11-16, Linux host): the workspace's path dependencies now carry versions, and `cargo package --workspace --exclude gpui-av-lab` packages all seven and builds each against the others' packages. It needs `publish = false` in the workspace manifest lifted for the run, since cargo builds the packages from a local registry only for crates that may be published; the flag stays until Arya decides to publish |
| S4 | Subtitles: sidecar WebVTT and SRT parsed in the API crate, cues by position, and an element that draws them over the picture on the native backends (on the web the `<video>` element's own text tracks, since GPUI cannot draw over the overlay) || Sidecar WebVTT and SRT with `captions()` done 2026-11-15 for backends that draw into the window (checked with GStreamer under Xvfb); `VideoPlayer::set_subtitles` done 2026-11-16, the one way to show a subtitle file on every backend: `captions()` draws them on the native backends, and the web backend adds them to the `<video>` element as a text track the browser draws (checked in headless Chromium; the lab fetches a `.vtt` or `.srt` beside a URL) |
| S5 | Audio and text tracks inside the media: list them and pick one, on each backend || GStreamer done 2026-11-15 (list, switch, in-media text through `captions`, checked in the lab under Xvfb); macOS written 2026-11-15 (media selection groups for audio and text, text through a legible output into `captions`; compiles, not yet run on a Mac); tier A gains `h264-1280x720-tracks.mp4` (2 audio, 1 text) and the bench checks the counts on backends that list tracks; Windows lists and switches audio tracks through `IMFMediaEngineEx` stream selection (#28) and text tracks through `IMFTimedText` (#36: in-band text on, cues collected from its notifications into `text()`; checked on a Matroska SubRip clip; Windows' MP4 source drops 3GPP `mov_text` streams entirely, so the backend reads an MP4 file's timed text itself with `gpui_av_remux::mp4_text_tracks`, in the background, and lists and shows those tracks when the engine lists none (2026-11-16; files only, not URLs)); web lists the tracks the browser lists (Safari: audio and in-band text; Chrome: audio only behind its `AudioVideoTracks` flag, checked headless; Firefox: none by default), switches audio through `enabled`, and reads the chosen text track's `activeCues` into `text()`, with the track `showing` so the browser draws it (GPUI cannot draw over the video element) |
| S6 | Windows: a Media Foundation backend (`IMFMediaEngine`), drawn as GPUI images first, checked by a Windows run in GitHub Actions started by hand (CI stays one fast job) || Done 2026-11-15 (#24): every engine check passes on `windows-latest`, and the lab's bench gives 13 of 15 in a GPUI window there (after #26). Open: HEVC needs the Store's HEVC extension (absent on the runner), an audio-only file fails with no audio device (the runner has none; should play silently). Request headers done 2026-11-16 (#44): a URL with headers is read through our own byte stream (`IStream` over WinHTTP range requests, handed to the engine with `SetSourceFromByteStream`), the headers sent to the URL's origin only and redirects followed by hand so another origin never gets them; a wrong token fails as `Unauthorized` and a missing file as `NotFound` before the engine sees the stream. It needs a server that takes range requests, as the other backends do. HLS with headers (a URL ending in `.m3u8`) plays through the same loopback proxy as on macOS (`gpui_av_remux::HlsProxy`), fetching with WinHTTP under the same origin rule (#48). On `windows-latest` an MPEG-TS stream with a token plays and seeks, through a redirect to another origin too (which never gets the token), and a wrong token fails as `Unauthorized`; fragmented MP4 HLS, including the remuxer's, plays with and without headers. Media Foundation asks for playlists in byte ranges, so the proxy always fetches a playlist whole, rewrites it and answers 200. It also picks the segment format from the server's `Content-Type`: a `.ts` segment served as `video/mp4` stalls in buffering. A truncated MP4 left the engine's clock running past the stated length with no error; it now fails as `Decode` once the drawn picture has stopped for 4 s (or ten frame intervals, for slow video) while the clock runs, or, with no window, once the clock passes the length (#26) |
| S7 | Wider media: E7 (MKV and WebM on macOS and the web), tier B in the corpus and the bench's coverage table per backend | Tier B and the coverage table done 2026-11-15 (#29): 19 clips from `scripts/make-tier-b.sh` (`corpus/tier-b.json`). GStreamer 1.24 with plugins good, bad and libav plays 18 of 19 under Xvfb; the gap was full-range H.264, which it decoded and converted as limited range, washed out. The cause is the MP4 demuxer: it drops the full-range flag of the track's `colr` box, and its caps win over the H.264 parser's, which has it right (the same stream without the MP4 plays right). The backend now reads the `colr` box of an MP4 file itself (`gpui_av_remux::mp4_video_colour`) and, when it states full range, sets that colorimetry on the frames before they are converted (`capssetter`), and reports it: 19 of 19, and the converted picture matches ffmpeg's to 0.2 levels where it was 4.8 off (2026-11-16; files only, not URLs). GStreamer without a decoder for the picture or sound now fails as `Unsupported` instead of playing the rest silently. E7's remuxer done 2026-11-15 (`gpui-av-remux`, #30); the AVFoundation backend plays `.mkv` and `.webm` files, and URLs named so (Jellyfin direct play), through it from a local HLS server (written, checked over HTTP with GStreamer and ffmpeg, waiting on the Mac check); the web backend feeds them through Media Source Extensions when the `<video>` element refuses them (headless Chromium: the same 15 of 19 tier B clips pass as natively, seeks included; Safari and Firefox with the Mac check). VP9 on macOS stays a gap (Apple's HLS does not take it). The first Mac run, 2026-11-16, opened all five Matroska and WebM clips through the remuxer with the right size, length and sound, but the clock stayed at zero: the session turned off AVFoundation's wait for data for the HLS stream too, so `play()` before the first segment stalled for good. The remuxer's HLS now keeps the wait (#43; to be confirmed on the Mac, where the HTTP test plays tier B with `GPUI_AV_MANIFEST=tier-b.json` and checks that every seek moves on). Windows, 2026-11-16 (#40, `windows-latest` runner, Windows Server 2025 without Store codec extensions): tier B 9 of 19 on Media Foundation. H.264 in every container including Matroska, 4K60, anamorphic, full range, BT.601, 5.1 AAC, the 10 minute clip and the corrupt one play. Every VP9, AV1 and HEVC clip fails cleanly as `Unsupported` (no decoder without the VP9, AV1 and HEVC extensions), audio-only files fail for want of an audio device on the runner, and the fragmented MP4 reports a different length. Tier A there is 12 of 16: HEVC, audio-only, the MP4's subtitle track (see S5) and a false stall on the 1080p60 clip in the runner's software rendering. With GStreamer 1.26 installed (the official installer through Chocolatey) the platform's fallback, Media Foundation then GStreamer, plays 17 of 19 tier B clips there: every VP9, AV1 and HEVC clip (10-bit, HDR10 and HLG included) and audio-only Opus. The two left are the fragmented MP4's length and a time-out on the first clip while GStreamer builds its plugin registry on first use. The fragmented MP4's length (an empty `moov`, so the engine reports none) is now added up from its fragments by `gpui_av_remux::fragmented_mp4_length` for files (#45). Media Foundation alone then plays 10 of 19 (`windows-latest`, 2026-11-16). Getting there needed `Fallback` to treat buffering before ready as loading (Media Foundation reports it before it finds it has no decoder), and the GStreamer backend to find the installer's folder, which is not on `PATH`, for itself and for its plugins |

## 6. Risks

- **R1. GPUI churn.** gpui-pre ships a new snapshot about weekly, and the
  existing video crates broke on exactly this. Keep the surface we touch
  small, and run a canary against new snapshots.
- **R2. Renderer ownership.** Renderer support for HDR and GPU surfaces
  varies across platforms. Track upstream releases and verify public APIs
  on stock builds before adopting them.
- **R3. Small audience.** About 100 to 150 crates depend on GPUI. The aim is
  to serve all of them, not only Matty, so the API and backends are judged
  against general use; Matty is the first proof, not the bar.
- **R4. Codecs and law.** Use only the decoders the OS or browser already
  has; never bundle GStreamer plugins or ffmpeg. Not legal advice.
- **R5. Scope.** One maintainer plus Claude. Keep to the non-goals.
- **R6. Request headers on macOS.** Resolved 2026-11-13. The backend used
  `AVURLAssetHTTPHeaderFieldsKey`, exported but in no public header (App
  Store review has rejected it), with which AVFoundation sent the headers
  on to the target of a cross-host redirect. Sources with headers now load
  through our own `AVAssetResourceLoaderDelegate`; headers go only to the
  source's origin. Cost, tier A over local HTTP: median time to `Playing`
  66 ms against 45 ms with the old option, seeks unchanged (median 82 ms
  against 81). The Matroska and WebM URL path (#33) fetched its ranges through the shared `NSURLSession`, which drops `Authorization` on a redirect but keeps every other header, so a token in a header such as `X-Emby-Token` reached another origin; it now has a session whose delegate applies the same rule as the loader (#46). HLS with headers, 2026-11-16 (#47): a URL ending in `.m3u8` with headers plays through `gpui_av_remux::HlsProxy`, a loopback proxy that fetches every playlist, key and segment with the headers (on the source's origin only, through the same session and redirect rule) and rewrites each URI in a playlist to one of its own; nothing is cached, so live playlists stay live. A playlist at a URL not named `.m3u8` still fails as `Unsupported` from the loader.

## 7. Decisions

- 2026-12-14. Use stock GPUI across the workspace and examples. This
  supersedes the November decisions to maintain fork-only paths for E5
  and E8. Their measurements remain historical records.


- 2026-11-15 (E7): Matroska and WebM on AVFoundation and in browsers are
  remuxed to fragmented MP4 by our own pure-Rust crate and played by the
  platform's player (HLS from a localhost server on macOS, MSE on the web),
  rather than demuxed into VideoToolbox or WebCodecs: the platform players
  already own the clock, sync and seeking, and remuxing decodes nothing.
- 2026-11-15: after the POC, gpui-av ships continuously along section 5.3
  (Arya: "we've basically proven the POC works, so we can keep
  shipping"), and Windows is a goal, not a non-goal. Media a platform's
  own decoder refuses falls through to the next backend an app lists
  (`Fallback`), on `Unsupported` only.

- 2026-11-14 (E2, E5): on Linux, gpui-av draws NV12 through our GPUI
  (`karya-gpui`, karyalabs/zed#7) and keeps `RenderImage` as the fallback
  on stock gpui-pre. Measured on an OVH NVIDIA A10: NV12 halves to
  quarters the CPU, removes the 4K 10-bit drops with NVDEC, and needs no
  GPU-specific code. Next is dmabuf import (E5 step 2). Every window that
  shows video sets `inactive_frame_interval: None`: GPUI's default 30 fps
  cap for inactive windows, not the GPU or llvmpipe, was what held earlier
  Linux runs to 21 to 30 fps.

- 2026-11-13 (E2): the Linux backend is GStreamer `playbin` drawn as
  `RenderImage`s, with GStreamer loaded at run time. It plays tier A, but
  its three copies per frame (convert to BGRA, copy into the image, GPUI's
  upload) cost as much CPU as decoding, so zero-copy on wgpu (E5, section
  4.3 patch 4) is the next step for Linux. The tier A manifest gains
  `may_play_on`: a clip that must fail elsewhere may play on the listed
  backends (FFV1 on GStreamer with gst-libav).
- 2026-11-13: the proof of concept (section 5.2) is done. Arya accepted
  playback by eye and ear with their own videos and checked the web
  overlay across two screens by hand. Next: Linux (E2).
- 2026-11-13: Karya Labs keeps its own GPUI (section 4.3): a fork of Zed
  shipped under the gpui-pre crate names and versions, additive patches
  only, opted into with `[patch.crates-io]`, each patch also proposed to
  Zed. gpui-av keeps working on stock gpui-pre. Chosen over patching only
  the Metal renderer (too small: Linux and web need core changes) and over
  a renamed fork (it would split apps off from gpui-kit, gpuicn and Matty).
  Reason (Arya): gpui-av should add no latency and work for nearly anyone,
  and GPUI must not become the bottleneck on any platform.
- 2026-11-13 (E8): real HDR output on macOS comes through our GPUI's
  extended range patches (section 4.3), not through a native-layer
  presenter in the backend. Until then HDR media shows as a correct
  standard range picture.
- 2026-11-13 (R6): on macOS a source with request headers loads through
  our own `AVAssetResourceLoaderDelegate`; headers go to the source's
  origin only. `AVURLAssetHTTPHeaderFieldsKey` is gone.
- 2026-11-13 (E1): the macOS backend is AVPlayer + AVPlayerItemVideoOutput
  drawn with `paint_surface`, converting frames to full-range NV12 with the
  BT.601 matrix that GPUI's shader assumes; `MediaInfo.color` still reports
  the file's own range and matrix. Letting GPUI's surface take limited-range
  and BT.709 frames is an upstream candidate that would remove the
  conversion.
- 2026-11-13 (E1): `Session` gains `stats()` (frames presented and dropped).

- 2026-11-12: gpui-av is a general-purpose media crate for GPUI. Matty is
  its first user, not its scope; coverage gaps such as MKV on macOS and the
  web count as real gaps (E7).
- 2026-11-12: the playground is `gpui-av-lab` (section 5.1), an interactive
  and `--bench` app with pluggable sources, Jellyfin among them in direct
  play only, as a first-class source for the large corpus. Not a full
  Jellyfin client (home screens, posters, resume): that is a second product
  for one maintainer, and the lab gets the same coverage without it.
- 2026-11-12: backends are pluggable and selectable by the app, with a
  default per platform.

- 2026-11-12: the proof of concept (section 5.2) covers macOS and the web
  (Arya). Two platforms with nothing in common underneath are the real
  test of one API; Linux follows. Pluggable backends are proved by a
  test-pattern backend that lives in the lab and uses only the public
  trait. Jellyfin in the POC is direct play by URL; the library browser
  comes right after.
- 2026-11-12: named `gpui-av` (repo `karyalabs/gpui-av`).
- 2026-11-12 (E6): write our own backends; borrow from `gpui-video-player`
  (MIT) where useful. The backend API takes request headers from day one
  (Mattermost file URLs need auth), and colour range and matrix come from the
  decoder, never guessed.
- 2026-11-10: native decoders, not ffmpeg (size, licensing, patents, own A/V
  sync). ffmpeg.wasm also rejected for the web (software decode, about
  25 to 30 MB, slow past 720p, needs cross-origin isolation for threads).
- 2026-11-10: a Fable 5.2 review passed the idea at about 75% confidence, on
  condition of the slim scope above.

## 8. Reading

1. Leandro Moreira, *Digital video introduction*:
   github.com/leandromoreira/digital_video_introduction
2. Sid Bala, *H.264 is Magic*: sidbala.com/h-264-is-magic
3. Leandro Moreira, *Learn FFmpeg libav the hard way*:
   github.com/leandromoreira/ffmpeg-libav-tutorial
4. Dranger, *An ffmpeg and SDL tutorial* (A/V sync): dranger.com/ffmpeg
5. MDN: *Web video codec guide* and the WebCodecs API; Chrome's *Video
   processing with WebCodecs*
6. GStreamer basic tutorials; Apple's `AVPlayerItemVideoOutput` docs
7. Demuxed conference talks
