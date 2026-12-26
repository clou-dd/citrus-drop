#![cfg_attr(not(test), windows_subsystem = "windows")]
//! 실행 진입점. 콘솔이 없는 실행에서도 시작 오류를 확인할 수 있습니다.
use std::fs::{self, File, TryLockError};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use citrus_drop::app::Controller;
use citrus_drop::options::Options;
use citrus_drop::storage::{Settings, config_directory};
use citrus_drop::{VERSION, convert, pdf, platform, resources, wheel::Wheel};
use slint::ComponentHandle;

type AnyResult = Result<(), Box<dyn std::error::Error>>;

fn log_error(details: &str) -> String {
    let path = config_directory().join("startup-error.log");
    let content = format!("{} v{VERSION}\n{details}\n", chrono::Local::now().to_rfc3339());
    match fs::create_dir_all(config_directory()).and_then(|()| fs::write(&path, content)) {
        Ok(()) => format!("{details}\n\n오류 기록: {}", path.display()),
        Err(_) => details.to_owned(),
    }
}

/// 배포한 실행 파일 하나로 폰트·PDF 엔진·창·원형 메뉴가 준비되는지 확인합니다.
fn check(controller: &Controller) -> AnyResult {
    let folder = tempfile::Builder::new().prefix("CitrusDropSmoke_").tempdir()?;
    let (options, cancel) = (Options::default(), AtomicBool::new(false));
    let source = folder.path().join("검사 이미지.png");
    image::RgbImage::from_pixel(32, 24, image::Rgb([255, 165, 0])).save(&source)?;
    let document = pdf::images_to_pdf(&[source], &options, &cancel, &|_, _| {})?;
    let pages = pdf::convert_pdf(&document, "pdf_png", &options, &cancel, &|_, _| {})?;
    let page = convert::load_image(&pages.join("page-1.png"))?;
    if page.width() <= page.height() {
        return Err("PDF 페이지 방향이 올바르지 않습니다.".into());
    }
    if Wheel::default().render(1.5).width() != 570 {
        return Err("원형 메뉴를 그리지 못했습니다.".into());
    }
    resources::save_licenses()?;
    #[cfg(windows)]
    {
        controller.shell().attach(controller.window.window());
        if !controller.shell().attached() {
            return Err("파일 드롭을 연결하지 못했습니다.".into());
        }
    }
    if !controller.window.window().is_visible() {
        return Err("기본 창이 표시되지 않았습니다.".into());
    }
    Ok(())
}

fn run(smoke_test: bool) -> AnyResult {
    fs::create_dir_all(config_directory())?;
    let lock = File::create(config_directory().join("app.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            platform::activate_running_instance();
            return Ok(());
        }
        Err(TryLockError::Error(error)) => return Err(error.into()),
    }
    let controller = Controller::new(Settings::load(config_directory()), true)?;
    controller.window.show()?;
    let outcome = std::rc::Rc::new(std::cell::RefCell::new(Ok(())));
    if smoke_test {
        let (controller, outcome) = (controller.clone(), outcome.clone());
        slint::Timer::single_shot(std::time::Duration::from_millis(500), move || {
            *outcome.borrow_mut() = check(&controller).map_err(|error| error.to_string());
            let _ = slint::quit_event_loop();
        });
    }
    slint::run_event_loop_until_quit()?;
    drop(controller);
    Controller::dispose();
    let result = outcome.replace(Ok(()));
    Ok(result?)
}

fn main() -> ExitCode {
    let smoke_test = std::env::args().any(|argument| argument == "--smoke-test");
    std::panic::set_hook(Box::new(|details| {
        eprintln!("{details}");
        log_error(&details.to_string());
    }));
    match std::panic::catch_unwind(|| run(smoke_test).map_err(|error| error.to_string())) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(details)) => {
            let message = log_error(&details);
            eprintln!("{message}");
            if !smoke_test {
                platform::show_error(&format!("Citrus Drop을 시작하지 못했습니다.\n\n{message}"));
            }
            ExitCode::FAILURE
        }
        Err(_) => {
            if !smoke_test {
                platform::show_error("예상하지 못한 오류로 종료했습니다. startup-error.log를 확인해 주세요.");
            }
            ExitCode::FAILURE
        }
    }
}
