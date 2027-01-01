//! Engine Cờ tướng của Dịch Trận: tìm nước bằng CPU, không mạng, không tệp trọng số.
//!
//! Luật lấy hoàn toàn từ `dt-rules`. [`Searcher`] là phần tìm kiếm thuần Rust,
//! [`Engine`] chạy nó trên luồng riêng và nói bằng kiểu của giao ước v1.
// Chỉ `net::wide` và lệnh nạp trước của bảng chuyển vị được phép, mỗi chỗ tự ghi lý do an toàn.
#![deny(unsafe_code)]

mod attack;
pub mod co_up;
mod eval;
pub mod gentle;
pub mod known;
pub mod learn;
mod level;
mod marks;
mod net;
mod path;
pub mod plan;
pub mod puzzle;
mod review;
pub mod scoring;
mod search;
mod service;
pub mod shapes;
mod table;
mod tactics;
mod trap;
pub mod trigram;
mod tune;
mod weave;

pub use eval::{EVAL_VERSION, evaluate};
pub use level::Level;
pub use net::{BadNet, Net};
pub use review::{REVIEW_VERSION, Review, ReviewError, Stages, Tally, review};
pub use search::{
    CancelToken, Finish, Limits, MATE, MAX_PLY, Options, Report, Searcher, mate_distance,
};
pub use service::{Engine, EngineJob, JobError, MODEL, Model};
pub use tune::Tune;
