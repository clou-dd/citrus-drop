//! 윈도우 API와 분리하여 테스트할 수 있는 Shift 제스처 상태 기계.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub struct InputState {
    pub primary: bool,
    pub shift: bool,
    pub escape: bool,
    pub position: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Show,
    Hide,
}

/// 마우스를 놓은 뒤 드롭 이벤트가 도착할 시간을 남깁니다.
const RELEASE_DELAY: Duration = Duration::from_millis(300);
const DRAG_DISTANCE: i64 = 8;

#[derive(Default)]
pub struct GestureState {
    previous: InputState,
    start: Option<(i32, i32)>,
    released_at: Option<Instant>,
}

impl GestureState {
    pub fn update(&mut self, state: InputState, visible: bool, enabled: bool, now: Instant) -> Option<Action> {
        if state.primary && !self.previous.primary {
            self.start = state.position;
        }
        let moved = match (state.position, self.start) {
            (Some(a), Some(b)) => {
                let (x, y) = (i64::from(a.0) - i64::from(b.0), i64::from(a.1) - i64::from(b.1));
                x * x + y * y >= DRAG_DISTANCE * DRAG_DISTANCE
            }
            _ => false,
        };
        let shift_pressed = state.shift && !self.previous.shift;
        let mut action = None;
        if visible && (state.escape || !enabled) {
            action = Some(Action::Hide);
        } else if enabled && !visible && state.primary && self.previous.primary && moved && shift_pressed {
            action = Some(Action::Show);
        }
        if visible && !state.primary {
            if now.duration_since(*self.released_at.get_or_insert(now)) >= RELEASE_DELAY {
                action = Some(Action::Hide);
            }
        } else {
            self.released_at = None;
        }
        self.previous = state;
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(primary: bool, shift: bool, escape: bool, x: i32) -> InputState {
        InputState { primary, shift, escape, position: Some((x, 0)) }
    }

    #[test]
    fn requires_drag_then_shift_and_survives_shift_release() {
        let mut gesture = GestureState::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(gesture.update(state(true, false, false, 0), false, true, at(0)), None);
        assert_eq!(gesture.update(state(true, false, false, 20), false, true, at(100)), None);
        assert_eq!(gesture.update(state(true, true, false, 20), false, true, at(200)), Some(Action::Show));
        assert_eq!(gesture.update(state(true, false, false, 20), true, true, at(300)), None);
        assert_eq!(gesture.update(state(false, false, false, 20), true, true, at(400)), None);
        assert_eq!(gesture.update(state(false, false, false, 20), true, true, at(701)), Some(Action::Hide));
    }

    #[test]
    fn ignores_preheld_shift_and_hides_on_escape_or_disable() {
        let mut gesture = GestureState::default();
        let now = Instant::now();
        gesture.update(state(true, true, false, 0), false, true, now);
        assert_eq!(gesture.update(state(true, true, false, 20), false, true, now), None);
        assert_eq!(gesture.update(state(true, true, true, 20), true, true, now), Some(Action::Hide));
        assert_eq!(gesture.update(state(true, true, false, 20), true, false, now), Some(Action::Hide));
    }
}
