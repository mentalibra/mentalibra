//! Mentalibra: pluggable local language models and speech recognition.
//!
//! This crate holds the engine-independent parts: measuring speech
//! recognition quality ([`wer`]), throughput figures ([`throughput`]) and the
//! German test sentences of the M0 spikes ([`sentences`]). The engines
//! themselves (llama.cpp, whisper.cpp) are wired up in the app, see
//! `docs/spikes/local-ai.md`.

pub mod sentences;
pub mod throughput;
pub mod wer;
