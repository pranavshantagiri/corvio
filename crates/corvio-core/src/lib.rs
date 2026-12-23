//! Corvio core: audio engine, DSP and learning logic (no UI).
//!
//! Everything here is deterministic signal processing and plain algorithms;
//! no machine-learning models are used.
pub mod audio;
pub mod dsp;
pub mod learn;
pub mod library;
pub mod lyrics;
pub mod par;
pub mod playlist;
pub mod practice;
pub mod queue;
pub mod store;
