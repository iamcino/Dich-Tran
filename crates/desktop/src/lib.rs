//! Reusable desktop presentation adapters. The playable M1 executable continues
//! using v1; future cờ úp integration consumes the projected v2 adapter here.
#![forbid(unsafe_code)]

pub mod co_up_accessibility;

pub mod co_up_model;

// Read-only M3 result projections, no playable mode enabled.
pub mod m3_presentation;

// Read-only job lifecycle; actual Host integration remains capability gated.
pub mod m3_analysis_session;

// B2 real Host adapter; only explicit Study actions expose replay.
pub mod m3_puzzle_session;
