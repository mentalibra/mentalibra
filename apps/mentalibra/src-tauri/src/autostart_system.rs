//! Whether the system this app runs on starts it at sign-in. Only Windows
//! needs that: Android runs the background work without the app.

use mentalibra_household::autostart_provider::{AutostartProvider, AutostartState};
use tauri::AppHandle;

#[derive(Debug)]
pub struct AutostartSystem {
    #[cfg_attr(not(windows), expect(dead_code))]
    app: AppHandle,
}

impl AutostartSystem {
    pub const fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

#[cfg(windows)]
impl AutostartProvider for AutostartSystem {
    /// Also sees when somebody has switched it off in the Task Manager.
    fn read_state(&self) -> AutostartState {
        use tauri_plugin_autostart::ManagerExt;

        match self.app.autolaunch().is_enabled() {
            Ok(true) => AutostartState::On,
            _ => AutostartState::Off,
        }
    }

    fn switch(&self, is_on: bool) {
        use tauri_plugin_autostart::ManagerExt;

        let autostart = self.app.autolaunch();
        let switched = match is_on {
            true => autostart.enable(),
            false => autostart.disable(),
        };
        if let Err(error) = switched {
            eprintln!("starting at sign-in was not changed: {error}");
        }
    }
}

#[cfg(not(windows))]
impl AutostartProvider for AutostartSystem {
    fn read_state(&self) -> AutostartState {
        AutostartState::NotAvailable
    }

    fn switch(&self, _is_on: bool) {}
}
