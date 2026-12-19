//! Tauri commands for the local AI spikes: language model (#5, llama.cpp)
//! and German speech recognition (#6, whisper.cpp).
//!
//! Models are downloaded on request into the app data folder. Nothing that
//! is typed or spoken leaves the device.

use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

mod download;
#[cfg(feature = "spike-llm")]
mod llm;
#[cfg(feature = "spike-stt")]
mod stt;

/// Serializes model runs: two at once would only measure contention.
#[derive(Debug, Default)]
pub struct AiState {
    busy: AtomicBool,
}

/// Holds the busy flag until dropped.
struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    fn take(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Ordering::AcqRel) {
            Err("already running".into())
        } else {
            Ok(Self(flag))
        }
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Debug, Serialize)]
pub struct AiInfo {
    llm: bool,
    stt: bool,
    threads: usize,
    rss_mb: Option<u64>,
    models: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct Progress {
    file: String,
    done: u64,
    total: Option<u64>,
    /// Attempt number, from 1.
    attempt: u32,
    /// Seconds until the next attempt while waiting after an error.
    waiting_s: Option<u64>,
    /// The error that caused the wait.
    last_error: Option<String>,
}

/// Result of a language model run.
#[derive(Debug, Serialize, Default)]
pub struct LlmReport {
    pub load_ms: u128,
    pub prompt_tokens: usize,
    pub prompt_per_second: f64,
    pub generated_tokens: usize,
    pub generated_per_second: f64,
    pub rss_mb: Option<u64>,
    pub text: String,
}

/// Result of a speech recognition run.
#[derive(Debug, Serialize, Default)]
pub struct SttReport {
    pub load_ms: u128,
    pub audio_ms: u128,
    pub processing_ms: u128,
    pub real_time_factor: f64,
    pub rss_mb: Option<u64>,
    pub text: String,
    pub word_error_rate: Option<f64>,
    /// CPU threads used.
    pub threads: i32,
    /// Whisper encoder context (1500 = full 30 s window).
    pub audio_ctx: i32,
}

fn models_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("models");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Only plain file names: no folders, no `..`.
fn model_path(app: &AppHandle, file: &str) -> Result<PathBuf, String> {
    let valid = !file.is_empty()
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !file.starts_with('.');
    if !valid {
        return Err(format!("invalid model file name: {file}"));
    }
    Ok(models_dir(app)?.join(file))
}

/// Resident memory of this process in MB, if the platform reports it.
pub fn rss_mb() -> Option<u64> {
    memory_stats::memory_stats().map(|stats| stats.physical_mem as u64 / (1024 * 1024))
}

#[tauri::command]
pub fn ai_spike_info(app: AppHandle) -> Result<AiInfo, String> {
    let mut models: Vec<String> = std::fs::read_dir(models_dir(&app)?)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| !name.ends_with(".part"))
        .collect();
    models.sort();
    Ok(AiInfo {
        llm: cfg!(feature = "spike-llm"),
        stt: cfg!(feature = "spike-stt"),
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        rss_mb: rss_mb(),
        models,
    })
}

/// Downloads `url` to the models folder as `file`, reporting progress.
/// Resumes the `.part` file and retries on rate limits and network errors
/// (see [`download`]).
#[tauri::command]
pub async fn ai_spike_download(app: AppHandle, url: String, file: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("only https downloads".into());
    }
    let target = model_path(&app, &file)?;
    tauri::async_runtime::spawn_blocking(move || {
        let part = target.with_extension("part");
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let emit = |done: u64, total: Option<u64>, attempt, waiting_s, last_error| {
            let _ = app.emit(
                "ai-spike-download",
                Progress {
                    file: file.clone(),
                    done,
                    total,
                    attempt,
                    waiting_s,
                    last_error,
                },
            );
        };
        let mut last_error = String::new();
        for attempt in 1..=download::MAX_ATTEMPTS {
            let offset = std::fs::metadata(&part).map_or(0, |m| m.len());
            emit(offset, None, attempt, None, None);
            match fetch(&agent, &url, &part, offset, |done, total| {
                emit(done, total, attempt, None, None)
            }) {
                Ok(Fetched::Done(done)) => {
                    std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
                    emit(done, Some(done), attempt, None, None);
                    return Ok(());
                }
                Ok(Fetched::Retry(retry_after, error)) => {
                    last_error = error;
                    let wait = download::wait_before_retry(attempt, retry_after.as_deref());
                    if attempt < download::MAX_ATTEMPTS {
                        emit(
                            offset,
                            None,
                            attempt,
                            Some(wait.as_secs()),
                            Some(last_error.clone()),
                        );
                        std::thread::sleep(wait);
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Err(format!(
            "gave up after {} attempts: {last_error}",
            download::MAX_ATTEMPTS
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

enum Fetched {
    /// The `.part` file is complete, with this many bytes.
    Done(u64),
    /// Try again later: the server's `Retry-After`, and what went wrong.
    Retry(Option<String>, String),
}

/// One download attempt, continuing the `.part` file at `offset`.
/// Network errors count as "try again"; file errors and refusals end it.
fn fetch(
    agent: &ureq::Agent,
    url: &str,
    part: &std::path::Path,
    offset: u64,
    progress: impl Fn(u64, Option<u64>),
) -> Result<Fetched, String> {
    let mut request = agent.get(url);
    if offset > 0 {
        request = request.header("Range", format!("bytes={offset}-"));
    }
    let response = match request.call() {
        Ok(response) => response,
        Err(e) => return Ok(Fetched::Retry(None, e.to_string())),
    };
    let status = response.status().as_u16();
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let length: Option<u64> = header("content-length").and_then(|v| v.parse().ok());
    let (mut done, total, mut out) = match download::outcome(status) {
        download::Outcome::Complete => return Ok(Fetched::Done(offset)),
        download::Outcome::Retry => {
            return Ok(Fetched::Retry(
                header("retry-after"),
                format!("HTTP status {status}"),
            ));
        }
        download::Outcome::Fail => return Err(format!("HTTP status {status}")),
        download::Outcome::Restart => {
            let out = std::fs::File::create(part).map_err(|e| e.to_string())?;
            (0, length, out)
        }
        download::Outcome::Append => {
            let total = header("content-range")
                .as_deref()
                .and_then(download::total_from_content_range)
                .or(length.map(|l| l + offset));
            let out = std::fs::OpenOptions::new()
                .append(true)
                .open(part)
                .map_err(|e| e.to_string())?;
            (offset, total, out)
        }
    };
    let mut reader = response
        .into_body()
        .into_with_config()
        .limit(u64::MAX)
        .reader();
    let mut buffer = vec![0u8; 1 << 20];
    let mut last = Instant::now();
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(n) => n,
            Err(e) => {
                out.flush().map_err(|e| e.to_string())?;
                return Ok(Fetched::Retry(None, e.to_string()));
            }
        };
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if last.elapsed().as_millis() > 250 {
            last = Instant::now();
            progress(done, total);
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    if total.is_some_and(|total| done < total) {
        return Ok(Fetched::Retry(None, format!("stopped at {done} bytes")));
    }
    Ok(Fetched::Done(done))
}

/// Runs the language model: reads `prompt`, generates up to `max_tokens`.
#[tauri::command]
pub async fn ai_spike_llm(
    app: AppHandle,
    state: State<'_, AiState>,
    file: String,
    prompt: String,
    max_tokens: usize,
    threads: Option<i32>,
) -> Result<LlmReport, String> {
    let path = model_path(&app, &file)?;
    let _busy = Busy::take(&state.busy)?;
    #[cfg(feature = "spike-llm")]
    {
        tauri::async_runtime::spawn_blocking(move || llm::run(&path, &prompt, max_tokens, threads))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(not(feature = "spike-llm"))]
    {
        let _ = (path, prompt, max_tokens, threads);
        Err("this build has no language model (feature spike-llm)".into())
    }
}

/// Transcribes 16 kHz mono audio with Whisper and compares it with `reference`.
#[tauri::command]
pub async fn ai_spike_stt(
    app: AppHandle,
    state: State<'_, AiState>,
    file: String,
    samples: Vec<f32>,
    reference: Option<String>,
    threads: Option<i32>,
    fit_window: Option<bool>,
) -> Result<SttReport, String> {
    let fit_window = fit_window.unwrap_or(true);
    let path = model_path(&app, &file)?;
    let _busy = Busy::take(&state.busy)?;
    #[cfg(feature = "spike-stt")]
    {
        tauri::async_runtime::spawn_blocking(move || {
            stt::run(&path, &samples, reference.as_deref(), threads, fit_window)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(feature = "spike-stt"))]
    {
        let _ = (path, samples, reference, threads, fit_window);
        Err("this build has no speech recognition (feature spike-stt)".into())
    }
}
