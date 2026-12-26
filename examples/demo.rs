//! 사용 안내 영상을 만듭니다. 바탕 화면은 그린 것이고 메뉴, 기본 창, 변환 결과는 실제 앱의 것입니다.
//!
//! `SLINT_SCALE_FACTOR=1.25 cargo run --example demo` (ffmpeg 필요. 화면이 없는 Linux에서는 `xvfb-run -a`를 앞에 붙이세요)
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use citrus_drop::app::Controller;
use citrus_drop::app::ui::{HistoryItem, Palette, State};
use citrus_drop::models::available_operations;
use citrus_drop::storage::Settings;
use citrus_drop::wheel::{CENTER, HEIGHT, WIDTH, Wheel};
use slint::language::ColorScheme;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Image, LogicalPosition, LogicalSize, Model, Rgba8Pixel, SharedPixelBuffer, Timer, VecModel};

mod support;

slint::slint! {
    #[edition = "1.19"]
    export struct Icon { name: string, picture: image, pdf: bool, x: length, y: length, opacity: float, selected: bool }

    component FileIcon inherits Rectangle {
        in property <image> picture;
        in property <bool> pdf;
        width: 72px;
        height: 72px;
        Rectangle {
            width: root.pdf ? 54px : 72px;
            height: root.pdf ? 70px : 50px;
            background: #FDFEFF;
            border-radius: 4px;
            drop-shadow-blur: 8px;
            drop-shadow-offset-y: 2px;
            drop-shadow-color: #0D162666;
            Image {
                y: root.pdf ? 7px : 4px;
                width: parent.width - 8px;
                height: root.pdf ? 30px : parent.height - 8px;
                source: root.picture;
                image-fit: cover;
            }
            if root.pdf : Text { y: 45px; text: "PDF"; color: #A3262A; font-size: 14px; font-weight: 700; }
        }
    }

    component AppWindow inherits Rectangle {
        in property <image> picture;
        in property <string> title;
        width: 960px;
        height: 672px;
        background: #FDFEFF;
        border-radius: 10px;
        drop-shadow-blur: 40px;
        drop-shadow-offset-y: 12px;
        drop-shadow-color: #060B1499;
        Rectangle {
            clip: true;
            border-radius: 10px;
            Text { x: 16px; y: 0; height: 32px; text: root.title; color: #14213A; font-size: 12px; vertical-alignment: center; }
            Path {
                x: parent.width - 28px;
                y: 11px;
                width: 10px;
                height: 10px;
                viewbox-width: 10;
                viewbox-height: 10;
                stroke: #14213A;
                stroke-width: 1px;
                commands: "M 0 0 L 10 10 M 10 0 L 0 10";
            }
            Image { x: 0; y: 32px; width: 100%; height: parent.height - 32px; source: root.picture; image-fit: contain; }
        }
    }

    export component Scene inherits Window {
        in property <[Icon]> icons;
        in property <length> pointer-x;
        in property <length> pointer-y;
        in property <float> pointer-size: 1;
        in property <image> dragged;
        in property <int> dragged-count;
        in property <image> wheel;
        in property <length> wheel-x;
        in property <length> wheel-y;
        in property <float> wheel-opacity;
        in property <float> shift-opacity;
        in property <bool> shift-pressed;
        in property <string> caption;
        in property <float> caption-opacity;
        in property <image> app;
        in property <float> app-opacity;
        in property <image> page;
        in property <string> page-title;
        in property <float> page-opacity;
        in property <float> cover;

        width: 1536px;
        height: 864px;
        default-font-family: "Pretendard";
        background: @linear-gradient(160deg, #35588F 0%, #1D3360 55%, #14213A 100%);

        for icon in root.icons : Rectangle {
            x: icon.x;
            y: icon.y;
            width: 128px;
            height: 124px;
            opacity: icon.opacity;
            border-radius: 6px;
            background: icon.selected ? #FFFFFF2E : transparent;
            FileIcon { y: 8px; picture: icon.picture; pdf: icon.pdf; }
            Text { y: 86px; width: 124px; text: icon.name; color: #F5F7FB; font-size: 13px; horizontal-alignment: center; wrap: char-wrap; }
        }
        if root.app-opacity > 0 : AppWindow {
            x: 440px;
            y: 56px + 16px * (1 - root.app-opacity);
            opacity: root.app-opacity;
            title: "Citrus Drop";
            picture: root.app;
        }
        if root.page-opacity > 0 : AppWindow {
            x: 760px;
            y: 56px + 16px * (1 - root.page-opacity);
            width: 500px;
            height: 712px;
            opacity: root.page-opacity;
            title: root.page-title;
            picture: root.page;
        }
        if root.wheel-opacity > 0 : Image {
            x: root.wheel-x;
            y: root.wheel-y;
            width: 380px;
            height: 420px;
            opacity: root.wheel-opacity;
            source: root.wheel;
        }
        for index in root.dragged-count : FileIcon {
            x: root.pointer-x + 10px + index * 10px;
            y: root.pointer-y + 12px + index * 8px;
            opacity: 0.8;
            picture: root.dragged;
        }
        Path {
            x: root.pointer-x;
            y: root.pointer-y;
            width: 21px * root.pointer-size;
            height: 30px * root.pointer-size;
            viewbox-width: 14;
            viewbox-height: 20;
            fill: #FDFEFF;
            stroke: #0D1626;
            stroke-width: 1.5px;
            commands: "M 1 1 L 1 16 L 4.6 12.8 L 7.2 18.8 L 9.8 17.7 L 7.2 11.8 L 12 11.4 Z";
        }
        VerticalLayout {
            x: 0;
            y: parent.height - self.height - 28px;
            width: 100%;
            height: self.preferred-height;
            spacing: 14px;
            HorizontalLayout {
                alignment: center;
                Rectangle {
                    opacity: root.shift-opacity;
                    width: 128px;
                    height: 46px;
                    border-radius: 8px;
                    background: root.shift-pressed ? #FFB45F : #F5F7FB;
                    Text { text: "Shift"; color: #14213A; font-size: 20px; font-weight: 700; }
                }
            }
            HorizontalLayout {
                alignment: center;
                Rectangle {
                    opacity: root.caption-opacity;
                    height: 50px;
                    border-radius: 25px;
                    background: #0D1626;
                    HorizontalLayout {
                        padding-left: 28px;
                        padding-right: 28px;
                        Text { text: root.caption; color: #FFF3E2; font-size: 22px; font-weight: 600; vertical-alignment: center; }
                    }
                }
            }
        }
        Rectangle { background: #14213A; opacity: root.cover; }
    }
}

const FPS: u32 = 30;
/// 장면 안에서 앱 창의 내용이 시작하는 위치.
const APP: Point = (440.0, 88.0);
type Point = (f32, f32);

/// 이벤트 루프를 잠시 돌려 화면 상태를 갱신합니다.
fn pump(milliseconds: u64) {
    Timer::single_shot(Duration::from_millis(milliseconds), || slint::quit_event_loop().expect("quit"));
    slint::run_event_loop_until_quit().expect("event loop");
}

/// 멈춘 곳에서 출발해 부드럽게 도착합니다.
fn ease(time: f32) -> f32 {
    let time = time.clamp(0.0, 1.0);
    time * time * (3.0 - 2.0 * time)
}

fn load(path: &Path) -> Image {
    Image::load_from_path(path).expect("image")
}

struct Film {
    scene: Scene,
    encoder: Child,
    pointer: Point,
    app: Option<Rc<Controller>>,
}

impl Film {
    fn frame(&mut self) {
        if let Some(app) = &self.app {
            pump(4);
            self.scene.set_app(Image::from_rgba8(app.window.window().take_snapshot().expect("app")));
        }
        self.scene.set_pointer_x(self.pointer.0);
        self.scene.set_pointer_y(self.pointer.1);
        let picture = self.scene.window().take_snapshot().expect("scene");
        assert_eq!((picture.width(), picture.height()), (1920, 1080), "SLINT_SCALE_FACTOR=1.25로 실행하세요");
        self.encoder.stdin.as_mut().expect("stdin").write_all(picture.as_bytes()).expect("ffmpeg");
    }

    /// 0에서 1까지 진행 정도를 넘기며 그 시간만큼 촬영합니다.
    fn play(&mut self, seconds: f32, mut step: impl FnMut(&mut Self, f32)) {
        let frames = (seconds * FPS as f32).round() as u32;
        for frame in 1..=frames {
            step(self, frame as f32 / frames as f32);
            self.frame();
        }
    }

    fn hold(&mut self, seconds: f32) {
        self.play(seconds, |_, _| {});
    }

    fn travel(&mut self, seconds: f32, to: Point, mut step: impl FnMut(&mut Self, f32)) {
        let from = self.pointer;
        self.play(seconds, |film, time| {
            let moved = ease(time);
            film.pointer = (from.0 + (to.0 - from.0) * moved, from.1 + (to.1 - from.1) * moved);
            film.hover();
            step(film, time);
        });
    }

    fn caption(&mut self, text: &str) {
        if !self.scene.get_caption().is_empty() {
            self.play(0.15, |film, time| film.scene.set_caption_opacity(1.0 - time));
        }
        self.scene.set_caption(text.into());
        self.play(0.2, |film, time| film.scene.set_caption_opacity(time));
    }

    fn inside(&self) -> LogicalPosition {
        LogicalPosition::new(self.pointer.0 - APP.0, self.pointer.1 - APP.1)
    }

    fn hover(&self) {
        if let Some(app) = &self.app {
            app.window.window().dispatch_event(WindowEvent::PointerMoved { position: self.inside() });
        }
    }

    fn click(&mut self) {
        let button = PointerEventButton::Left;
        let send = |film: &Self, event| {
            if let Some(app) = &film.app {
                app.window.window().dispatch_event(event);
            }
        };
        let position = self.inside();
        self.play(0.1, |film, time| film.scene.set_pointer_size(1.0 - 0.15 * time));
        send(self, WindowEvent::PointerPressed { position, button });
        self.hold(0.1);
        send(self, WindowEvent::PointerReleased { position, button });
        self.play(0.1, |film, time| film.scene.set_pointer_size(0.85 + 0.15 * time));
    }
}

fn icon(name: &str, picture: &Image, pdf: bool, at: Point) -> Icon {
    Icon { name: name.into(), picture: picture.clone(), pdf, x: at.0, y: at.1, opacity: 1.0, selected: false }
}

fn show_icons(scene: &Scene, icons: &[Icon]) {
    scene.set_icons(Rc::new(VecModel::from(icons.to_vec())).into());
}

fn convert(controller: &Rc<Controller>, files: Vec<PathBuf>, operation: &'static str) -> PathBuf {
    controller.execute(files, operation);
    while controller.is_busy() {
        pump(10);
    }
    let entry = controller.window.global::<State>().get_history().row_data(0).expect("history");
    assert!(!entry.failed, "{}", entry.message);
    entry.path.as_str().into()
}

/// 탐색기에서 끌다가 Shift를 눌러 감귤 메뉴에 놓습니다.
fn drag_to_wheel(film: &mut Film, controller: &Rc<Controller>, files: &[PathBuf], icons: &mut Vec<Icon>) {
    film.play(0.4, |film, time| film.scene.set_cover(1.0 - time));
    film.caption("파일을 끌기 시작하세요");
    film.travel(0.8, (178.0, 118.0), |_, _| {});
    icons[0].selected = true;
    show_icons(&film.scene, icons);
    film.hold(0.3);
    film.scene.set_dragged(icons[0].picture.clone());
    film.scene.set_dragged_count(1);
    let center = (800.0, 330.0);
    film.travel(1.2, center, |_, _| {});

    film.caption("끄는 도중 Shift를 한 번 누르면");
    film.play(0.2, |film, time| film.scene.set_shift_opacity(time));
    film.hold(0.3);
    film.scene.set_shift_pressed(true);
    let operations = available_operations(&files[..1], false);
    let target = operations.iter().position(|item| item.id == "pdf").expect("pdf");
    let turn = target as f32 / operations.len() as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let mut wheel = Wheel { files: files[..1].to_vec(), operations, hover: None, entered: true };
    let corner = (center.0 - CENTER, center.1 - CENTER);
    film.scene.set_wheel_x(corner.0);
    film.scene.set_wheel_y(corner.1);
    let mut point = move |film: &Film| {
        wheel.point_at(film.pointer.0 - corner.0, film.pointer.1 - corner.1);
        let picture = wheel.render(1.25);
        assert_eq!((picture.width(), picture.height()), ((WIDTH * 1.25) as u32, (HEIGHT * 1.25) as u32));
        let buffer: SharedPixelBuffer<Rgba8Pixel> =
            SharedPixelBuffer::clone_from_slice(picture.data(), picture.width(), picture.height());
        film.scene.set_wheel(Image::from_rgba8_premultiplied(buffer));
    };
    point(film);
    film.scene.set_wheel_opacity(1.0);
    film.hold(0.4);
    film.scene.set_shift_pressed(false);
    film.play(0.2, |film, time| film.scene.set_shift_opacity(1.0 - time));
    film.hold(0.4);

    film.caption("원하는 형식 위에 놓으세요");
    let segment = (center.0 + 128.0 * turn.cos(), center.1 + 128.0 * turn.sin());
    film.travel(1.0, segment, |film, _| point(film));
    film.hold(0.8);
    let result = convert(controller, files[..1].to_vec(), "pdf");
    film.scene.set_dragged_count(0);
    film.scene.set_wheel_opacity(0.0);
    let name = result.file_name().expect("name").to_string_lossy().into_owned();
    icons[0].selected = false;
    icons.push(Icon { opacity: 0.0, ..icon(&name, &icons[0].picture.clone(), true, (112.0, 484.0)) });

    film.play(0.3, |film, time| {
        icons.last_mut().expect("icon").opacity = time;
        show_icons(&film.scene, icons);
    });
    film.caption("원본은 그대로 두고 같은 폴더에 저장합니다");
    film.travel(0.9, (178.0, 522.0), |_, _| {});
    film.click();
    // 만든 PDF를 앱으로 다시 이미지로 바꿔, 실제 결과를 보여줍니다.
    let pages = convert(controller, vec![result], "pdf_png");
    let page = std::fs::read_dir(pages).expect("pages").next().expect("page").expect("page").path();
    film.scene.set_page(load(&page));
    film.scene.set_page_title(name.as_str().into());
    film.play(0.2, |film, time| film.scene.set_page_opacity(ease(time)));
    film.hold(1.8);
    film.play(0.2, |film, time| film.scene.set_page_opacity(1.0 - time));
}

/// 기본 창에 여러 파일을 놓고 형식을 골라 변환합니다.
fn convert_in_window(film: &mut Film, controller: &Rc<Controller>, files: &[PathBuf], icons: &mut [Icon]) {
    let state = controller.window.global::<State>();
    film.app = Some(controller.clone());
    show_icons(&film.scene, icons);
    film.play(0.3, |film, time| film.scene.set_app_opacity(ease(time)));
    film.caption("여러 파일은 기본 창에 놓으세요");
    film.travel(0.6, (178.0, 118.0), |_, _| {});
    icons.iter_mut().for_each(|icon| icon.selected = !icon.pdf);
    show_icons(&film.scene, icons);
    film.hold(0.3);
    film.scene.set_dragged_count(3);
    film.travel(1.2, (700.0, 380.0), |film, _| state.set_drag_active(film.pointer.0 > APP.0));
    film.hold(0.5);
    film.scene.set_dragged_count(0);
    state.set_drag_active(false);
    controller.add_files(files.to_vec());
    icons.iter_mut().for_each(|icon| icon.selected = false);
    show_icons(&film.scene, icons);
    film.hold(0.5);

    film.caption("조각에서 형식을 고르고, 가운데를 누르세요");
    let wheel = (APP.0 + 754.0, APP.1 + 244.0);
    film.travel(0.9, (wheel.0 + 80.0, wheel.1 - 95.0), |_, _| {});
    film.click();
    assert_eq!(controller.selected_operation(), Some("jpg"));
    film.hold(0.5);
    film.travel(0.5, wheel, |_, _| {});

    // 실제 변환은 금방 끝나므로, 진행 표시는 알아볼 수 있게 늦춰 보여준 다음 변환합니다.
    film.play(0.15, |film, time| film.scene.set_pointer_size(1.0 - 0.15 * time));
    film.scene.set_pointer_size(1.0);
    state.set_busy(true);
    film.caption("껍질이 진행률만큼 찹니다");
    film.play(2.0, |_, time| {
        let index = ((time * 3.0) as usize).min(2);
        let name = files[index].file_name().expect("name").to_string_lossy();
        controller.set_status(&format!("{} / 3  {name}", index + 1));
        state.set_progress(time);
    });
    state.set_busy(false);
    convert(controller, files.to_vec(), "jpg");
    film.hold(0.4);
    film.caption("결과는 폴더 열기로 바로 찾으세요");
    film.travel(0.9, (APP.0 + 470.0, APP.1 + 468.0), |_, _| {});
    film.hold(1.6);
    film.play(0.4, |film, time| film.scene.set_cover(time));
}

fn encoder(output: &Path) -> Child {
    Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", "1920x1080", "-r"])
        .arg(FPS.to_string())
        .args(["-i", "-", "-c:v", "libx264", "-preset", "slow", "-crf", "20", "-pix_fmt", "yuv420p"])
        .args(["-movflags", "+faststart", "-an"])
        .arg(output)
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg가 필요합니다")
}

fn main() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/demo");
    let folder = tempfile::Builder::new().prefix("CitrusDrop-").tempdir().expect("tempdir");
    let files: Vec<PathBuf> = (0..3)
        .map(|index| {
            let path = folder.path().join(format!("여름 휴가 {:02}.png", index + 1));
            support::landscape(index).save(&path).expect("sample");
            path
        })
        .collect();
    let controller = Controller::new(Settings::load(folder.path().join("settings")), false).expect("controller");
    let state = controller.window.global::<State>();
    // Windows에서 보이는 화면으로 촬영합니다.
    state.set_gesture_supported(true);
    state.set_gesture_enabled(true);
    state.set_stays_in_tray(true);
    controller.window.global::<Palette>().set_color_scheme(ColorScheme::Light);
    controller.window.window().set_size(LogicalSize::new(960.0, 640.0));
    controller.window.show().expect("show");
    let scene = Scene::new().expect("scene");
    scene.show().expect("show");
    pump(300);

    let mut icons: Vec<Icon> = files
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let name = path.file_name().expect("name").to_string_lossy();
            icon(&name, &load(path), false, (112.0, 64.0 + 140.0 * index as f32))
        })
        .collect();
    show_icons(&scene, &icons);
    let video = demo.join("citrus-drop-guide.mp4");
    let mut film = Film { scene, encoder: encoder(&video), pointer: (420.0, 420.0), app: None };
    film.scene.set_cover(1.0);
    drag_to_wheel(&mut film, &controller, &files, &mut icons);
    // 앞에서 만든 기록과 상태는 다음 장면에 남기지 않습니다.
    let history = state.get_history();
    history.as_any().downcast_ref::<VecModel<HistoryItem>>().expect("history").clear();
    controller.set_status("준비되었습니다. 파일은 서버로 업로드되지 않습니다.");
    convert_in_window(&mut film, &controller, &files, &mut icons);

    drop(film.encoder.stdin.take());
    assert!(film.encoder.wait().expect("ffmpeg").success());
    let preview = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(&video)
        .args(["-vf", "fps=10,scale=960:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle"])
        .arg(demo.join("citrus-drop-guide.gif"))
        .status();
    assert!(preview.expect("ffmpeg").success());
    drop(film);
    drop(controller);
    Controller::dispose();
}
