//! Standalone consumer of the packaged public API. Each invocation uses
//! a real platform event loop and no controls or window.
use gpui::{App, AsyncApp, Entity};
use gpui_av_platform::{
    PlaybackState, PlayerEvent, Source, TrackKind, VideoPlayer, audio_player, media_player,
};
use std::{
    cell::Cell,
    process::ExitCode,
    rc::Rc,
    time::{Duration, Instant},
};

async fn wait_for(
    cx: &mut AsyncApp,
    player: &Entity<VideoPlayer>,
    step: &str,
    ready: impl Fn(&VideoPlayer) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if player.read_with(cx, |p, _| {
            assert!(
                !matches!(p.state(), PlaybackState::Failed(_)) && Instant::now() < deadline,
                "{step} on {} at {:?} failed or timed out in {:?}, info={:?}, cue={:?}",
                p.backend_name(),
                p.position(),
                p.state(),
                p.info(),
                p.text()
            );
            ready(p)
        }) {
            return;
        }
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
}

async fn tracks(cx: &mut AsyncApp, player: &Entity<VideoPlayer>) {
    wait_for(cx, player, "track discovery", |p| {
        let count = |kind| p.info().tracks.iter().filter(|t| t.kind == kind).count();
        p.state() == &PlaybackState::Playing
            && count(TrackKind::Audio) == 2
            && count(TrackKind::Text) >= 1
    })
    .await;
    let next = player.update(cx, |p, _| {
        println!("backend={} info={:?}", p.backend_name(), p.info());
        let next = match p.info().audio_track {
            Some(0) => 1,
            Some(1) => 0,
            _ => panic!("no active audio track"),
        };
        p.select_audio_track(next);
        next
    });
    wait_for(cx, player, "alternate audio", |p| {
        p.info().audio_track == Some(next)
    })
    .await;
    player.update(cx, |p, _| p.select_text_track(Some(0)));
    wait_for(cx, player, "enable captions", |p| {
        p.info().text_track == Some(0)
    })
    .await;
    wait_for(cx, player, "embedded text", |p| {
        p.text().is_some_and(|cue| cue.trim() == "Orchard")
    })
    .await;
    assert_eq!(
        player.read_with(cx, |p, _| p.info().audio_track),
        Some(next)
    );
    player.update(cx, |p, _| p.select_text_track(None));
    wait_for(cx, player, "caption dismissal", |p| {
        p.info().text_track.is_none() && p.text().is_none()
    })
    .await;
    player.update(cx, |p, cx| p.close(cx));
    println!("track selection, embedded cue and dismissal passed");
}

async fn lifecycle(cx: &mut AsyncApp, video: std::path::PathBuf, audio: std::path::PathBuf) {
    let missing = video.with_extension("missing.mp4");
    assert!(!missing.exists());
    let mut released = Vec::new();
    let cycles = std::env::var("GPUI_AV_CYCLES").map_or(10, |v| v.parse::<u32>().unwrap());
    assert!(cycles >= 3);
    for cycle in 0..cycles {
        for (index, path) in [&missing, &video, &audio].into_iter().enumerate() {
            let player = cx.update(|cx| {
                let source = Source::file(path.clone());
                let p = if index == 2 {
                    audio_player(source, cx)
                } else {
                    media_player(source, cx)
                };
                p.update(cx, |p, cx| {
                    p.set_muted(true, cx);
                    p.play();
                });
                p
            });
            if index == 0 {
                let deadline = Instant::now() + Duration::from_secs(15);
                while !player.read_with(cx, |p, _| matches!(p.state(), PlaybackState::Failed(_))) {
                    assert!(Instant::now() < deadline, "missing file never failed");
                    cx.background_executor()
                        .timer(Duration::from_millis(20))
                        .await;
                }
            } else if cycle % 3 != 1 {
                wait_for(cx, &player, "recover", |p| {
                    p.state() == &PlaybackState::Playing
                        && p.position() > Duration::from_millis(150)
                })
                .await;
                player.update(cx, |p, _| p.seek(Duration::from_secs(2)));
            }
            if index == 0 || cycle % 3 != 2 {
                let retained = player.clone();
                player.update(cx, |p, cx| {
                    p.close(cx);
                    p.close(cx);
                    p.play();
                });
                retained.read_with(cx, |p, _| {
                    if index == 0 {
                        assert!(matches!(p.state(), PlaybackState::Failed(_)));
                    } else {
                        assert_eq!(p.state(), &PlaybackState::Closed);
                    }
                });
            }
            released.push(player.downgrade());
        }
        cx.background_executor()
            .timer(Duration::from_millis(150))
            .await;
        assert!(
            released.iter().all(|p| p.upgrade().is_none()),
            "retained player in cycle {cycle}"
        );
        #[cfg(target_os = "linux")]
        {
            let fds = std::fs::read_dir("/proc/self/fd").unwrap().count();
            let threads = std::fs::read_dir("/proc/self/task").unwrap().count();
            let status = std::fs::read_to_string("/proc/self/status").unwrap();
            let rss = status
                .lines()
                .find(|s| s.starts_with("VmRSS:"))
                .unwrap_or_default();
            println!("cycle={cycle} fds={fds} threads={threads} {rss}");
        }
    }
    #[cfg(target_os = "linux")]
    {
        let files = [video.canonicalize().unwrap(), audio.canonicalize().unwrap()];
        let deadline = Instant::now() + Duration::from_secs(5);
        while std::fs::read_dir("/proc/self/fd")
            .unwrap()
            .flatten()
            .filter_map(|fd| std::fs::read_link(fd.path()).ok())
            .any(|path| files.contains(&path))
        {
            assert!(
                Instant::now() < deadline,
                "media files still open after shutdown"
            );
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
        }
    }
    // A released GPUI entity can still leave an AVPlayerItem behind.
    // Opt in locally because heap needs permission to inspect this process.
    #[cfg(target_os = "macos")]
    if std::env::var_os("GPUI_AV_CHECK_HEAP").is_some() {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        let output = std::process::Command::new("/usr/bin/heap")
            .arg(std::process::id().to_string())
            .output()
            .expect("run macOS heap");
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && report.contains("CLASS_NAME") && report.contains("ObjC"),
            "cannot read native object counts: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for row in report.lines() {
            assert!(
                !matches!(
                    row.split_whitespace().nth(3),
                    Some("AVPlayer" | "AVPlayerItem")
                ),
                "native playback object after shutdown: {row}"
            );
        }
        println!("no AVPlayer or AVPlayerItem after shutdown");
    }
    println!("released all {} players", released.len());
}

// The loopback server holds response headers until after close. Verify
// the replacement starts in that same app and the old player stays closed.
async fn cancel_loading(cx: &mut AsyncApp, player: &Entity<VideoPlayer>, dir: std::path::PathBuf) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !dir.join("requested").exists() {
        assert!(Instant::now() < deadline, "no network request");
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
    let start = Instant::now();
    player.update(cx, |p, cx| {
        assert!(!matches!(p.state(), PlaybackState::Failed(_)));
        p.close(cx);
        assert_eq!(p.state(), &PlaybackState::Closed);
    });
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "close waited for response headers"
    );
    let next = cx.update(|cx| media_player(Source::file(dir.join("clip.mp4")), cx));
    next.update(cx, |p, cx| {
        p.set_muted(true, cx);
        p.play();
    });
    wait_for(cx, &next, "play while earlier request stalls", |p| {
        p.state() == &PlaybackState::Playing && p.position() > Duration::from_millis(150)
    })
    .await;
    std::fs::write(dir.join("release"), []).unwrap();
    let resumed = next.read_with(cx, |p, _| p.position());
    wait_for(cx, &next, "play after late response", |p| {
        p.position() > resumed + Duration::from_secs(1)
    })
    .await;
    assert!(dir.join("answered").exists());
    player.read_with(cx, |p, _| assert_eq!(p.state(), &PlaybackState::Closed));
    next.update(cx, |p, cx| p.close(cx));
    println!("closed stalled player and played replacement through late response");
}

// scripts/check-output.py reads the private sound server's monitor at
// each marker. Keep both the process and closed handles alive throughout.
async fn monitor_output(cx: &mut AsyncApp, voice: std::path::PathBuf, movie: std::path::PathBuf) {
    async fn sample(cx: &mut AsyncApp, phase: &str) {
        cx.background_executor()
            .timer(Duration::from_millis(1200))
            .await;
        println!("sample {phase}");
    }
    let first = cx.update(|cx| audio_player(Source::file(voice.clone()), cx));
    first.update(cx, |p, cx| {
        p.set_volume(1.0, cx);
        p.play();
    });
    wait_for(cx, &first, "voice", |p| {
        p.position() > Duration::from_millis(200)
    })
    .await;
    sample(cx, "voice").await;
    first.update(cx, |p, cx| p.set_volume(0.5, cx));
    sample(cx, "half").await;
    first.update(cx, |p, cx| p.set_muted(true, cx));
    sample(cx, "mute").await;
    first.update(cx, |p, cx| {
        p.set_volume(1.0, cx);
        p.set_muted(false, cx);
    });
    sample(cx, "unmute").await;
    first.update(cx, |p, _| p.pause());
    sample(cx, "pause").await;
    first.update(cx, |p, _| p.play());
    sample(cx, "resume").await;
    first.update(cx, |p, cx| p.close(cx));
    let second = cx.update(|cx| media_player(Source::file(movie), cx));
    second.update(cx, |p, _| p.play());
    wait_for(cx, &second, "movie", |p| {
        p.position() > Duration::from_millis(200)
    })
    .await;
    sample(cx, "movie").await;
    // Keep the movie running while a new voice starts and stops independently.
    let third = cx.update(|cx| audio_player(Source::file(voice), cx));
    third.update(cx, |p, _| p.play());
    wait_for(cx, &third, "concurrent voice", |p| {
        p.position() > Duration::from_millis(200)
    })
    .await;
    sample(cx, "both").await;
    second.update(cx, |p, cx| p.set_muted(true, cx));
    sample(cx, "voice_only").await;
    second.update(cx, |p, cx| p.set_muted(false, cx));
    sample(cx, "both_again").await;
    third.update(cx, |p, cx| p.close(cx));
    sample(cx, "movie_only").await;
    second.update(cx, |p, cx| p.close(cx));
    sample(cx, "close").await;
    for player in [&first, &second, &third] {
        player.read_with(cx, |p, _| assert_eq!(p.state(), &PlaybackState::Closed));
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let mode = args
        .next()
        .expect("video, audio, device-audio, tracks, lifecycle, monitor, http, cancel or denied");
    let device = mode == "device-audio";
    let audio = mode == "audio" || device;
    let denied = mode == "denied";
    let passed = Rc::new(Cell::new(false));
    let done = passed.clone();
    gpui_platform::headless().run(move |cx: &mut App| {
        if mode == "monitor" {
            assert_eq!(std::env::var("PULSE_SINK").as_deref(), Ok("gpui_av_test"));
            let voice = args.next().unwrap().into();
            let movie = args.next().unwrap().into();
            cx.spawn(async move |cx| {
                monitor_output(cx, voice, movie).await;
                done.set(true);
                cx.update(|cx| cx.quit());
            })
            .detach();
            return;
        }
        if mode == "lifecycle" {
            let video = args.next().expect("video file").into();
            let audio = args.next().expect("audio file").into();
            cx.spawn(async move |cx| {
                lifecycle(cx, video, audio).await;
                done.set(true);
                cx.update(|cx| cx.quit());
            })
            .detach();
            return;
        }
        let source = if mode == "http" || mode == "cancel" || denied {
            let port: u16 = args.next().unwrap().into_string().unwrap().parse().unwrap();
            let path = args.next().unwrap().into_string().unwrap();
            Source::url(format!("http://127.0.0.1:{port}/{path}")).header(
                "Authorization",
                if denied {
                    "Bearer invalid"
                } else {
                    "Bearer lab"
                },
            )
        } else {
            assert!(audio || mode == "video" || mode == "tracks");
            Source::file(args.next().expect("path to a clip over five seconds"))
        };
        let player = if audio {
            audio_player(source, cx)
        } else {
            media_player(source, cx)
        };
        let seeked = Rc::new(Cell::new(None));
        let events = cx.subscribe(&player, {
            let seeked = seeked.clone();
            move |_, event, _| {
                if let PlayerEvent::Seeked(at) = event {
                    seeked.set(Some(*at));
                }
            }
        });
        player.update(cx, |p, cx| {
            p.set_volume(0.25, cx);
            p.set_muted(!device, cx);
            p.play();
        });
        cx.spawn(async move |cx| {
            if mode == "cancel" {
                cancel_loading(cx, &player, args.next().unwrap().into()).await;
                let weak = player.downgrade();
                drop(events);
                drop(player);
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                assert!(weak.upgrade().is_none());
                done.set(true);
                cx.update(|cx| cx.quit());
                return;
            }
            if mode == "tracks" {
                tracks(cx, &player).await;
                done.set(true);
                cx.update(|cx| cx.quit());
                return;
            }
            if denied {
                let deadline = Instant::now() + Duration::from_secs(20);
                loop {
                    let state = player.read_with(cx, |p, _| p.state().clone());
                    if let PlaybackState::Failed(error) = state {
                        assert_eq!(error.kind(), gpui_av_platform::ErrorKind::Unauthorized);
                        assert!(!error.message().contains("Bearer invalid"));
                        println!("invalid credentials rejected");
                        done.set(true);
                        cx.update(|cx| cx.quit());
                        return;
                    }
                    assert!(Instant::now() < deadline && state != PlaybackState::Playing);
                    cx.background_executor()
                        .timer(Duration::from_millis(20))
                        .await;
                }
            }
            wait_for(cx, &player, "play", |p| {
                p.state() == &PlaybackState::Playing && p.position() > Duration::from_millis(200)
            })
            .await;
            let check_device = |p: &VideoPlayer| {
                if device {
                    let expected = match std::env::consts::OS {
                        "windows" => "mediafoundation",
                        "macos" => "avfoundation",
                        "linux" => "gstreamer",
                        os => panic!("unknown desktop backend for {os}"),
                    };
                    assert_eq!(p.backend_name(), expected, "unexpected audio backend");
                }
            };
            let duration = player.update(cx, |p, _| {
                check_device(p);
                println!(
                    "backend={} audio_only={} info={:?}",
                    p.backend_name(),
                    audio,
                    p.info()
                );
                assert_eq!(p.is_audio_only(), audio);
                assert_eq!(p.info().has_video, !audio);
                assert_eq!(p.info().has_audio, Some(true));
                assert_eq!(p.muted(), !device);
                assert_eq!(p.volume(), 0.25);
                p.pause();
                p.duration().expect("local file duration")
            });
            assert!(duration > Duration::from_secs(5));
            wait_for(cx, &player, "pause", |p| {
                p.state() == &PlaybackState::Paused
            })
            .await;
            let target = duration - Duration::from_secs(2);
            player.update(cx, |p, cx| {
                p.set_looping(true, cx);
                p.seek(target);
            });
            wait_for(cx, &player, "paused seek", |p| {
                let close = |at: Duration| at.abs_diff(target) < Duration::from_millis(250);
                seeked.get().is_some_and(close) && close(p.position())
            })
            .await;
            player.update(cx, |p, _| p.play());
            wait_for(cx, &player, "resume", |p| {
                p.state() == &PlaybackState::Playing
                    && p.position() > target + Duration::from_millis(150)
            })
            .await;
            wait_for(cx, &player, "loop", |p| {
                p.state() == &PlaybackState::Playing && p.position() < Duration::from_secs(2)
            })
            .await;
            player.update(cx, |p, cx| {
                p.set_looping(false, cx);
                p.seek(target);
            });
            wait_for(cx, &player, "end", |p| p.state() == &PlaybackState::Ended).await;
            player.update(cx, |p, cx| {
                check_device(p);
                p.close(cx);
                assert_eq!(p.state(), &PlaybackState::Closed);
            });
            let weak = player.downgrade();
            drop(events);
            drop(player);
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            assert!(weak.upgrade().is_none());
            println!("play, pause, seek, resume, loop, end, close and release passed");
            done.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    if passed.get() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
