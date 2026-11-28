#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    #[cfg(not(windows))]
    rune::set_app_icon(include_bytes!(concat!(env!("OUT_DIR"), "/r4code.png")).as_slice())
        .expect("load the built-in R4 Code icon");

    rune::prewarm_gpu();
    r4code::ui::run_desktop();
}
