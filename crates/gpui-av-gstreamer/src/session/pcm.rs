// Linux mixed-format playback test. See experiments/e30-audio.

#[gpui::test]
#[ignore = "needs the isolated E30 audio harness"]
fn switch_mixed_rates(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let source = Source::file(std::env::var_os("GPUI_AV_TONES").unwrap());
    let initial: usize = std::env::var("GPUI_AV_FIRST").unwrap().parse().unwrap();
    assert!(initial <= 1);
    let switch_ms: u64 = std::env::var("GPUI_AV_SWITCH_MS").unwrap().parse().unwrap();
    let audio = std::env::var_os("GPUI_AV_WITH_VIDEO").is_none();
    let source = if audio { source.audio_only() } else { source };
    let player = cx.new(|cx| {
        let mut p = VideoPlayer::with_backend(source, Rc::new(crate::GStreamerBackend::new()), cx);
        p.set_muted(std::env::var_os("GPUI_AV_PCM_FD").is_none(), cx);
        p.set_looping(true, cx);
        p.select_audio_track(initial);
        p.play();
        p
    });
    let ms = Duration::from_millis;
    await_player(&player, cx, |p| {
        p.state() == &PlaybackState::Playing && p.position() >= ms(switch_ms)
    });
    player.update(cx, |p, _| {
        assert_eq!(p.info().audio_track, Some(initial));
        eprintln!("switch_ms={}", p.position().as_millis());
        p.select_audio_track(1 - initial);
    });
    await_player(&player, cx, |p| p.position() > ms(2600));
    await_player(&player, cx, |p| p.position() < ms(1000));
    player.update(cx, |p, cx| {
        assert_eq!(p.info().audio_track, Some(1 - initial));
        p.set_looping(false, cx);
    });
    await_player(&player, cx, |p| p.state() == &PlaybackState::Ended);
    player.update(cx, |p, cx| {
        let stats = p.stats();
        eprintln!(
            "submitted={} unmounted={} dropped={}",
            stats.frames_presented, stats.frames_unmounted, stats.frames_dropped
        );
        p.close(cx);
    });
}
