//! The print dialog of the system.

use serde::Serialize;
use tauri::WebviewWindow;

/// Whether there is something to print with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PrintOutcome {
    #[cfg_attr(not(target_os = "android"), expect(dead_code))]
    Opened,
    /// The page tries what its browser offers.
    NotAvailable,
}

/// Prints the page as it is. On Android a page cannot do that by itself, but
/// the system can, also into a PDF file and without any service of Google.
#[derive(Debug)]
pub struct PrintDialog;

impl PrintDialog {
    #[cfg(not(target_os = "android"))]
    pub fn open(_window: &WebviewWindow, _title: String) -> PrintOutcome {
        PrintOutcome::NotAvailable
    }

    /// Waits until the dialog is there, not until something is printed.
    #[cfg(target_os = "android")]
    pub fn open(window: &WebviewWindow, title: String) -> PrintOutcome {
        use std::{sync::mpsc, time::Duration};

        use jni::objects::JValue;

        let (answer, answered) = mpsc::channel();
        let asked = window.with_webview(move |webview| {
            webview.jni_handle().exec(move |env, activity, webview| {
                // See `printPage` in `MainActivity.kt`.
                let is_open = env.new_string(title).and_then(|title| {
                    let values = [JValue::Object(webview), JValue::Object(&title)];
                    let signature = "(Landroid/webkit/WebView;Ljava/lang/String;)Z";
                    env.call_method(activity, "printPage", signature, &values)?
                        .z()
                });
                if is_open.is_err() {
                    // Any later call would fail because of it.
                    drop(env.exception_clear());
                }
                let _ = answer.send(is_open.unwrap_or(false));
            });
        });
        let is_open = asked.is_ok()
            && answered
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or(false);
        if is_open {
            PrintOutcome::Opened
        } else {
            PrintOutcome::NotAvailable
        }
    }
}
