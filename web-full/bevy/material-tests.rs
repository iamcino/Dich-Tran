//! Fast pure-material contract; no GUI/GPU, no native Bevy dependencies.
#[allow(dead_code)]
#[path = "src/heritage_porcelain.rs"]
mod heritage_porcelain;
#[allow(dead_code)]
#[path = "src/materials.rs"]
mod materials;

// Pure scheduling contract, independent of any actual GPU device.
#[path = "src/resize_reactor.rs"]
mod resize_reactor;
