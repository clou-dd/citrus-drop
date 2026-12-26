//! 실제 화면과 변환 결과를 README용으로 캡처합니다.
//!
//! `cargo run --example screenshots` (화면이 없는 Linux에서는 `xvfb-run -a`를 앞에 붙이세요)
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use citrus_drop::app::Controller;
use citrus_drop::app::ui::{Editor, Logic, Palette, State};
use citrus_drop::models::available_operations;
use citrus_drop::storage::Settings;
use citrus_drop::wheel::{CENTER, Wheel};
use slint::language::ColorScheme;
use slint::{ComponentHandle, PhysicalSize, Timer};

fn output(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/screenshots");
    std::fs::create_dir_all(&folder).expect("docs/screenshots");
    folder.join(name)
}

fn capture(controller: &Controller, name: &str) {
    let image = controller.window.window().take_snapshot().expect("snapshot");
    image::save_buffer(output(name), image.as_bytes(), image.width(), image.height(), image::ExtendedColorType::Rgba8)
        .expect("save");
}

fn wheel(files: Vec<PathBuf>) {
    let operations = available_operations(&files, false);
    let index = operations.iter().position(|item| item.id == "pdf").expect("pdf");
    let angle = index as f32 / operations.len() as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let mut wheel = Wheel { files, operations, entered: true, hover: None };
    wheel.point_at(CENTER + 121.0 * angle.cos(), CENTER + 121.0 * angle.sin());
    wheel.render(2.0).save_png(output("radial-menu.png")).expect("save");
}

/// 바다 위로 해가 지는 예시 이미지.
fn landscape() -> image::RgbImage {
    const SIZE: (u32, u32) = (1600, 1000);
    let mix = |from: [f32; 3], to: [f32; 3], amount: f32| {
        [0, 1, 2].map(|channel| from[channel] + (to[channel] - from[channel]) * amount.clamp(0.0, 1.0))
    };
    image::RgbImage::from_fn(SIZE.0, SIZE.1, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let sun = 150.0 - (x - 1040.0).hypot(y - 520.0);
        let color = if y < 640.0 {
            let sky = mix([52.0, 78.0, 140.0], [255.0, 178.0, 120.0], y / 640.0);
            mix(sky, [255.0, 236.0, 190.0], sun + 0.5)
        } else {
            let sea = mix([190.0, 120.0, 110.0], [24.0, 48.0, 92.0], (y - 640.0) / 300.0);
            let glitter = 1.0 - (x - 1040.0).abs() / (110.0 + (y * 0.21).sin() * 60.0);
            mix(sea, [255.0, 214.0, 160.0], glitter * 0.7)
        };
        let shore = 860.0 + (x / 260.0).sin() * 34.0 - x * 0.05;
        image::Rgb(mix(color, [15.0, 26.0, 48.0], y - shore).map(|value| value as u8))
    })
}

/// 화면이 갱신될 시간을 두고 다음 단계로 넘어갑니다.
fn after(milliseconds: u64, action: impl FnOnce() + 'static) {
    Timer::single_shot(Duration::from_millis(milliseconds), action);
}

fn finish(controller: Rc<Controller>) {
    if controller.is_busy() {
        after(50, move || finish(controller));
        return;
    }
    after(200, move || {
        capture(&controller, "dark-window.png");
        println!("{}", controller.window.global::<State>().get_status());
        slint::quit_event_loop().expect("quit");
    });
}

fn main() {
    let folder = tempfile::Builder::new().prefix("CitrusDrop-").tempdir().expect("tempdir");
    let files: Vec<PathBuf> = ["여름 휴가 01.png", "여름 휴가 02.png", "여름 휴가 03.png"]
        .iter()
        .map(|name| {
            let path = folder.path().join(name);
            landscape().save(&path).expect("sample");
            path
        })
        .collect();
    wheel(files.clone());

    let controller = Controller::new(Settings::load(folder.path().join("settings")), false).expect("controller");
    let state = controller.window.global::<State>();
    // Windows에서 보이는 화면으로 캡처합니다.
    state.set_gesture_supported(true);
    state.set_gesture_enabled(true);
    state.set_stays_in_tray(true);
    controller.window.global::<Palette>().set_color_scheme(ColorScheme::Light);
    let window = controller.window.window();
    let scale: f32 = std::env::var("SLINT_SCALE_FACTOR").ok().and_then(|value| value.parse().ok()).unwrap_or(1.0);
    window.set_size(PhysicalSize::new((960.0 * scale) as u32, (640.0 * scale) as u32));
    controller.window.show().expect("show");
    let running = controller.clone();
    after(400, move || {
        running.add_files(files.clone());
        running.window.global::<State>().set_selected_operation(6);
        running.window.global::<Logic>().invoke_operation_changed();
        after(300, move || {
            capture(&running, "main-window.png");
            let editor = running.window.global::<Editor>();
            editor.invoke_show(0);
            after(1500, move || {
                running.window.global::<Editor>().invoke_pick_aspect(2);
                running.window.global::<Editor>().set_aspect(2);
                after(200, move || {
                    capture(&running, "image-editor.png");
                    running.window.global::<Editor>().set_open(false);
                    running.window.global::<Palette>().set_color_scheme(ColorScheme::Dark);
                    running.execute(files, "pdf");
                    finish(running);
                });
            });
        });
    });
    slint::run_event_loop_until_quit().expect("event loop");
    drop(controller);
    Controller::dispose();
}
