//! 운영체제 연결부. 전역 Shift 메뉴·트레이·파일 드롭은 Windows에서만 동작합니다.
use std::path::PathBuf;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::*;

pub enum ShellEvent {
    Reveal,
    Quit,
    /// 기본 창 위로 파일을 끌고 들어오거나 나갔습니다.
    WindowDrag(bool),
    WindowDrop(Vec<PathBuf>),
    WheelDrop(Vec<PathBuf>, &'static str),
}

/// 이벤트 루프에서 순서대로 처리합니다. OS 콜백 안에서 화면을 직접 바꾸지 않습니다.
pub type EventHandler = fn(ShellEvent);
