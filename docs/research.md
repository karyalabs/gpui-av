# Research archive through E66

Paused. See the [0.1.0 checklist](spec.md) for active work.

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
Design credit for prioritizing transport controls by available width goes
to Alexey Novikov and 2dubs LLC's [Plays controls](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/src/block/controls_view.rs#L85-L154)
([MIT](https://github.com/velocityzen/Plays/blob/0a72bc7ea5dd6682c520c80a6910985dabf51173/LICENSE),
Copyright (c) 2026 2dubs LLC). No code or artwork copied.
