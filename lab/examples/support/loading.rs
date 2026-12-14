//! E62 selects a policy only in the benchmark processes.
pub fn init(cx: &mut gpui::App) {
    match std::env::var("GPUI_AV_PROBE_LOADING").as_deref() {
        Ok("on-demand") => gpui_av_platform::init_on_demand(cx),
        Ok("preload") | Err(std::env::VarError::NotPresent) => gpui_av_platform::init(cx),
        _ => panic!("unknown loading policy"),
    }
}
