//! Measure an embedded video without the lab's ticker and stats panel.
//! Run with a local film at least 15 seconds long, for example:
//! cargo run --release -p gpui-av-lab --example pacing -- "clips/real/Big Buck Bunny.mp4"

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowOptions, div, px, rgb, size,
};
use gpui_av::{PlaybackState, PlayerEvent, Source, VideoPlayer, video};
use serde_json::json;

#[path = "support/captions.rs"]
mod captions;
#[path = "support/loading.rs"]
mod loading;
#[path = "support/memory.rs"]
mod memory;
#[path = "../src/metrics.rs"]
mod metrics;

// E38 keeps the entire 800×530 player laid out, including its controls.
// Only the host knows which content is hidden behind its opaque panel.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Open,
    Covered,
    Clipped,
}

impl Panel {
    fn wrap(self, controls: Entity<gpui_av_player::PlayerView>) -> gpui::AnyElement {
        let player = div().absolute().w(px(800.)).h(px(530.)).child(controls);
        let content = match self {
            Self::Open | Self::Covered => player,
            Self::Clipped => div()
                .absolute()
                .top(px(225.))
                .bottom_0()
                .w_full()
                .overflow_hidden()
                .child(player.top(px(-225.))),
        };
        div()
            .relative()
            .size_full()
            .child(content)
            .children((self != Self::Open).then(|| {
                div()
                    .absolute()
                    .top_0()
                    .w_full()
                    .h(px(225.))
                    .bg(rgb(0x25425e))
            }))
            .into_any_element()
    }
}

struct Embedded {
    panel: Option<Panel>,
    player: Entity<VideoPlayer>,
    renders: u64,
    overlay: bool,
    blank_bar: bool,
    empty: bool,
    controls: Option<Entity<gpui_av_player::PlayerView>>,
}

impl Render for Embedded {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        if self.empty {
            return div().size_full().into_any_element();
        }
        if let Some(controls) = &self.controls {
            if let Some(panel) = self.panel {
                return panel.wrap(controls.clone());
            }
            return controls.clone().into_any_element();
        }
        if self.blank_bar {
            // Match PlayerView at the default font size. Keep the picture
            // and panel fill identical when measuring the control widgets.
            return div()
                .size_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div().flex_1().min_h_0().child(
                        video(&self.player)
                            .letterbox_color(rgb(0x090b0e))
                            .size_full(),
                    ),
                )
                .child(div().flex_none().h(px(77.)).bg(rgb(0x131417)))
                .into_any_element();
        }
        video(&self.player)
            .prefer_native_overlay(self.overlay)
            .size_full()
            .into_any_element()
    }
}

// A dedicated X server keeps display work visible in the CPU comparison.
// The driver supplies its process ID and Linux clock tick frequency.
fn server_cpu() -> Option<f64> {
    let pid = std::env::var("GPUI_AV_XSERVER_PID")
        .ok()?
        .parse::<u32>()
        .ok()?;
    let hz = std::env::var("GPUI_AV_CLK_TCK").ok()?.parse::<u64>().ok()?;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Fields 14 and 15 follow the parenthesized command in field 2.
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let user = fields.next()?.parse::<u64>().ok()?;
    let system = fields.next()?.parse::<u64>().ok()?;
    Some((user + system) as f64 / hz as f64)
}

fn main() {
    let path = std::env::args_os().nth(1).expect("pass the path to a film");
    gpui_platform::application().run(move |cx: &mut App| {
        loading::init(cx);
        let mode = std::env::args_os()
            .nth(2)
            .and_then(|s| s.into_string().ok());
        let panel_name = (mode.as_deref() == Some("--occlusion")).then(|| {
            std::env::args()
                .nth(3)
                .expect("pass open, covered or clipped")
        });
        let panel = panel_name.as_deref().map(|name| match name {
            "open" => Panel::Open,
            "covered" => Panel::Covered,
            "clipped" => Panel::Clipped,
            _ => panic!("unknown panel"),
        });
        let panel_pixels =
            panel.is_some() && std::env::args().nth(4).as_deref() == Some("--pixels");
        let resume = mode.as_deref() == Some("--resume");
        let bursts = mode.as_deref() == Some("--seek-bursts");
        let captions = mode.as_deref() == Some("--captions");
        // E29 pixel check only. Pair paused embedded captions with
        // the equivalent sidecar and an empty track on the same picture.
        let reference = captions
            .then(|| std::env::args_os().nth(3))
            .flatten()
            .map(|path| {
                gpui_av::Subtitles::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
            });
        // E40 reads these rows even if the process fails during a later phase.
        let probe = mode.as_deref() == Some("--probe-lifecycle");
        let timing = mode.as_deref() == Some("--probe-timing");
        let guard = timing && std::env::args_os().nth(3).as_deref() == Some(std::ffi::OsStr::new("--guard"));
        let with_sound = mode.as_deref() == Some("--lifecycle-with-sound");
        let boundary_stall = mode.as_deref() == Some("--boundary-stall");
        let lifecycle = with_sound
            || boundary_stall
            || probe
            || timing
            || resume
            || panel.is_some()
            || captions
            || bursts
            || mode.as_deref() == Some("--lifecycle");
        let profile = matches!(mode.as_deref(), Some("--profile" | "--profile-blank"));
        let controls = mode.as_deref() == Some("--profile")
            || lifecycle
            || mode.as_deref() == Some("--controls");
        let blank_bar = matches!(mode.as_deref(), Some("--blank-bar" | "--profile-blank"));
        let overlay = mode.as_deref() == Some("--overlay");
        let size = if controls || blank_bar {
            size(px(800.), px(530.))
        } else {
            size(px(640.), px(360.))
        };
        let bounds = Bounds::centered(None, size, cx);
        let started = Instant::now();
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                inactive_frame_interval: None,
                ..WindowOptions::default()
            },
            move |_, cx| {
                let player = cx.new(|cx| VideoPlayer::new(Source::file(path), cx));
                player.update(cx, |player, cx| {
                    player.set_muted(!with_sound, cx);
                    if captions {
                        player.select_text_track(Some(0));
                    }
                    if panel.is_some() {
                        let track = gpui_av::Subtitles::parse(
                            "WEBVTT\n\n00:00:00.000 --> 00:00:30.000\nBig Buck Bunny\n",
                        )
                        .unwrap();
                        player.set_subtitles(Some(track), cx);
                    }
                    player.play();
                });
                let controls = controls.then(|| {
                    cx.new(|cx| {
                        gpui_av_player::PlayerView::new(player.clone(), cx).with_window_fullscreen()
                    })
                });
                cx.new(|cx| {
                    cx.observe(&player, |_, _, cx| cx.notify()).detach();
                    Embedded {
                        panel,
                        player,
                        controls,
                        renders: 0,
                        overlay,
                        blank_bar,
                        empty: false,
                    }
                })
            },
        );
        cx.spawn(async move |cx| {
            let window = window.await.expect("open benchmark window");
            let view = cx
                .update(|cx| window.entity(cx))
                .expect("get benchmark view");
            let snapshot = |view: &Embedded, cx: &App| {
                let player = view.player.read(cx);
                assert_eq!(player.state(), &PlaybackState::Playing);
                (
                    view.renders,
                    player.stats(),
                    player.position(),
                    player.backend_name(),
                )
            };
            // Exclude device startup, preroll and the first uploads.
            let first_picture_ms = if lifecycle {
                let warmup = Instant::now();
                while view.read_with(cx, |v, cx| v.player.read(cx).stats().frames_presented == 0) {
                    assert!(
                        warmup.elapsed() < Duration::from_secs(10),
                        "no first picture"
                    );
                    cx.background_executor()
                        .timer(Duration::from_millis(5))
                        .await;
                }
                let first = started.elapsed().as_secs_f64() * 1000.;
                if with_sound || boundary_stall {
                    // The first picture can precede the audio device clock by seconds.
                    while view.read_with(cx, snapshot).1.last_frame_pts < Some(Duration::from_secs(3)) {
                        assert!(warmup.elapsed() < Duration::from_secs(15), "video clock stalled");
                        cx.background_executor().timer(Duration::from_millis(5)).await;
                    }
                } else {
                    cx.background_executor().timer(Duration::from_secs(3)).await;
                }
                Some(first)
            } else {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                None
            };
            if panel_pixels {
                let player = view.read_with(cx, |v, _| v.player.clone());
                let target = Duration::from_secs(4);
                player.update(cx, |p, _| {
                    p.pause();
                    p.seek(target);
                });
                for _ in 0..500 {
                    if player.read_with(cx, |p, _| {
                        p.state() == &PlaybackState::Paused
                            && p.stats().last_frame_pts == Some(target)
                    }) {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(10))
                        .await;
                }
                for stage in ["caption", "plain"] {
                    if stage == "plain" {
                        player.update(cx, |p, cx| p.set_subtitles(None, cx));
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(300))
                        .await;
                    player.read_with(cx, |p, _| {
                        assert_eq!(p.state(), &PlaybackState::Paused);
                        assert_eq!(p.stats().last_frame_pts, Some(target));
                    });
                    println!("{stage}");
                    cx.background_executor()
                        .timer(Duration::from_millis(900))
                        .await;
                }
                cx.update(|cx| cx.quit());
                return;
            }
            // E46 diagnostic only. Keep streaming while the foreground
            // cannot paint, immediately before the starting snapshot.
            let boundary = boundary_stall.then(|| {
                let (_, stats, clock, _) = view.read_with(cx, snapshot);
                std::thread::sleep(Duration::from_millis(180));
                (stats, clock)
            });
            // E40 only. Scope the activity to this diagnostic sample.
            let activity = guard.then(|| cx.background_executor().prevent_app_nap("Measure video playback timing"));
            let read_start = Instant::now();
            let (renders, start, position, backend) = view.read_with(cx, snapshot);
            let start_read = read_start.elapsed();
            assert!(start.frames_presented > 0, "no picture after warmup");
            if captions {
                view.read_with(cx, |v, cx| captions::check(v.player.read(cx), "Orchard"));
            }
            let server_start = server_cpu();
            let cpu = metrics::cpu_time().expect("process CPU time");
            let wall = Instant::now();
            let timer = cx.background_executor().timer(Duration::from_secs(10));
            // E55 blocks only foreground dispatch. Decoder and audio run
            // normally, unlike suspending the entire process.
            let stall = with_sound && std::env::var_os("GPUI_AV_STALL_FOREGROUND").is_some();
            if stall {
                cx.background_executor().timer(Duration::from_secs(4)).await;
                std::thread::sleep(Duration::from_millis(250));
            }
            let observed = if probe || timing {
                let executor = cx.background_executor().clone();
                Some(cx.background_executor().spawn(async move {
                    timer.await;
                    // Sample process counters before foreground dispatch. Keep
                    // the final interval and all playback counters separate.
                    let wake = wall.elapsed();
                    let used = metrics::cpu_time().and_then(|now| now.checked_sub(cpu));
                    // Reading Linux smaps can take a full frame. Dispatch
                    // independently, then join after the foreground snapshot.
                    let rss = executor.spawn(async move {
                        let begin = wall.elapsed();
                        let bytes = metrics::resident_memory();
                        (begin, bytes, wall.elapsed())
                    });
                    (wake, used, rss, wall.elapsed())
                }).await)
            } else {
                timer.await;
                None
            };
            let interval = wall.elapsed();
            let cpu = metrics::cpu_time().unwrap() - cpu;
            let elapsed = interval.as_secs_f64();
            let server_percent = server_cpu()
                .zip(server_start)
                .map(|(end, start)| (end - start) * 100. / elapsed);
            let read_end = Instant::now();
            let (end_renders, end, end_position, _) = view.read_with(cx, snapshot);
            let end_read = read_end.elapsed();
            drop(activity);
            let shown = end.frames_presented - start.frames_presented;
            assert!(shown > 0 && end_position > position, "playback stalled");
            let mut row = json!({
                "backend": backend,
                "blank_bar": blank_bar,
                "server_percent":server_percent,
                "presenter": view.read_with(cx, |view, cx| view.player.read(cx).presenter()),
                "seconds": elapsed,
                "media_seconds": (end_position - position).as_secs_f64(),
                "cpu_percent": cpu.as_secs_f64() * 100. / elapsed,
                "rss_mib": metrics::resident_memory().map(|bytes| bytes as f64 / 1048576.),
                "renders": (!controls).then_some(end_renders - renders),
                "presented": shown,
                "start_clock_ns": position.as_nanos(),
                "end_clock_ns": end_position.as_nanos(),
                "start_read_ns": start_read.as_nanos(),
                "end_read_ns": end_read.as_nanos(),
                "start_picture_ns": start.last_frame_pts.map(|pts| pts.as_nanos()),
                "end_picture_ns": end.last_frame_pts.map(|pts| pts.as_nanos()),
                "dropped": end.frames_dropped - start.frames_dropped,
                "unmounted": end.frames_unmounted - start.frames_unmounted,
                "video_fps": shown as f64 / elapsed,
                "view_fps": (!controls).then_some((end_renders - renders) as f64 / elapsed),
                "max_drift_ms": end.max_drift.map(|d| d.as_secs_f64() * 1000.),
            });
            if stall {
                row["foreground_stall_ms"] = json!(250);
            }
            if let (Some(a), Some(b)) = (start.frame_drops, end.frame_drops) {
                assert_eq!(start.frames_dropped, a.total());
                assert_eq!(end.frames_dropped, b.total());
                row["frame_drops"] = json!({
                    "decoder": b.decoder - a.decoder,
                    "orientation": b.orientation - a.orientation,
                    "conversion": b.conversion - a.conversion,
                    "sink": b.sink - a.sink,
                    "copy": b.copy - a.copy,
                    "replaced": b.replaced - a.replaced,
                });
            }
            if let Some((wake, used, rss, sampled)) = observed {
                let (begin, bytes, finish) = rss.await;
                row["timer"] = json!({
                    "background_ns": wake.as_nanos(),
                    // Keep E40's original wake-to-resume field, including the
                    // new sample cost. E63 reports the remainder separately.
                    "foreground_wait_ns": interval.saturating_sub(wake).as_nanos(),
                    "sample_ns": sampled.saturating_sub(wake).as_nanos(),
                    "dispatch_ns": interval.saturating_sub(sampled).as_nanos(),
                    "cpu_percent": used.map(|u| u.as_secs_f64() * 100. / wake.as_secs_f64()),
                    "rss_mib": bytes.map(|n| n as f64 / 1048576.),
                    "rss_start_ns": begin.as_nanos(),
                    "rss_end_ns": finish.as_nanos(),
                    "guard_requested": guard,
                });
            }
            if timing {
                row["first_picture_ms"] = json!(first_picture_ms);
                println!("{row}");
                cx.update(|cx| cx.quit());
                return;
            }
            if let Some((prior, clock)) = boundary {
                row["boundary"] = json!({
                    "prior_clock_ns": clock.as_nanos(),
                    "prior_picture_ns": prior.last_frame_pts.map(|pts| pts.as_nanos()),
                    "submitted": start.frames_presented - prior.frames_presented,
                    "reported_drops": start.frames_dropped - prior.frames_dropped,
                });
            }
            if let Some(name) = panel_name {
                row["panel"] = json!(name);
            }
            if let Some(active) = memory::snapshot() {
                row["active_memory"] = active;
            }
            if profile {
                let player = view.read_with(cx, |v, _| v.player.clone());
                player.update(cx, |p, _| p.pause());
                let timer = Duration::from_millis;
                for phase in ["idle", "frozen", "empty"] {
                    if phase == "empty" {
                        view.update(cx, |v, cx| {
                            v.empty = true;
                            cx.notify();
                        });
                    }
                    cx.background_executor().timer(timer(500)).await;
                    let still = player.read_with(cx, |p, _| {
                        assert_eq!(p.state(), &PlaybackState::Paused);
                        (p.position(), p.stats())
                    });
                    let renders = view.read_with(cx, |v, _| v.renders);
                    let server = server_cpu();
                    let cpu = metrics::cpu_time().unwrap();
                    let wall = Instant::now();
                    // Absolute deadlines avoid accumulating render latency.
                    // Skip missed deadlines instead of queuing catch-up paints.
                    let mut requests = 0;
                    let ticks = if phase == "idle" { 1 } else { 120 };
                    for tick in 0..ticks {
                        let deadline =
                            Duration::from_secs_f64(5. * (tick + 1) as f64 / ticks as f64);
                        if wall.elapsed() >= deadline {
                            continue;
                        }
                        if phase != "idle" {
                            window.update(cx, |_, window, _| window.refresh()).unwrap();
                            requests += 1;
                        }
                        cx.background_executor()
                            .timer(deadline.saturating_sub(wall.elapsed()))
                            .await;
                    }
                    let elapsed = wall.elapsed().as_secs_f64();
                    let cpu = (metrics::cpu_time().unwrap() - cpu).as_secs_f64();
                    let server = server_cpu()
                        .zip(server)
                        .map(|(end, start)| (end - start) * 100. / elapsed);
                    let renders = view.read_with(cx, |v, _| v.renders) - renders;
                    player.read_with(cx, |p, _| {
                        assert_eq!(p.state(), &PlaybackState::Paused);
                        assert!(p.position().abs_diff(still.0) < timer(100));
                        assert_eq!(p.stats().frames_presented, still.1.frames_presented);
                        assert_eq!(p.stats().frames_dropped, still.1.frames_dropped);
                    });
                    row[phase] = json!({
                        "requests": requests, "renders": renders,
                        "seconds": elapsed, "cpu_percent": cpu * 100. / elapsed,
                        "server_percent": server,
                        "rss_mib": metrics::resident_memory().map(|bytes| bytes as f64 / 1048576.),
                    });
                }
            }
            if lifecycle {
                row["first_picture_ms"] = json!(first_picture_ms);
                if probe {
                    checkpoint("active", &row);
                }
                let player = view.read_with(cx, |v, _| v.player.clone());
                let ms = Duration::from_millis;
                if captions {
                    player.read_with(cx, |p, _| captions::check(p, "Forest"));
                }
                player.update(cx, |p, _| p.pause());
                cx.background_executor().timer(ms(250)).await;
                let still = player.read_with(cx, |p, _| p.position());
                let baseline = metrics::cpu_time().unwrap();
                let switches = captions.then(captions::switches).flatten();
                let idle = Instant::now();
                cx.background_executor().timer(ms(2000)).await;
                let used = (metrics::cpu_time().unwrap() - baseline).as_secs_f64();
                row["paused_cpu_percent"] = json!(100. * used / idle.elapsed().as_secs_f64());
                if captions {
                    row["paused_switches"] =
                        json!(switches.and_then(|start| captions::switches()?.checked_sub(start)));
                }
                player.read_with(cx, |p, _| {
                    if captions {
                        captions::check(p, "Forest");
                    }
                    assert_eq!(p.state(), &PlaybackState::Paused);
                    assert!(p.position().abs_diff(still) < ms(100));
                });
                if probe {
                    checkpoint("paused", &row);
                }
                let done = std::rc::Rc::new(std::cell::Cell::new(None));
                let events = cx.update(|cx| {
                    cx.subscribe(&player, {
                        let done = done.clone();
                        move |_, event, _| {
                            if let PlayerEvent::Seeked(position) = event {
                                done.set(Some(*position));
                            }
                        }
                    })
                });
                let mut seeks = Vec::new();
                let mut commands = Vec::new();
                let mut offsets = Vec::new();
                let mut cpu_samples = Vec::new();
                let mut seek_captions = Vec::new();
                let mut resumes = Vec::new();
                let before_seeks = player.read_with(cx, |p, _| p.stats());
                for offset in [4, 12, 2, 10, 7, 1, 11, 5, 9, 3].repeat(2) {
                    let target = Duration::from_secs(offset);
                    done.set(None);
                    let before = player.read_with(cx, |p, _| p.stats().frames_presented);
                    let cpu = metrics::cpu_time().unwrap();
                    let start = Instant::now();
                    player.update(cx, |p, _| {
                        if bursts {
                            for extra in (1..=5).rev() {
                                p.seek(target + ms(150 * extra));
                            }
                        }
                        p.seek(target);
                    });
                    commands.push(start.elapsed().as_secs_f64() * 1000.);
                    loop {
                        if done.get().is_some_and(|pos| pos.abs_diff(target) < ms(250))
                            && player.read_with(cx, |p, _| {
                                let stats = p.stats();
                                stats.frames_presented > before
                                    && (!bursts
                                        || stats
                                            .last_frame_pts
                                            .is_some_and(|pts| pts.abs_diff(target) < ms(125)))
                                    && p.position().abs_diff(target) < ms(250)
                            })
                        {
                            break;
                        }
                        if start.elapsed() >= ms(3000) {
                            let (pos, state, stats) = player
                                .read_with(cx, |p, _| (p.position(), p.state().clone(), p.stats()));
                            if probe {
                                row["seek_failure"] = json!({
                                    "completed": seeks.len(),
                                    "target_seconds": offset,
                                    "event_seconds": done.get().map(|t| t.as_secs_f64()),
                                    "position_seconds": pos.as_secs_f64(),
                                    "new_frames": stats.frames_presented.saturating_sub(before),
                                    "picture_seconds": stats.last_frame_pts.map(|t| t.as_secs_f64()),
                                    "paused": state == PlaybackState::Paused,
                                });
                                checkpoint("seek_timeout", &row);
                                cx.update(|cx| cx.quit());
                                return;
                            }
                            panic!(
                                "paused seek stalled at {offset}, event {:?}, stats {stats:?}",
                                done.get()
                            );
                        }
                        cx.background_executor().timer(ms(5)).await;
                    }
                    seeks.push(start.elapsed().as_secs_f64() * 1000.);
                    offsets.push(player.read_with(cx, |p, _| {
                        p.stats()
                            .last_frame_pts
                            .map(|pts| pts.abs_diff(target).as_secs_f64() * 1000.)
                    }));
                    cx.background_executor().timer(ms(50)).await;
                    cpu_samples.push((metrics::cpu_time().unwrap() - cpu).as_secs_f64() * 1000.);
                    if resume {
                        // E39. Resume from the displayed preroll until at least
                        // three newer pictures arrive. Preserve any late frames.
                        let first = player.read_with(cx, |p, _| p.stats());
                        assert_eq!(first.last_frame_pts, Some(target));
                        let cpu = metrics::cpu_time().unwrap();
                        let start = Instant::now();
                        player.update(cx, |p, _| p.play());
                        let mut first_ms = None;
                        loop {
                            let count = player.read_with(cx, |p, _| p.stats().frames_presented)
                                - first.frames_presented;
                            if count > 0 {
                                first_ms
                                    .get_or_insert_with(|| start.elapsed().as_secs_f64() * 1000.);
                            }
                            if count >= 3 {
                                break;
                            }
                            assert!(start.elapsed() < ms(3000), "stalled after resume");
                            cx.background_executor().timer(ms(5)).await;
                        }
                        player.update(cx, |p, _| p.pause());
                        cx.background_executor().timer(ms(100)).await;
                        let end = player.read_with(cx, |p, _| {
                            assert_eq!(p.state(), &PlaybackState::Paused);
                            p.stats()
                        });
                        resumes.push(json!({
                            "start_ns": target.as_nanos(),
                            "end_ns": end.last_frame_pts.unwrap().as_nanos(),
                            "first_ms": first_ms,
                            "cpu_ms": (metrics::cpu_time().unwrap() - cpu).as_secs_f64() * 1000.,
                            "presented": end.frames_presented - first.frames_presented,
                            "dropped": end.frames_dropped - first.frames_dropped,
                        }));
                    }
                    if captions {
                        seek_captions.push(player.read_with(cx, |p, _| {
                            assert_eq!(p.state(), &PlaybackState::Paused);
                            json!({"seconds": offset, "text": p.text().as_deref()})
                        }));
                    }
                    if let Some(reference) = &reference
                        && seeks.len() <= 5
                        && matches!(offset, 4 | 12 | 7)
                    {
                        for (stage, subtitles) in [
                            ("embedded", None),
                            ("sidecar", Some(reference.clone())),
                            ("empty", Some(gpui_av::Subtitles::default())),
                        ] {
                            if subtitles.is_some() {
                                player.update(cx, |p, cx| p.set_subtitles(subtitles, cx));
                            }
                            cx.background_executor().timer(ms(200)).await;
                            println!("{}", json!({"stage":stage, "seconds":offset}));
                            cx.background_executor().timer(ms(600)).await;
                        }
                        player.update(cx, |p, cx| p.set_subtitles(None, cx));
                    }
                }
                if captions {
                    row["seek_captions"] = json!(seek_captions);
                }
                let after_seeks = player.read_with(cx, |p, _| p.stats());
                if resume {
                    row["resumes"] = json!(resumes);
                    row["total_presented"] = json!(after_seeks.frames_presented);
                    row["total_dropped"] = json!(after_seeks.frames_dropped);
                }
                row["seek_count_per_update"] = json!(if bursts { 6 } else { 1 });
                row["seek_commands_ms"] = json!(commands);
                row["seek_cpu_ms"] = json!(cpu_samples);
                row["seek_picture_error_ms"] = json!(offsets);
                row["seek_presented"] =
                    json!(after_seeks.frames_presented - before_seeks.frames_presented);
                row["seek_dropped"] =
                    json!(after_seeks.frames_dropped - before_seeks.frames_dropped);
                row["seek_ms"] = json!(seeks[0]);
                row["seek_samples_ms"] = json!(seeks);
                seeks.sort_by(f64::total_cmp);
                row["seek_p95_ms"] = json!(seeks[18]);
                if probe {
                    checkpoint("seeked", &row);
                }
                // E46. Run only after the playback, idle and seek measurements.
                if std::env::var_os("GPUI_AV_BUFFER_PROBE").is_some() {
                    row["buffer_probe"] = player.read_with(cx, |p, _| {
                        let expected = Duration::ZERO..p.duration().expect("finite local file");
                        let count = 10_000;
                        let cpu = metrics::cpu_time().unwrap();
                        let wall = Instant::now();
                        for _ in 0..count {
                            assert_eq!(std::hint::black_box(p.buffered()), std::slice::from_ref(&expected));
                        }
                        let elapsed = wall.elapsed();
                        let used = metrics::cpu_time().unwrap() - cpu;
                        json!({"calls": count, "elapsed_ns": elapsed.as_nanos(), "cpu_ns": used.as_nanos()})
                    });
                }
                drop(events);
                let weak = player.downgrade();
                drop(player);
                drop(view);
                window
                    .update(cx, |_, window, cx| {
                        window.replace_root(cx, |_, _| gpui::Empty);
                    })
                    .unwrap();
                cx.background_executor().timer(ms(500)).await;
                assert!(weak.upgrade().is_none(), "player retained");
                row["after_drop_mib"] =
                    json!(metrics::resident_memory().map(|b| b as f64 / 1048576.));
            }
            if lifecycle && row.get("active_memory").is_some() {
                row["released_memory"] = json!(memory::snapshot());
            }
            println!("{row}");
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

fn checkpoint(phase: &str, metrics: &serde_json::Value) {
    use std::io::Write;
    let mut output = std::io::stdout().lock();
    writeln!(
        output,
        "{}",
        json!({"checkpoint": phase, "metrics": metrics})
    )
    .unwrap();
    output.flush().unwrap();
}
