//! Windows가 아닌 환경에서 화면과 변환을 개발·테스트하기 위한 최소 구현.
use std::path::Path;
use std::process::Command;

use super::EventHandler;

pub struct Shell;

impl Shell {
    pub const GESTURE_SUPPORTED: bool = false;

    pub fn new(_tray: bool, _handler: EventHandler) -> Result<Self, String> {
        Ok(Self)
    }
    pub fn tray_available(&self) -> bool {
        false
    }
    pub fn attach(&self, _window: &slint::Window) {}
    pub fn bring_to_front(&self, _window: &slint::Window) {}
    pub fn poll(&self, _enabled: bool, _has_ffmpeg: bool) {}
    pub fn notify(&self, _message: &str) {}
}

pub fn activate_running_instance() {
    eprintln!("Citrus Drop이 이미 실행 중입니다.");
}

pub fn show_error(message: &str) {
    eprintln!("{message}");
}

pub fn open_file(path: &Path) -> Result<(), String> {
    Command::new("xdg-open").arg(path).spawn().map(drop).map_err(|error| error.to_string())
}

pub fn work_area_height() -> Option<f32> {
    None
}

pub fn reduce_motion() -> bool {
    false
}

pub fn show_in_folder(path: &Path) -> Result<(), String> {
    open_file(path.parent().unwrap_or(path))
}
