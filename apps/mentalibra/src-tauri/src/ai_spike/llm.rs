//! llama.cpp benchmark run (issue #5).

use std::{num::NonZeroU32, path::Path, time::Instant};

use llama_cpp_2::{
    context::params::LlamaContextParams,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{LlamaModel, params::LlamaModelParams},
    sampling::LlamaSampler,
};
use mentalibra_ai::throughput::per_second;

use super::{LlmReport, rss_mb};

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn run(
    path: &Path,
    prompt: &str,
    max_tokens: usize,
    threads: Option<i32>,
) -> Result<LlmReport, String> {
    // The backend can only be initialised once per process.
    static BACKEND: std::sync::OnceLock<LlamaBackend> = std::sync::OnceLock::new();
    let backend = match BACKEND.get() {
        Some(backend) => backend,
        None => {
            let backend = LlamaBackend::init().map_err(err)?;
            BACKEND.get_or_init(|| backend)
        }
    };

    let started = Instant::now();
    let model =
        LlamaModel::load_from_file(backend, path, &LlamaModelParams::default()).map_err(err)?;
    let load_ms = started.elapsed().as_millis();

    let tokens = model.vocab().tokenize(prompt.as_bytes(), true, true);
    let max_tokens = max_tokens.clamp(1, 512);
    let n_ctx = (tokens.len() + max_tokens + 8) as u32;
    let mut params = LlamaContextParams::default().with_n_ctx(NonZeroU32::new(n_ctx));
    if let Some(threads) = threads {
        params = params.with_n_threads(threads).with_n_threads_batch(threads);
    }
    let mut ctx = model.new_context(backend, params).map_err(err)?;

    // Prompt processing.
    let mut batch = LlamaBatch::new(tokens.len().max(1), 1);
    let last = tokens.len() as i32 - 1;
    for (i, token) in (0_i32..).zip(tokens.iter().copied()) {
        batch.add(token, i, &[0], i == last).map_err(err)?;
    }
    let prompt_started = Instant::now();
    ctx.decode(&mut batch).map_err(err)?;
    let prompt_time = prompt_started.elapsed();

    // Generation, greedy so runs are comparable.
    let mut sampler = LlamaSampler::greedy();
    let mut position = tokens.len() as i32;
    let mut bytes = Vec::new();
    let mut generated = 0;
    let generation_started = Instant::now();
    while generated < max_tokens {
        let token = sampler.sample(&ctx, batch.n_tokens() - 1);
        sampler.accept(token);
        if model.vocab().is_eog(token) {
            break;
        }
        bytes.extend(model.vocab().token_to_piece(token, false, None));
        generated += 1;
        batch.clear();
        batch.add(token, position, &[0], true).map_err(err)?;
        position += 1;
        ctx.decode(&mut batch).map_err(err)?;
    }
    let generation_time = generation_started.elapsed();

    Ok(LlmReport {
        load_ms,
        prompt_tokens: tokens.len(),
        prompt_per_second: per_second(tokens.len(), prompt_time),
        generated_tokens: generated,
        generated_per_second: per_second(generated, generation_time),
        rss_mb: rss_mb(),
        text: String::from_utf8_lossy(&bytes).into_owned(),
    })
}
