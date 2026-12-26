//! 실제 화면 컴포넌트를 테스트 백엔드에서 조작합니다. Slint는 한 스레드에서만 실행할 수 있어 함수 하나로 묶습니다.
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use citrus_drop::app::Controller;
use citrus_drop::app::ui::State;
use citrus_drop::storage::Settings;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::{ComponentHandle, Model};

fn find(controller: &Controller, label: &str) -> Option<ElementHandle> {
    ElementHandle::find_by_accessible_label(&controller.window, label).next()
}

fn press(controller: &Controller, label: &str) {
    let element = find(controller, label).unwrap_or_else(|| panic!("'{label}' 요소가 없습니다"));
    assert_ne!(element.accessible_enabled(), Some(false), "'{label}'이 비활성 상태입니다");
    element.invoke_accessible_default_action();
}

fn enabled(controller: &Controller, label: &str) -> bool {
    find(controller, label).is_some_and(|element| element.accessible_enabled() != Some(false))
}

/// 이벤트 루프를 돌리며 조건이 참이 될 때까지 기다립니다.
fn wait(condition: impl Fn() -> bool + 'static) {
    let start = Instant::now();
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(5), move || {
        if condition() || start.elapsed() > Duration::from_secs(20) {
            slint::quit_event_loop().unwrap();
        }
    });
    slint::run_event_loop_until_quit().unwrap();
}

fn wait_idle(controller: &Rc<Controller>) {
    let watched = controller.clone();
    wait(move || !watched.is_busy());
    assert!(!controller.is_busy(), "작업이 끝나지 않았습니다");
}

#[test]
fn window_behaviour() {
    i_slint_backend_testing::init_integration_test_with_system_time();
    let folder = tempfile::tempdir().unwrap();
    let files: Vec<PathBuf> = ["첫째.png", "둘째.png"]
        .iter()
        .map(|name| {
            let path = folder.path().join(name);
            image::RgbImage::from_pixel(30, 20, image::Rgb([200, 80, 20])).save(&path).unwrap();
            path
        })
        .collect();
    let controller = Controller::new(Settings::load(folder.path().join("settings")), false).unwrap();
    // 테스트 도구는 스크롤로 가려진 요소를 찾지 않으므로 전체가 보이는 크기를 사용합니다.
    controller.window.window().set_size(slint::LogicalSize::new(760.0, 1400.0));
    controller.window.show().unwrap();
    let state = controller.window.global::<State>();

    // 파일이 없으면 놓을 곳을 안내하고 실행할 수 없습니다.
    assert!(!enabled(&controller, "변환 실행") && find(&controller, "출력 형식").is_none());

    // 파일을 추가하면 형식을 고를 수 있고, 중복과 폴더는 제외합니다.
    controller.add_files(files.clone());
    controller.add_files(vec![files[0].clone(), folder.path().into()]);
    assert_eq!(controller.files(), files);
    assert!(state.get_status().contains("새로 추가할 파일이 없습니다"));
    assert!(enabled(&controller, "변환 실행"));

    // 순서를 바꿔도 고른 형식은 유지합니다.
    press(&controller, "PDF 만들기");
    assert_eq!(controller.selected_operation(), Some("pdf"));
    assert!(!enabled(&controller, "위로"));
    press(&controller, "둘째.png");
    assert_eq!(state.get_selected_file(), 1);
    assert!(enabled(&controller, "위로") && !enabled(&controller, "아래로"));
    press(&controller, "위로");
    assert_eq!(controller.files(), [files[1].clone(), files[0].clone()]);
    assert_eq!((state.get_selected_file(), controller.selected_operation()), (0, Some("pdf")));
    let chips = ElementQuery::from_root(&controller.window)
        .match_descendants()
        .match_accessible_role(AccessibleRole::RadioButton)
        .find_all();
    let checked = chips.iter().filter(|chip| chip.accessible_checked() == Some(true));
    assert!(checked.clone().count() > 0 && checked.into_iter().all(|chip| chip.accessible_label().unwrap() == "PDF 만들기"));

    // 작업 스레드에서 변환하고 결과를 기록합니다. 실행 중에는 다른 작업을 받지 않습니다.
    press(&controller, "변환 실행");
    assert!(controller.is_busy() && !enabled(&controller, "변환 중") && enabled(&controller, "취소"));
    controller.execute(files.clone(), "zip");
    assert!(state.get_status().contains("다른 작업이 진행 중"));
    wait_idle(&controller);
    assert_eq!(state.get_status(), "완료: 1건 성공, 0건 실패");
    let history = state.get_history();
    assert_eq!(history.row_count(), 1);
    assert!(history.row_data(0).unwrap().message.ends_with(".pdf"));

    // 실패는 이유와 함께 기록합니다.
    let broken = folder.path().join("broken.png");
    std::fs::write(&broken, "x").unwrap();
    controller.execute(vec![broken], "jpg");
    wait_idle(&controller);
    let entry = history.row_data(0).unwrap();
    assert!(entry.failed && entry.message.contains("이미지를 읽을 수 없습니다"));

    // 설정은 바로 저장하고 안내와 결과 위치에 반영합니다.
    press(&controller, "JPG");
    assert!(state.get_operation_hint().contains("품질 90") && state.get_operation_hint().contains("원본과 같은 폴더"));
    press(&controller, "설정");
    press(&controller, "작은 용량 60");
    press(&controller, "300 DPI");
    let results = folder.path().join("결과");
    std::fs::create_dir(&results).unwrap();
    controller.change_options(|options| options.folder = Some(results.clone()));
    assert!(state.get_operation_hint().contains("품질 60") && state.get_operation_hint().contains("결과"));
    let saved = Settings::load(folder.path().join("settings")).options();
    assert_eq!((saved.quality, saved.dpi, saved.folder), (60, 300, Some(results.clone())));
    press(&controller, "닫기");
    controller.execute(files.clone(), "jpg");
    wait_idle(&controller);
    assert_eq!(std::fs::read_dir(&results).unwrap().count(), 2);
    press(&controller, "설정");
    press(&controller, "원본 폴더에 저장");
    assert!(state.get_output_folder().is_empty());
    press(&controller, "닫기");
    assert!(!state.get_settings_open());

    // 앱 정보에는 버전과 고지가 있습니다.
    press(&controller, "앱 정보");
    assert!(find(&controller, &format!("Citrus Drop {}", citrus_drop::VERSION)).is_some());
    assert!(state.get_notices().contains("MIT License") && state.get_notices().contains("SIL OPEN FONT LICENSE"));
    press(&controller, "닫기");
    assert!(!state.get_about_open());

    // 작업 중 종료는 먼저 확인합니다. 계속을 고르면 작업을 유지합니다.
    controller.execute(files.clone(), "pdf");
    press(&controller, "프로그램 종료");
    assert!(state.get_quit_open());
    press(&controller, "계속 작업");
    assert!(!state.get_quit_open() && !state.get_cancelling());
    wait_idle(&controller);
    assert!(state.get_status().contains("1건 성공"));

    // 확인 창이 열린 동안 작업이 끝나도 종료할 수 있습니다.
    controller.execute(files.clone(), "pdf");
    press(&controller, "프로그램 종료");
    wait_idle(&controller);
    press(&controller, "취소하고 종료");
    slint::run_event_loop_until_quit().unwrap();

    // 기록은 최근 100개만 유지합니다.
    for index in 0..120 {
        controller.add_history(&index.to_string(), false);
    }
    assert_eq!((history.row_count(), history.row_data(0).unwrap().message.as_str()), (100, "119"));

    press(&controller, "비우기");
    assert!(controller.files().is_empty() && !enabled(&controller, "변환 실행"));
    drop(controller);
    Controller::dispose();
}
