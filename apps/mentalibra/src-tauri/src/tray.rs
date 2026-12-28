//! Keeps the app running on Windows while no window is open.

use std::{
    env,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread,
};

use mentalibra_core::reminder::{NotificationChannel, NotificationContent};
use mentalibra_household::{
    autostart_provider::{AutostartProvider, AutostartState},
    notification_provider::NotificationProvider,
};
use tauri::{
    App, AppHandle, Emitter, Manager, Window, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::{
    autostart_system::AutostartSystem,
    interactors::SharedInteractors,
    private::lock_private_area,
    reminder_system::ReminderSystem,
    sync::{show_window, sync_now},
    vault::lock_vault,
};

/// Windows starts the app with this when somebody signs in.
pub const HIDDEN: &str = "--hidden";

/// Whether there has been a window since this app was started.
static WAS_SHOWN: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
struct Texts {
    open: &'static str,
    sync: &'static str,
    quit: &'static str,
    still_running: &'static str,
    still_running_hint: &'static str,
}

const ENGLISH: Texts = Texts {
    open: "Open",
    sync: "Sync now",
    quit: "Quit",
    still_running: "Mentalibra keeps running",
    still_running_hint: "You find it next to the clock. “Quit” there ends it.",
};

const GERMAN: Texts = Texts {
    open: "Öffnen",
    sync: "Jetzt abgleichen",
    quit: "Beenden",
    still_running: "Mentalibra läuft weiter",
    still_running_hint: "Du findest es neben der Uhr. Dort beendest du es mit „Beenden“.",
};

fn texts() -> Texts {
    let language = ReminderSystem::default().read_language();
    match language.split(['-', '_']).next() {
        Some("de") => GERMAN,
        _ => ENGLISH,
    }
}

/// Whether nobody has seen a window of this app yet.
pub fn is_hidden_start() -> bool {
    env::args().any(|arg| arg == HIDDEN) && !WAS_SHOWN.load(Relaxed)
}

/// Adds the icon next to the clock. Without a window the household is loaded
/// from here, and stays locked.
pub fn set_up(app: &App) -> tauri::Result<()> {
    let texts = texts();
    let open = MenuItem::with_id(app, "open", texts.open, true, None::<&str>)?;
    let sync = MenuItem::with_id(app, "sync", texts.sync, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", texts.quit, true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Mentalibra")
        .menu(&Menu::with_items(app, &[&open, &sync, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => open_window(app),
            "sync" => sync_now(),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            let is_click = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if is_click {
                open_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    if is_hidden_start() {
        let app = app.handle().clone();
        thread::spawn(move || {
            app.state::<SharedInteractors>()
                .run(&app, |interactors| interactors.start());
        });
    } else {
        WAS_SHOWN.store(true, Relaxed);
    }
    Ok(())
}

pub fn open_window(app: &AppHandle) {
    WAS_SHOWN.store(true, Relaxed);
    show_window(app);
}

/// Closing the window ends the app, unless it starts at sign-in: then only the
/// window goes, and everything that needs a PIN is locked.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle().clone();
    if AutostartSystem::new(app.clone()).read_state() != AutostartState::On {
        return;
    }
    // Rather end than stay open with everything unlocked.
    if window.hide().is_err() {
        return;
    }
    api.prevent_close();
    // It waits for a moment, and the window must not.
    thread::spawn(move || {
        lock_vault(app.state());
        lock_private_area(app.clone(), app.state());
        // The page has to know that both are closed.
        let _ = app.emit("window-hidden", ());
    });
}

/// The page asks for this the first time.
#[tauri::command(async)]
pub fn tell_about_tray() {
    let texts = texts();
    ReminderSystem::default().show(&NotificationContent {
        tag: "tray".into(),
        // One that comes without a sound.
        channel: NotificationChannel::Updates,
        channel_name: texts.still_running,
        lock_screen_text: texts.still_running,
        title: texts.still_running.into(),
        lines: vec![texts.still_running_hint.into()],
    });
}
