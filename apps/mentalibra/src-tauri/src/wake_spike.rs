//! Sends a content-free wake signal to a UnifiedPush endpoint (spike #4).

use std::time::Instant;

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Sent {
    status: u16,
    duration_ms: u128,
}

/// POSTs an empty body to `endpoint`. The phone's distributor (for example
/// ntfy) forwards it to the app. No household data is sent.
#[tauri::command]
pub async fn wake_spike_send(endpoint: String) -> Result<Sent, String> {
    let endpoint = endpoint.trim().to_owned();
    if !endpoint.starts_with("https://") {
        return Err("the endpoint must be an https URL".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let response = ureq::post(&endpoint)
            // Drop the signal if the phone stays offline for a day.
            .header("TTL", "86400")
            .send_empty()
            .map_err(|e| e.to_string())?;
        Ok(Sent {
            status: response.status().as_u16(),
            duration_ms: started.elapsed().as_millis(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
