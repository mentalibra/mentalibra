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
#[tauri::command]
pub async fn ai_spike_download(app: AppHandle, url: String, file: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("only https downloads".into());
    }
    let target = model_path(&app, &file)?;
    tauri::async_runtime::spawn_blocking(move || {
        let part = target.with_extension("part");
        let response = ureq::get(&url).call().map_err(|e| e.to_string())?;
        let total = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok()?.parse().ok());
        let mut reader = response
            .into_body()
            .into_with_config()
            .limit(u64::MAX)
            .reader();
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut buffer = vec![0u8; 1 << 20];
        let mut done = 0u64;
        let mut last = Instant::now();
        loop {
            let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            if last.elapsed().as_millis() > 250 {
                last = Instant::now();
                let _ = app.emit(
                    "ai-spike-download",
                    Progress {
                        file: file.clone(),
                        done,
                        total,
                    },
                );
            }
        }
        out.flush().map_err(|e| e.to_string())?;
        std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
        let _ = app.emit(
            "ai-spike-download",
            Progress {
                file,
                done,
                total: Some(done),
            },
        );
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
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
) -> Result<SttReport, String> {
    let path = model_path(&app, &file)?;
    let _busy = Busy::take(&state.busy)?;
    #[cfg(feature = "spike-stt")]
    {
        tauri::async_runtime::spawn_blocking(move || {
            stt::run(&path, &samples, reference.as_deref(), threads)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(feature = "spike-stt"))]
    {
        let _ = (path, samples, reference, threads);
        Err("this build has no speech recognition (feature spike-stt)".into())
    }
}
