use std::cell::RefCell;

use gpui::{TestAppContext, VisualTestContext, size};
use gpui_av::{Backend, Error, EventSink, MediaInfo, Placement, Session, Source, Track};

use super::*;

#[derive(Default)]
struct Record {
    sources: RefCell<Vec<Source>>,
    seeks: RefCell<Vec<Duration>>,
    tracks: RefCell<Vec<(TrackKind, Option<usize>)>>,
    sink: RefCell<Option<EventSink>>,
}

struct Mock(Rc<Record>);

impl Backend for Mock {
    fn name(&self) -> &'static str {
        "mock"
    }
    fn open(
        &self,
        source: Source,
        events: EventSink,
        _: &mut App,
    ) -> Result<Box<dyn Session>, Error> {
        self.0.sources.borrow_mut().push(source);
        events.info(MediaInfo {
            duration: Some(Duration::from_secs(20)),
            natural_size: Some(size(640, 360)),
            has_video: true,
            tracks: vec![
                Track::new(TrackKind::Audio, 0),
                Track::new(TrackKind::Audio, 2),
                Track::new(TrackKind::Text, 1),
            ],
            audio_track: Some(0),
            ..Default::default()
        });
        events.state(PlaybackState::Paused);
        *self.0.sink.borrow_mut() = Some(events);
        Ok(Box::new(Mock(self.0.clone())))
    }
}

impl Session for Mock {
    fn needs_frames(&self) -> bool {
        false
    }
    fn play(&mut self) {
        self.0
            .sink
            .borrow()
            .as_ref()
            .unwrap()
            .state(PlaybackState::Playing);
    }
    fn pause(&mut self) {
        self.0
            .sink
            .borrow()
            .as_ref()
            .unwrap()
            .state(PlaybackState::Paused);
    }
    fn seek(&mut self, target: Duration) {
        self.0.seeks.borrow_mut().push(target);
    }
    fn set_muted(&mut self, _: bool) {}
    fn set_volume(&mut self, _: f32) {}
    fn set_looping(&mut self, _: bool) {}
    fn select_track(&mut self, kind: TrackKind, index: Option<usize>) {
        self.0.tracks.borrow_mut().push((kind, index));
    }
    fn position(&self) -> Duration {
        Duration::from_secs(18)
    }
    fn paint(&mut self, _: Placement, _: &mut Window, _: &mut App) {}
}

fn setup(cx: &mut TestAppContext) -> (Entity<PlayerView>, Rc<Record>, &mut VisualTestContext) {
    let log = Rc::new(Record::default());
    let player = cx.new(|cx| {
        VideoPlayer::with_backend(Source::file("demo.mp4"), Rc::new(Mock(log.clone())), cx)
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let view = PlayerView::new(player, cx);
        window.focus(&view.focus_handle(cx), cx);
        view
    });
    cx.run_until_parked();
    (view, log, cx)
}

// Observe actual notifications over one clock interval. Keep the player
// state fixed so unrelated state changes cannot supply a false tick.
fn ticks(view: &Entity<PlayerView>, cx: &TestAppContext) -> bool {
    let notified = Rc::new(Cell::new(false));
    let _watch = cx.update(|cx| {
        let notified = notified.clone();
        cx.observe(view, move |_, _| notified.set(true))
    });
    cx.executor().advance_clock(Duration::from_millis(260));
    cx.run_until_parked();
    notified.get()
}

#[gpui::test]
fn focused_shortcuts_drive_the_original_player(cx: &mut TestAppContext) {
    let (view, log, cx) = setup(cx);
    cx.simulate_keystrokes("space right left home down m l");
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        let player = view.player().read(cx);
        assert_eq!(player.state(), &PlaybackState::Playing);
        assert_eq!(player.volume(), 0.95);
        assert!(player.muted() && player.looping());
    });
    assert!(!ticks(&view, cx));
    assert_eq!(
        log.seeks.borrow().as_slice(),
        [20, 13, 0].map(Duration::from_secs)
    );
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        assert_eq!(view.player().read(cx).state(), &PlaybackState::Paused)
    });
}

#[gpui::test]
fn scrub_commits_once_and_clamps_outside_the_rail(cx: &mut TestAppContext) {
    let (view, log, cx) = setup(cx);
    let bounds = view.read_with(cx, |view, _| view.timeline.get());
    let mut at = bounds.center();
    cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    at.x += bounds.size.width * 0.25;
    cx.simulate_mouse_move(at, MouseButton::Left, Default::default());
    cx.run_until_parked();
    assert!(log.seeks.borrow().is_empty());
    assert_eq!(
        view.read_with(cx, |view, _| view.preview),
        Some(Duration::from_secs(15))
    );
    at.x = px(1.);
    cx.simulate_mouse_up(at, MouseButton::Left, Default::default());
    cx.run_until_parked();
    assert_eq!(log.seeks.borrow().as_slice(), [Duration::ZERO]);
}

#[gpui::test]
fn track_selection_uses_backend_indices_and_cycles_captions_off(cx: &mut TestAppContext) {
    let (view, log, cx) = setup(cx);
    view.update(cx, |view, cx| {
        view.run(Command::Next(TrackKind::Audio), cx);
        view.run(Command::Next(TrackKind::Text), cx);
        let mut info = view.player.read(cx).info().clone();
        info.text_track = Some(1);
        log.sink.borrow().as_ref().unwrap().info(info);
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| view.run(Command::Next(TrackKind::Text), cx));
    assert_eq!(
        log.tracks.borrow().as_slice(),
        [
            (TrackKind::Audio, Some(2)),
            (TrackKind::Text, Some(1)),
            (TrackKind::Text, None)
        ]
    );
}

#[test]
fn elapsed_time_displays_hours_for_long_films() {
    assert_eq!(clock(Duration::from_secs(65)), "1:05");
    assert_eq!(clock(Duration::from_secs(3665)), "1:01:05");
}

#[gpui::test]
fn volume_drag_unmutes_and_clamps(cx: &mut TestAppContext) {
    let (view, _, cx) = setup(cx);
    cx.simulate_keystrokes("m");
    let bounds = view.read_with(cx, |view, _| view.volume_bounds.get());
    cx.simulate_mouse_down(bounds.center(), MouseButton::Left, Default::default());
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        let player = view.player.read(cx);
        assert!(!player.muted());
        assert_eq!(player.volume(), 0.5);
    });
    let mut end = bounds.center();
    end.x += bounds.size.width;
    cx.simulate_mouse_up(end, MouseButton::Left, Default::default());
    cx.run_until_parked();
    view.read_with(cx, |view, cx| assert_eq!(view.player.read(cx).volume(), 1.));
}

#[gpui::test]
fn live_audio_has_a_clock_while_playing_and_no_relative_seek(cx: &mut TestAppContext) {
    let (view, log, cx) = setup(cx);
    let sink = log.sink.borrow().clone().unwrap();
    sink.info(MediaInfo {
        has_audio: Some(true),
        ..Default::default()
    });
    sink.state(PlaybackState::Playing);
    cx.run_until_parked();
    cx.simulate_keystrokes("right");
    assert!(log.seeks.borrow().is_empty());
    assert!(ticks(&view, cx));
    sink.state(PlaybackState::Paused);
    cx.run_until_parked();
    assert!(!ticks(&view, cx));
}

#[gpui::test]
fn audio_uses_host_backend_and_stays_compact(cx: &mut TestAppContext) {
    let log = Rc::new(Record::default());
    cx.update(|cx| gpui_av::set_default_backend(Rc::new(Mock(log.clone())), cx));
    let source = Source::url("https://example.test/movie.mp4").header("Authorization", "token");
    let player = cx.update(|cx| audio_player(source.clone(), cx));
    player.update(cx, |p, _| p.seek(Duration::from_secs(3)));
    let view = cx.new(|cx| {
        PlayerView::new(player, cx)
            .with_window_fullscreen()
            .with_native_overlay()
    });
    view.read_with(cx, |v, _| {
        assert!(v.audio_only && !v.fullscreen && !v.overlay)
    });
    let _compact = cx.new(|cx| PlayerView::audio(source.clone(), cx));
    let _movie = cx.new(|cx| PlayerView::from_source(source.clone(), cx));
    let sources = log.sources.borrow();
    assert_eq!(sources.len(), 3);
    assert!(sources[0].is_audio_only() && sources[1].is_audio_only());
    assert_eq!(sources[0].headers(), source.headers());
    assert!(!sources[2].is_audio_only());
    assert_eq!(*log.seeks.borrow(), vec![Duration::from_secs(3)]);
}

#[cfg(target_os = "linux")]
#[gpui::test]
#[ignore = "requires GStreamer and GPUI_AV_CLIP with at least five seconds of audio"]
fn audio_plays_and_seeks_without_a_window(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Source::file(std::env::var_os("GPUI_AV_CLIP").expect("GPUI_AV_CLIP"));
    let player = cx.update(|cx| audio_player(source, cx));
    player.update(cx, |p, cx| {
        p.set_muted(true, cx);
        p.play();
    });
    for (step, offset) in [0, 3, 0].into_iter().enumerate() {
        if step != 0 {
            player.update(cx, |p, _| p.seek(Duration::from_secs(offset)));
        }
        let start = std::time::Instant::now();
        loop {
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
            let playing = player.read_with(cx, |p, _| {
                assert!(
                    !matches!(p.state(), PlaybackState::Failed(_)),
                    "{:?}",
                    p.state()
                );
                assert!(!p.info().has_video);
                assert!(p.natural_size().is_none());
                assert_eq!(p.stats().frames_presented, 0);
                p.info().has_audio == Some(true)
                    && p.state() == &PlaybackState::Playing
                    && p.position() > Duration::from_secs(offset) + Duration::from_millis(150)
                    && p.position() < Duration::from_secs(offset + 2)
            });
            if playing {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "playback stalled"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[gpui::test]
fn attachments_only_open_on_request_and_pause_previous_handles(cx: &mut TestAppContext) {
    let log = Rc::new(Record::default());
    cx.update(|cx| gpui_av::set_default_backend(Rc::new(Mock(log.clone())), cx));
    let mut slot = AttachmentPlayer::default();
    for id in 0..1000 {
        assert!(slot.view_for(&id).is_none());
    }
    assert!(log.sources.borrow().is_empty());
    cx.update(|cx| slot.open(1, Source::file("one.mp4"), cx));
    cx.run_until_parked();
    let first = slot.view_for(&1).unwrap();
    let old = first.read_with(cx, |view, _| view.player.clone());
    old.update(cx, |p, cx| {
        assert_eq!(p.state(), &PlaybackState::Playing);
        p.set_muted(true, cx);
        p.set_volume(0.25, cx);
        p.set_looping(true, cx);
    });
    cx.update(|cx| slot.open(2, Source::file("two.mp4").audio_only(), cx));
    cx.run_until_parked();
    assert!(slot.view_for(&1).is_none());
    old.read_with(cx, |p, _| assert_eq!(p.state(), &PlaybackState::Paused));
    let second = slot.view_for(&2).unwrap();
    second.read_with(cx, |view, cx| {
        let p = view.player.read(cx);
        assert!(p.muted() && p.is_audio_only() && !p.looping());
        assert_eq!(p.volume(), 0.25);
        assert_eq!(p.state(), &PlaybackState::Playing);
    });
    assert_eq!(log.sources.borrow().len(), 2);
    cx.update(|cx| {
        slot.close(cx);
        slot.close(cx);
    });
    cx.run_until_parked();
    assert!(slot.view_for(&2).is_none());
    second.read_with(cx, |view, cx| {
        assert_eq!(view.player.read(cx).state(), &PlaybackState::Paused)
    });
}

#[gpui::test]
fn attachment_retry_discards_old_view(cx: &mut TestAppContext) {
    let log = Rc::new(Record::default());
    cx.update(|cx| gpui_av::set_default_backend(Rc::new(Mock(log.clone())), cx));
    let mut slot = AttachmentPlayer::default();
    cx.update(|cx| slot.open("message/file", Source::file("partial.mp4"), cx));
    let weak = slot.view_for(&"message/file").unwrap().downgrade();
    cx.update(|cx| slot.open("message/file", Source::file("complete.mp4"), cx));
    cx.run_until_parked();
    assert!(weak.upgrade().is_none());
    assert!(slot.view_for(&"message/file").is_some());
    assert_eq!(
        log.sources.borrow().last(),
        Some(&Source::file("complete.mp4"))
    );
}

#[gpui::test]
fn narrow_transport_keeps_seek_and_volume_usable(cx: &mut TestAppContext) {
    let (view, _, cx) = setup(cx);
    for width in [320., 480., 800.] {
        cx.simulate_resize(size(px(width), px(280.)));
        cx.run_until_parked();
        let rail = view.read_with(cx, |v, _| {
            let rail = v.timeline.get();
            let volume = v.volume_bounds.get();
            assert!(rail.size.width > px(100.));
            assert!(volume.size.width >= px(26.));
            assert!(volume.right() <= px(width));
            rail
        });
        cx.simulate_mouse_down(rail.center(), MouseButton::Left, Default::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.timeline.get(), rail);
            assert_eq!(v.preview, Some(Duration::from_secs(10)));
        });
        cx.simulate_mouse_up(rail.center(), MouseButton::Left, Default::default());
        cx.run_until_parked();
    }
}

struct Masked {
    controls: Entity<PlayerView>,
    top: f32,
    mounted: bool,
}
impl Render for Masked {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().relative().overflow_hidden().child(
            div()
                .absolute()
                .top(px(self.top))
                .w(px(800.))
                .h(px(530.))
                .children(self.mounted.then(|| self.controls.clone())),
        )
    }
}

fn masked_player(
    source: Source,
    cx: &mut TestAppContext,
) -> (Entity<Masked>, Entity<PlayerView>, &mut VisualTestContext) {
    let log = Rc::new(Record::default());
    let audio = source.is_audio_only();
    let player = cx.new(|cx| VideoPlayer::with_backend(source, Rc::new(Mock(log.clone())), cx));
    let controls = cx.new(|cx| PlayerView::new(player, cx));
    let (parent, cx) = cx.add_window_view(|_, _| Masked {
        controls: controls.clone(),
        top: 0.,
        mounted: true,
    });
    cx.simulate_resize(size(px(800.), px(530.)));
    let sink = log.sink.borrow().clone().unwrap();
    if audio {
        sink.info(MediaInfo {
            duration: Some(Duration::from_secs(20)),
            has_audio: Some(true),
            ..Default::default()
        });
    }
    sink.state(PlaybackState::Playing);
    cx.run_until_parked();

    (parent, controls, cx)
}

#[gpui::test]
fn timeline_ticks_only_while_the_bar_alone_is_visible(cx: &mut TestAppContext) {
    let (parent, controls, cx) = masked_player(Source::file("demo.mp4"), cx);
    for (top, tick) in [
        (0., false),
        (-460., true),
        (-550., false),
        (-460., true),
        (0., false),
    ] {
        parent.update(cx, |parent, cx| {
            parent.top = top;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(ticks(&controls, cx), tick, "top {top}");
    }
}

#[gpui::test]
fn audio_clock_follows_the_mount_even_with_a_retained_handle(cx: &mut TestAppContext) {
    let (parent, controls, cx) = masked_player(Source::file("demo.mp4").audio_only(), cx);
    for (top, mounted, tick) in [
        (0., true, true),
        (550., true, false),
        (498., true, true),
        (0., false, false),
        (0., true, true),
        (-500., true, false),
    ] {
        parent.update(cx, |parent, cx| {
            parent.top = top;
            parent.mounted = mounted;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(ticks(&controls, cx), tick, "top {top}, mounted {mounted}");
    }
}

#[gpui::test]
fn attachment_release_ends_retained_video_and_audio_handles(cx: &mut TestAppContext) {
    let log = Rc::new(Record::default());
    cx.update(|cx| gpui_av::set_default_backend(Rc::new(Mock(log.clone())), cx));
    let mut slot = AttachmentPlayer::default().release_on_close();
    cx.update(|cx| slot.open(1, Source::file("one.mp4"), cx));
    cx.run_until_parked();
    let video = slot.view_for(&1).unwrap();
    let first = video.read_with(cx, |view, _| view.player.clone());
    first.update(cx, |p, cx| p.set_volume(0.25, cx));
    cx.update(|cx| slot.open(2, Source::file("voice.mp4").audio_only(), cx));
    cx.run_until_parked();
    video.read_with(cx, |v, cx| {
        assert_eq!(v.player.read(cx).state(), &PlaybackState::Closed)
    });
    let audio = slot.view_for(&2).unwrap();
    audio.read_with(cx, |v, cx| {
        assert_eq!(v.player.read(cx).volume(), 0.25);
        assert_eq!(v.player.read(cx).state(), &PlaybackState::Playing);
    });
    assert!(!ticks(&audio, cx), "unmounted handle should stay idle");
    cx.update(|cx| slot.close(cx));
    cx.run_until_parked();
    audio.read_with(cx, |v, cx| {
        assert_eq!(v.player.read(cx).state(), &PlaybackState::Closed);
    });
}
