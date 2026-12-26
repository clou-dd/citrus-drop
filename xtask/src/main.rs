//! 개발·배포 작업. `cargo xtask fetch`와 `cargo xtask publish`를 제공합니다.
mod fetch;
mod publish;

use std::path::PathBuf;
use std::process::ExitCode;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root").to_path_buf()
}

fn digest(content: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(content).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        Some("fetch") => fetch::run(&root()),
        Some("publish") => publish::run(&root()),
        _ => Err("사용법: cargo xtask fetch | publish".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("오류: {error}");
            ExitCode::FAILURE
        }
    }
}
