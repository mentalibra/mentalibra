const COMMANDS: &[&str] = &["register", "status", "unregister"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
