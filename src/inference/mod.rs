//! Inference flows: one model call, one typed result.
//!
//! `illumination` reads a capture. It owns a prompt, a response schema, and a raw-preserving parse.
//! It does not own tasks, retries, queues, or persistence.

pub mod illumination;
