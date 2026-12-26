//! 실제 화면 컴포넌트를 테스트 백엔드에서 조작합니다. Slint는 한 스레드에서만 실행할 수 있어 함수 하나로 묶습니다.
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use citrus_drop::app::Controller;
use citrus_drop::app::ui::{Crop, Editor, State};
use citrus_drop::storage::Settings;
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::{Key, PointerEventButton, WindowEvent};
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

/// 키를 누르고, 이어지는 화면 변화가 끝날 때까지 기다립니다.
fn keys(controller: &Controller, keys: &[Key]) {
    for key in keys {
        let text = slint::SharedString::from(*key);
        controller.window.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        controller.window.window().dispatch_event(WindowEvent::KeyReleased { text });
        settle();
    }
}

fn settle() {
    let start = Instant::now();
    wait(move || start.elapsed() > Duration::from_millis(30));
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
    controller.window.window().set_size(slint::LogicalSize::new(960.0, 1000.0));
    controller.window.show().unwrap();
    let state = controller.window.global::<State>();

    // 파일이 없으면 가운데 단추로 파일을 추가하고, 고를 형식은 없습니다.
    assert!(!enabled(&controller, "변환 실행") && find(&controller, "PNG").is_none() && enabled(&controller, "파일 추가"));

    // 파일을 추가하면 형식을 고를 수 있고, 중복과 폴더는 제외합니다.
    controller.add_files(files.clone());
    controller.add_files(vec![files[0].clone(), folder.path().into()]);
    assert_eq!(controller.files(), files);
    assert!(state.get_status().contains("새로 추가할 파일이 없습니다"));
    assert!(enabled(&controller, "변환 실행"));

    // 감귤 조각을 누르거나, 탭으로 옮겨 가 화살표로 형식을 고릅니다.
    let jpg = find(&controller, "JPG").unwrap();
    let (origin, size) = (jpg.absolute_position(), jpg.size());
    let position = slint::LogicalPosition::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
    let button = PointerEventButton::Left;
    controller.window.window().dispatch_event(WindowEvent::PointerMoved { position });
    controller.window.window().dispatch_event(WindowEvent::PointerPressed { position, button });
    controller.window.window().dispatch_event(WindowEvent::PointerReleased { position, button });
    assert_eq!(controller.selected_operation(), Some("jpg"));
    let turned = (0..20).any(|_| {
        keys(&controller, &[Key::Tab, Key::RightArrow]);
        controller.selected_operation() == Some("bmp")
    });
    assert!(turned && controller.files() == files);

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
    assert_eq!(history.row_data(0).unwrap().path, history.row_data(0).unwrap().message);
    assert!(enabled(&controller, "폴더 열기"));

    // 실패는 이유와 함께 기록합니다.
    let broken = folder.path().join("broken.png");
    std::fs::write(&broken, "x").unwrap();
    controller.execute(vec![broken], "jpg");
    wait_idle(&controller);
    let entry = history.row_data(0).unwrap();
    assert!(entry.failed && entry.path.is_empty() && entry.message.contains("이미지를 읽을 수 없습니다"));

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

    // 탭은 열린 창 안에서만 돌고, 닫으면 창을 연 버튼으로 돌아갑니다.
    settle();
    press(&controller, "설정");
    settle();
    let saved_quality = || Settings::load(folder.path().join("settings")).options().quality;
    let quality = saved_quality();
    keys(&controller, &[Key::Tab, Key::RightArrow]);
    assert_ne!(saved_quality(), quality);
    keys(&controller, &[Key::LeftArrow, Key::Backtab, Key::Return]);
    assert!(saved_quality() == quality && !state.get_settings_open());
    keys(&controller, &[Key::Return]);
    assert!(state.get_settings_open());
    keys(&controller, &[Key::Escape]);
    assert!(!state.get_settings_open());

    // 편집은 적용을 눌러야 목록과 결과에 반영합니다. (원본 30×20)
    let editor = controller.window.global::<Editor>();
    let open = |label: &str| {
        press(&controller, label);
        press(&controller, "이미지 편집");
        let window = controller.window.as_weak();
        wait(move || !window.unwrap().global::<Editor>().get_loading());
        assert!(editor.get_open());
    };
    open("첫째.png");
    assert_eq!(editor.get_result(), "결과 30 × 20px");
    press(&controller, "오른쪽으로 회전");
    assert_eq!(editor.get_result(), "결과 20 × 30px");
    press(&controller, "1:1");
    assert_eq!(editor.get_result(), "결과 20 × 20px");
    press(&controller, "편집 취소");
    assert!(!editor.get_open() && state.get_files().iter().all(|file| file.edits.is_empty()));
    open("첫째.png");
    assert_eq!((editor.get_result().as_str(), editor.get_aspect()), ("결과 30 × 20px", 0));
    editor.set_crop(Crop { left: 0.0, top: 0.5, right: 1.0, bottom: 1.0 });
    editor.invoke_crop_changed();
    assert_eq!((editor.get_result().as_str(), editor.get_aspect()), ("결과 30 × 10px", -1));
    // 모서리와 안쪽을 마우스로 끌어 영역을 바꿉니다. 이미지 밖으로는 나가지 않습니다.
    press(&controller, "처음으로");
    let picture = ElementQuery::from_root(&controller.window)
        .match_descendants()
        .match_accessible_role(AccessibleRole::Image)
        .find_all()
        .into_iter()
        .find(|element| element.accessible_label().is_some_and(|label| label == "첫째.png"))
        .unwrap();
    let (origin, size) = (picture.absolute_position(), picture.size());
    let drag = |from: (f32, f32), to: (f32, f32)| {
        let at = |(x, y): (f32, f32)| slint::LogicalPosition::new(origin.x + size.width * x, origin.y + size.height * y);
        let (window, button) = (controller.window.window(), PointerEventButton::Left);
        window.dispatch_event(WindowEvent::PointerMoved { position: at(from) });
        window.dispatch_event(WindowEvent::PointerPressed { position: at(from), button });
        window.dispatch_event(WindowEvent::PointerMoved { position: at(to) });
        window.dispatch_event(WindowEvent::PointerReleased { position: at(to), button });
    };
    drag((1.0, 1.0), (0.5, 0.5));
    assert_eq!((editor.get_result().as_str(), editor.get_aspect()), ("결과 15 × 10px", -1));
    drag((0.25, 0.25), (2.0, 0.25));
    let crop = editor.get_crop();
    assert!((crop.left - 0.5).abs() < 0.01 && (crop.right - 1.0).abs() < 0.01 && crop.top.abs() < 0.01, "{crop:?}");
    editor.set_crop(Crop { left: 0.0, top: 0.5, right: 1.0, bottom: 1.0 });
    editor.invoke_crop_changed();
    // 자를 영역은 키보드로도 옮기고 크기를 바꿉니다.
    settle();
    keys(&controller, &[Key::Tab, Key::Tab, Key::Tab, Key::UpArrow]);
    let crop = editor.get_crop();
    assert!((crop.top - 0.49).abs() < 0.001 && (crop.bottom - 0.99).abs() < 0.001, "{crop:?}");
    let shift = slint::SharedString::from(Key::Shift);
    controller.window.window().dispatch_event(WindowEvent::KeyPressed { text: shift.clone() });
    keys(&controller, &[Key::LeftArrow]);
    controller.window.window().dispatch_event(WindowEvent::KeyReleased { text: shift });
    assert!((editor.get_crop().right - 0.99).abs() < 0.001);
    editor.set_crop(Crop { left: 0.0, top: 0.5, right: 1.0, bottom: 1.0 });
    editor.invoke_crop_changed();
    let field = find(&controller, "긴 변의 길이 직접 입력").unwrap();
    field.set_accessible_value("abc");
    assert!(!enabled(&controller, "편집 적용") && editor.get_result().contains("숫자로 입력"));
    field.set_accessible_value("15");
    assert_eq!(editor.get_result(), "결과 15 × 5px");
    press(&controller, "모든 이미지에 적용");
    assert!(state.get_files().iter().all(|file| file.edits == "자르기, 15px"));
    press(&controller, "PNG");
    press(&controller, "변환 실행");
    wait_idle(&controller);
    let output = PathBuf::from(history.row_data(0).unwrap().message.as_str());
    assert_eq!(image::image_dimensions(output).unwrap(), (15, 5));
    // 다시 열면 이어서 편집하고, 처음으로 돌리면 표시도 지웁니다.
    open("첫째.png");
    assert_eq!((editor.get_result().as_str(), editor.get_edge_text().as_str()), ("결과 15 × 5px", "15"));
    press(&controller, "처음으로");
    press(&controller, "편집 적용");
    let files_state = state.get_files();
    let edited = files_state.iter().filter(|file| !file.edits.is_empty()).map(|file| file.name).collect::<Vec<_>>();
    assert_eq!(edited, ["둘째.png"]);

    // 비운 목록은 편집까지 되돌리고, 새 파일을 추가하면 더 되돌리지 않습니다.
    press(&controller, "비우기");
    assert!(controller.files().is_empty() && enabled(&controller, "비운 목록 되돌리기"));
    press(&controller, "비운 목록 되돌리기");
    assert!(controller.files().len() == 2 && !state.get_can_undo());
    assert_eq!(state.get_files().iter().filter(|file| !file.edits.is_empty()).count(), 1);
    press(&controller, "첫째.png");
    press(&controller, "빼기");
    assert_eq!(controller.files(), [files[1].clone()]);
    press(&controller, "비우기");
    controller.add_files(vec![files[1].clone(), files[0].clone()]);
    assert!(!state.get_can_undo());

    // 앱 정보에는 버전과 고지가 있습니다.
    press(&controller, "앱 정보");
    assert!(find(&controller, &format!("Citrus Drop {}", citrus_drop::VERSION)).is_some());
    assert!(state.get_notices().contains("MIT License") && state.get_notices().contains("SIL OPEN FONT LICENSE"));
    press(&controller, "닫기");
    assert!(!state.get_about_open());

    // 이름이 같은 다른 이미지를 이어서 열어도 마지막에 연 이미지를 편집합니다.
    let other = folder.path().join("다른 폴더");
    std::fs::create_dir(&other).unwrap();
    image::RgbImage::new(1500, 900).save(other.join("첫째.png")).unwrap();
    press(&controller, "비우기");
    controller.add_files(vec![other.join("첫째.png"), files[0].clone()]);
    editor.invoke_show(0);
    press(&controller, "편집 취소");
    editor.invoke_show(1);
    let window = controller.window.as_weak();
    wait(move || !window.unwrap().global::<Editor>().get_loading());
    assert_eq!(editor.get_result(), "결과 30 × 20px");
    press(&controller, "편집 취소");

    // PDF에서는 페이지 범위를 받고, 잘못 입력하면 실행하지 않습니다.
    press(&controller, "비우기");
    assert!(!state.get_pages_visible());
    let document = |index: usize| {
        controller.execute(files.clone(), "pdf");
        wait_idle(&controller);
        let output = PathBuf::from(history.row_data(0).unwrap().message.as_str());
        let path = folder.path().join(format!("문서{index}.pdf"));
        std::fs::rename(output, &path).unwrap();
        path
    };
    controller.add_files(vec![document(1), document(2)]);
    assert!(find(&controller, "이미지 편집").is_some() && !enabled(&controller, "이미지 편집"));
    press(&controller, "PDF 분할");
    let field = find(&controller, "페이지 범위").unwrap();
    field.set_accessible_value("2-1");
    press(&controller, "변환 실행");
    assert!(!controller.is_busy() && state.get_pages_error().contains("이해할 수 없습니다"));
    field.set_accessible_value("1-2");
    assert!(state.get_pages_error().is_empty());
    press(&controller, "변환 실행");
    wait_idle(&controller);
    assert_eq!(state.get_status(), "완료: 2건 성공, 0건 실패");
    assert!(folder.path().join("문서2_split/page-1-2.pdf").is_file());
    press(&controller, "PDF 합치기");
    assert!(find(&controller, "페이지 범위").is_none());
    press(&controller, "변환 실행");
    wait_idle(&controller);
    assert!(history.row_data(0).unwrap().message.contains("Citrus_merged_"));
    press(&controller, "비우기");
    assert!(state.get_pages().is_empty());
    controller.add_files(files.clone());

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
