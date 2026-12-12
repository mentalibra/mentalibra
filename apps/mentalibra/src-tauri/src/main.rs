// No console window next to the app on Windows. `dev` is set by tauri-build
// only for `tauri dev`, so log output stays visible there; every bundled
// build, including the `--debug` test installers from CI, runs without one.
#![cfg_attr(not(dev), windows_subsystem = "windows")]

fn main() {
    mentalibra_app_lib::run()
}
