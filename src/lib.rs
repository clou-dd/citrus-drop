//! Citrus Drop: 로컬 파일 변환. 변환 엔진은 화면 없이도 실행하고 테스트할 수 있습니다.
pub mod app;
pub mod convert;
pub mod edit;
pub mod error;
pub mod gesture;
pub mod jobs;
pub mod models;
pub mod options;
pub mod pages;
pub mod pdf;
pub mod platform;
pub mod resources;
pub mod storage;
pub mod wheel;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
