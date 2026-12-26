//! 화면·트레이·작업 스레드의 연결 지점.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use image::{RgbaImage, imageops};
use slint::{
    CloseRequestResponse, ComponentHandle, LogicalSize, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode,
    VecModel, WindowSize,
};

use crate::convert::load_image;
use crate::edit::{Edit, MAX_EDGE};
use crate::jobs::{BatchResult, Event, run_batch};
use crate::models::{FileKind, Operation, available_operations, file_kind, normalize_files};
use crate::options::{Options, QUALITIES, RESOLUTIONS};
use crate::pages;
use crate::platform::{self, Shell, ShellEvent};
use crate::resources::{NOTICES, save_licenses};
use crate::storage::Settings;
use crate::wheel::{self, Slice};

pub mod ui {
    #![allow(clippy::all, clippy::pedantic)]
    slint::include_modules!();
}
use ui::{Choice, Crop, Editor, FileItem, HistoryItem, Logic, MainWindow, State, Wheel};

const HISTORY_LIMIT: usize = 100;
/// 편집 화면에 보여줄 미리보기의 최대 크기.
const PREVIEW_EDGE: u32 = 1200;
const ASPECTS: [(&str, Option<f32>); 5] =
    [("전체", None), ("1:1", Some(1.0)), ("4:3", Some(4.0 / 3.0)), ("3:2", Some(1.5)), ("16:9", Some(16.0 / 9.0))];
const EDGES: [(&str, &str); 5] = [("원본", ""), ("3840", "3840"), ("1920", "1920"), ("1280", "1280"), ("800", "800")];

/// 파일 목록과 각 파일의 편집.
type FileSet = (Vec<PathBuf>, HashMap<PathBuf, Edit>);

/// 편집 창에서 다루는 이미지. 적용하기 전에는 목록에 반영하지 않습니다.
struct Editing {
    path: PathBuf,
    preview: RgbaImage,
    original: (u32, u32),
    edit: Edit,
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<Controller>>> = const { RefCell::new(None) };
}

/// 다른 스레드와 OS 콜백은 이벤트 루프를 거쳐 이 함수로만 화면에 접근합니다.
fn with_current(action: impl FnOnce(&Rc<Controller>)) {
    if let Some(controller) = CURRENT.with_borrow(Clone::clone) {
        action(&controller);
    }
}

/// 비어 있으면 원본 크기, 숫자가 아니거나 범위를 벗어나면 None입니다.
fn parse_edge(text: &str) -> Option<Option<u32>> {
    match text.trim() {
        "" => Some(None),
        text => text.parse().ok().filter(|edge| (1..=MAX_EDGE).contains(edge)).map(Some),
    }
}

fn draw_wheel(operations: &ModelRc<Choice>, selected: i32, hover: i32, progress: f32, side: f32) -> slint::Image {
    let labels: Vec<_> = operations.iter().map(|choice| choice.label).collect();
    let picture = Slice {
        labels: labels.iter().map(AsRef::as_ref).collect(),
        selected: usize::try_from(selected).ok(),
        hover: usize::try_from(hover).ok(),
        inviting: hover == -2,
        progress: (progress >= 0.0).then_some(progress),
    }
    .render(side as u32);
    let buffer = SharedPixelBuffer::clone_from_slice(picture.data(), picture.width(), picture.height());
    slint::Image::from_rgba8_premultiplied(buffer)
}

fn takes_pages(operation: &str) -> bool {
    matches!(operation, "pdf_png" | "pdf_jpg" | "pdf_txt" | "pdf_split")
}

fn from_worker(action: impl FnOnce(&Rc<Controller>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with_current(action));
}

fn handle_shell(event: ShellEvent) {
    with_current(|controller| match event {
        ShellEvent::Reveal => controller.reveal(),
        ShellEvent::Quit => controller.request_quit(),
        ShellEvent::WindowDrag(active) => controller.state().set_drag_active(active),
        ShellEvent::WindowDrop(files) => controller.add_files(files),
        ShellEvent::WheelDrop(files, operation) => controller.execute(files, operation),
    });
}

pub struct Controller {
    pub window: MainWindow,
    shell: Shell,
    settings: RefCell<Settings>,
    files: RefCell<Vec<PathBuf>>,
    edits: RefCell<HashMap<PathBuf, Edit>>,
    /// 되돌릴 수 있도록 보관한, 마지막으로 비운 목록.
    cleared: RefCell<Option<FileSet>>,
    editing: RefCell<Option<Editing>>,
    /// 편집하려고 여는 중인 이미지. 이름이 같은 다른 폴더의 파일과 구분합니다.
    opening: RefCell<Option<PathBuf>>,
    operations: RefCell<Vec<Operation>>,
    history: Rc<VecModel<HistoryItem>>,
    cancel: RefCell<Arc<AtomicBool>>,
    exit_after_job: Cell<bool>,
    timer: Timer,
}

impl Controller {
    pub fn new(settings: Settings, tray: bool) -> Result<Rc<Self>, String> {
        let window = MainWindow::new().map_err(|error| error.to_string())?;
        let shell = Shell::new(tray, handle_shell)?;
        let controller = Rc::new(Self {
            window,
            shell,
            settings: RefCell::new(settings),
            files: RefCell::default(),
            edits: RefCell::default(),
            cleared: RefCell::default(),
            editing: RefCell::default(),
            opening: RefCell::default(),
            operations: RefCell::default(),
            history: Rc::default(),
            cancel: RefCell::default(),
            exit_after_job: Cell::new(false),
            timer: Timer::default(),
        });
        controller.connect();
        CURRENT.set(Some(controller.clone()));
        Ok(controller)
    }

    /// 순환 참조로 남은 화면과 트레이를 정리합니다.
    pub fn dispose() {
        if let Some(controller) = CURRENT.take() {
            controller.timer.stop();
            controller.cancel.borrow().store(true, Ordering::Relaxed);
            let _ = controller.window.hide();
        }
    }

    fn state(&self) -> State<'_> {
        self.window.global::<State>()
    }

    pub fn shell(&self) -> &Shell {
        &self.shell
    }

    fn connect(self: &Rc<Self>) {
        let state = self.state();
        state.set_version(crate::VERSION.into());
        state.set_history(ModelRc::from(self.history.clone()));
        state.set_gesture_supported(Shell::GESTURE_SUPPORTED);
        state.set_gesture_enabled(Shell::GESTURE_SUPPORTED);
        let notices: Vec<String> = NOTICES.iter().map(|(name, text)| format!("[{name}]\n\n{}", text.trim())).collect();
        state.set_notices(notices.join("\n\n\n").into());
        self.refresh_tray();
        let choices = |labels: Vec<&str>| {
            let items: Vec<Choice> =
                labels.iter().map(|label| Choice { label: (*label).into(), ..Choice::default() }).collect();
            ModelRc::new(VecModel::from(items))
        };
        state.set_qualities(choices(QUALITIES.iter().map(|item| item.1).collect()));
        state.set_resolutions(choices(RESOLUTIONS.iter().map(|item| item.1).collect()));
        let editor = self.editor();
        editor.set_aspects(choices(ASPECTS.iter().map(|item| item.0).collect()));
        editor.set_edges(choices(EDGES.iter().map(|item| item.0).collect()));
        self.connect_editor();
        self.refresh_options();
        self.refresh_ffmpeg();

        let menu = self.window.global::<Wheel>();
        menu.on_picture(|operations, selected, hover, progress, side| {
            draw_wheel(&operations, selected, hover, progress, side)
        });
        menu.on_hit(|count, x, y| wheel::hit(count as usize, x, y).map_or(-1, |index| index as i32));

        let logic = self.window.global::<Logic>();
        logic.on_add_files(|| with_current(Self::pick_files));
        logic.on_clear_files(|| {
            with_current(|this| {
                let cleared = (this.files(), this.edits.borrow().clone());
                this.set_files(Vec::new());
                this.state().set_pages("".into());
                *this.cleared.borrow_mut() = Some(cleared);
                this.state().set_can_undo(true);
            });
        });
        logic.on_undo_clear(|| {
            with_current(|this| {
                let Some((files, edits)) = this.cleared.borrow_mut().take() else { return };
                *this.edits.borrow_mut() = edits;
                this.set_files(files);
            });
        });
        logic.on_remove_file(|index| {
            with_current(|this| {
                let mut files = this.files();
                if usize::try_from(index).is_ok_and(|index| index < files.len()) {
                    files.remove(index as usize);
                    this.set_files(files);
                }
            });
        });
        logic.on_pages_edited(|| {
            with_current(|this| {
                // 오류는 실행할 때 처음 알리고, 고치면 바로 지웁니다.
                if !this.state().get_pages_error().is_empty() {
                    this.check_pages();
                }
            });
        });
        logic.on_move_file(|direction| with_current(|this| this.move_selected(direction)));
        logic.on_operation_changed(|| with_current(|this| this.refresh_hint()));
        logic.on_run(|| with_current(Self::submit));
        logic.on_cancel(|| with_current(|this| this.cancel_job()));
        logic.on_pick_ffmpeg(|| with_current(Self::pick_ffmpeg));
        logic.on_pick_quality(|index| {
            with_current(|this| this.change_options(|options| options.quality = QUALITIES[index as usize].0));
        });
        logic.on_pick_resolution(|index| {
            with_current(|this| this.change_options(|options| options.dpi = RESOLUTIONS[index as usize].0));
        });
        logic.on_pick_folder(|| with_current(Self::pick_folder));
        logic.on_reset_folder(|| with_current(|this| this.change_options(|options| options.folder = None)));
        logic.on_open_licenses(|| {
            with_current(|this| {
                let result = save_licenses().map_err(|error| error.to_string()).and_then(|path| platform::open_file(&path));
                if let Err(error) = result {
                    this.set_status(&format!("라이선스 문서를 열지 못했습니다: {error}"));
                }
            });
        });
        logic.on_show_result(|path| {
            with_current(|this| {
                if let Err(error) = platform::show_in_folder(path.as_str().as_ref()) {
                    this.set_status(&format!("폴더를 열지 못했습니다: {error}"));
                }
            });
        });
        logic.on_close_window(|| with_current(|this| this.close_window()));
        logic.on_quit(|| with_current(|this| this.request_quit()));
        logic.on_confirm_quit(|| with_current(|this| this.confirm_quit()));
        self.window.window().on_close_requested(|| {
            with_current(|this| this.close_window());
            CloseRequestResponse::KeepWindowShown
        });

        // 배율이 높은 노트북에서도 창이 작업 표시줄 밖으로 나가지 않게 합니다.
        if let Some(height) = platform::work_area_height() {
            self.window.window().set_size(WindowSize::Logical(LogicalSize::new(960.0, (height - 48.0).clamp(520.0, 640.0))));
        }
        if Shell::GESTURE_SUPPORTED {
            self.timer.start(TimerMode::Repeated, Duration::from_millis(25), || with_current(|this| this.poll()));
        }
    }

    fn poll(&self) {
        if self.window.window().is_visible() {
            self.shell.attach(self.window.window());
        }
        self.shell.poll(self.state().get_gesture_enabled(), self.state().get_ffmpeg_ready());
        if self.state().get_stays_in_tray() != self.shell.tray_available() {
            self.refresh_tray();
        }
    }

    fn refresh_tray(&self) {
        self.state().set_stays_in_tray(self.shell.tray_available());
    }

    pub fn set_status(&self, message: &str) {
        self.state().set_status(message.into());
    }

    pub fn reveal(&self) {
        let _ = self.window.show();
        self.window.window().set_minimized(false);
        self.shell.attach(self.window.window());
        self.shell.bring_to_front(self.window.window());
    }

    // ---- 파일과 형식 ----

    pub fn files(&self) -> Vec<PathBuf> {
        self.files.borrow().clone()
    }

    pub fn add_files(&self, added: Vec<PathBuf>) {
        let before = self.files.borrow().len();
        let combined = normalize_files(self.files().into_iter().chain(added.clone()));
        if combined.len() == before && !added.is_empty() {
            self.set_status("새로 추가할 파일이 없습니다. 폴더와 이미 있는 파일은 제외합니다.");
        }
        self.set_files(combined);
    }

    fn set_files(&self, files: Vec<PathBuf>) {
        self.edits.borrow_mut().retain(|path, _| files.contains(path));
        let edits = self.edits.borrow();
        let items: Vec<FileItem> = files
            .iter()
            .map(|path| FileItem {
                name: path.file_name().unwrap_or_default().to_string_lossy().as_ref().into(),
                image: file_kind(path) == FileKind::Image,
                edits: edits.get(path).map(Edit::summary).unwrap_or_default().into(),
                folder: path.parent().map(|folder| folder.display().to_string()).unwrap_or_default().into(),
            })
            .collect();
        drop(edits);
        let state = self.state();
        if !files.is_empty() {
            *self.cleared.borrow_mut() = None;
            state.set_can_undo(false);
        }
        let last = files.len() as i32 - 1;
        state.set_selected_file(state.get_selected_file().max(0).min(last));
        state.set_files(ModelRc::new(VecModel::from(items)));
        *self.files.borrow_mut() = files;
        self.refresh_operations();
    }

    /// 가능하면 전에 고른 형식을 유지합니다.
    fn refresh_operations(&self) {
        let previous = self.selected_operation();
        let operations = available_operations(&self.files.borrow(), self.settings.borrow().ffmpeg().is_some());
        let selected = operations.iter().position(|item| Some(item.id) == previous).unwrap_or(0);
        let choices: Vec<Choice> = operations
            .iter()
            .map(|item| Choice { label: item.label.into(), description: item.description.into() })
            .collect();
        let state = self.state();
        state.set_operations(ModelRc::new(VecModel::from(choices)));
        state.set_selected_operation(if operations.is_empty() { -1 } else { selected as i32 });
        let media = |path: &PathBuf| matches!(file_kind(path), FileKind::Video | FileKind::Audio);
        state.set_ffmpeg_needed(!state.get_ffmpeg_ready() && self.files.borrow().iter().any(media));
        *self.operations.borrow_mut() = operations;
        self.refresh_hint();
    }

    pub fn selected_operation(&self) -> Option<&'static str> {
        let index = usize::try_from(self.state().get_selected_operation()).ok()?;
        self.operations.borrow().get(index).map(|item| item.id)
    }

    fn move_selected(self: &Rc<Self>, direction: i32) {
        let index = self.state().get_selected_file();
        let destination = index + direction;
        let mut files = self.files();
        if index < 0 || destination < 0 || destination as usize >= files.len() {
            return;
        }
        files.swap(index as usize, destination as usize);
        self.set_files(files);
        self.state().set_selected_file(destination);
    }

    fn pick_files(self: &Rc<Self>) {
        let dialog =
            rfd::AsyncFileDialog::new().set_title("변환할 파일 선택").set_parent(&self.window.window().window_handle());
        let _ = slint::spawn_local(async move {
            if let Some(files) = dialog.pick_files().await {
                with_current(|this| this.add_files(files.iter().map(|file| file.path().to_path_buf()).collect()));
            }
        });
    }

    fn pick_ffmpeg(self: &Rc<Self>) {
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title("사용할 FFmpeg 실행 파일 선택")
            .set_parent(&self.window.window().window_handle());
        if cfg!(windows) {
            dialog = dialog.add_filter("FFmpeg", &["exe"]);
        }
        let _ = slint::spawn_local(async move {
            let Some(file) = dialog.pick_file().await else { return };
            with_current(|this| {
                let saved = this.settings.borrow_mut().save_ffmpeg(file.path());
                match saved {
                    Ok(()) => this.refresh_ffmpeg(),
                    Err(error) => this.set_status(&format!("설정을 저장하지 못했습니다: {error}")),
                }
            });
        });
    }

    fn refresh_ffmpeg(&self) {
        self.state().set_ffmpeg_ready(self.settings.borrow().ffmpeg().is_some());
        self.refresh_operations();
    }

    // ---- 설정 ----

    fn pick_folder(self: &Rc<Self>) {
        let dialog = rfd::AsyncFileDialog::new()
            .set_title("결과를 저장할 폴더 선택")
            .set_parent(&self.window.window().window_handle());
        let _ = slint::spawn_local(async move {
            if let Some(folder) = dialog.pick_folder().await {
                with_current(|this| this.change_options(|options| options.folder = Some(folder.path().into())));
            }
        });
    }

    pub fn change_options(&self, change: impl FnOnce(&mut Options)) {
        let mut options = self.settings.borrow().options();
        change(&mut options);
        let saved = self.settings.borrow_mut().save_options(&options);
        if let Err(error) = saved {
            self.set_status(&format!("설정을 저장하지 못했습니다: {error}"));
        }
        self.refresh_options();
    }

    fn refresh_options(&self) {
        let options = self.settings.borrow().options();
        let nearest = |distances: Vec<u16>| {
            distances.iter().enumerate().min_by_key(|item| item.1).map_or(-1, |(index, _)| index as i32)
        };
        let state = self.state();
        state.set_quality(nearest(QUALITIES.iter().map(|item| item.0.abs_diff(options.quality).into()).collect()));
        state.set_resolution(nearest(RESOLUTIONS.iter().map(|item| item.0.abs_diff(options.dpi)).collect()));
        state.set_output_folder(options.folder.map(|folder| folder.display().to_string()).unwrap_or_default().into());
        self.refresh_hint();
    }

    /// 고른 형식의 설명에 실제로 적용될 설정을 덧붙입니다.
    fn refresh_hint(&self) {
        let options = self.settings.borrow().options();
        let hint = self.selected_operation().map_or_else(String::new, |id| {
            let operations = self.operations.borrow();
            let mut parts: Vec<String> =
                operations.iter().filter(|item| item.id == id).map(|item| item.description.to_owned()).collect();
            if id == "pdf_split" {
                parts.push("쉼표로 나눈 범위마다 하나씩, 비우면 한 페이지씩".into());
            } else if takes_pages(id) {
                parts.push("페이지를 비우면 전체".into());
            }
            if matches!(id, "pdf_png" | "pdf_jpg") {
                parts.push(format!("{} DPI", options.dpi));
            }
            if matches!(id, "jpg" | "webp" | "pdf_jpg") {
                parts.push(format!("품질 {}", options.quality));
            }
            if id == "zip" && !self.edits.borrow().is_empty() {
                parts.push("이미지 편집은 적용하지 않음".into());
            }
            let mut hint = parts.join(". ");
            if id != "path" {
                let place =
                    options.folder.map_or("원본과 같은 폴더".to_owned(), |folder| folder.display().to_string());
                hint += &format!("\n저장 위치: {place}");
            }
            hint
        });
        self.state().set_pages_visible(self.selected_operation().is_some_and(takes_pages));
        self.state().set_operation_hint(hint.into());
    }

    // ---- 이미지 편집 ----

    fn editor(&self) -> Editor<'_> {
        self.window.global::<Editor>()
    }

    fn connect_editor(&self) {
        let editor = self.editor();
        editor.on_show(|index| with_current(|this| this.open_editor(index)));
        editor.on_rotate_left(|| with_current(|this| this.change_edit(Edit::rotate_left)));
        editor.on_rotate_right(|| with_current(|this| this.change_edit(Edit::rotate_right)));
        editor.on_flip_horizontal(|| with_current(|this| this.change_edit(Edit::flip_horizontal)));
        editor.on_flip_vertical(|| with_current(|this| this.change_edit(Edit::flip_vertical)));
        editor.on_pick_aspect(|index| {
            with_current(|this| {
                if let Some(editing) = this.editing.borrow_mut().as_mut() {
                    editing.edit.crop_to_aspect(editing.original, ASPECTS[index as usize].1);
                }
                this.show_edit();
            });
        });
        editor.on_crop_changed(|| {
            with_current(|this| {
                let Crop { left, top, right, bottom } = this.editor().get_crop();
                if let Some(editing) = this.editing.borrow_mut().as_mut() {
                    editing.edit.set_crop([left, top, right, bottom]);
                    this.editor().set_aspect(if editing.edit.is_cropped() { -1 } else { 0 });
                }
                this.show_result();
            });
        });
        editor.on_pick_edge(|index| {
            with_current(|this| {
                this.editor().set_edge_text(EDGES[index as usize].1.into());
                this.edge_edited();
            });
        });
        editor.on_edge_edited(|| with_current(|this| this.edge_edited()));
        editor.on_reset(|| {
            with_current(|this| {
                this.editor().set_aspect(0);
                this.change_edit(|edit| *edit = Edit::default());
            });
        });
        editor.on_apply(|all| with_current(|this| this.apply_edit(all)));
    }

    fn open_editor(&self, index: i32) {
        let Some(path) = self.files.borrow().get(index as usize).cloned() else { return };
        let editor = self.editor();
        editor.set_name(path.file_name().unwrap_or_default().to_string_lossy().as_ref().into());
        editor.set_image_count(self.image_files().count() as i32);
        editor.set_result("".into());
        editor.set_loading(true);
        editor.set_open(true);
        *self.editing.borrow_mut() = None;
        *self.opening.borrow_mut() = Some(path.clone());
        std::thread::spawn(move || {
            let loaded = load_image(&path).map(|image| {
                let original = image.dimensions();
                let small = original.0.max(original.1) <= PREVIEW_EDGE;
                let scale = f64::from(PREVIEW_EDGE) / f64::from(original.0.max(original.1));
                let edge = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
                let preview = if small { image } else { imageops::thumbnail(&image, edge(original.0), edge(original.1)) };
                (original, preview)
            });
            from_worker(move |this| this.editor_loaded(path, loaded));
        });
    }

    fn editor_loaded(&self, path: PathBuf, loaded: crate::error::Result<((u32, u32), RgbaImage)>) {
        let editor = self.editor();
        // 여는 동안 창을 닫았거나 다른 이미지를 열었으면 버립니다.
        if !editor.get_open() || self.opening.borrow().as_ref() != Some(&path) {
            return;
        }
        *self.opening.borrow_mut() = None;
        match loaded {
            Ok((original, preview)) => {
                let edit = self.edits.borrow().get(&path).cloned().unwrap_or_default();
                editor.set_aspect(if edit.is_cropped() { -1 } else { 0 });
                *self.editing.borrow_mut() = Some(Editing { path, preview, original, edit });
                editor.set_loading(false);
                self.show_edit();
            }
            Err(error) => {
                editor.set_open(false);
                self.set_status(&format!("{}: {error}", editor.get_name()));
            }
        }
    }

    fn change_edit(&self, change: impl FnOnce(&mut Edit)) {
        if let Some(editing) = self.editing.borrow_mut().as_mut() {
            change(&mut editing.edit);
        }
        self.show_edit();
    }

    /// 방향이 바뀐 미리보기와 자르기 영역을 화면에 맞춥니다.
    fn show_edit(&self) {
        if let Some(editing) = self.editing.borrow().as_ref() {
            let picture = editing.edit.oriented(editing.preview.clone());
            let buffer =
                SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(picture.as_raw(), picture.width(), picture.height());
            let editor = self.editor();
            editor.set_picture(slint::Image::from_rgba8(buffer));
            let [left, top, right, bottom] = editing.edit.crop();
            editor.set_crop(Crop { left, top, right, bottom });
            editor.set_edge_text(editing.edit.long_edge.map(|edge| edge.to_string()).unwrap_or_default().into());
        }
        self.show_result();
    }

    fn edge_edited(&self) {
        let text = self.editor().get_edge_text();
        if let (Some(editing), Some(edge)) = (self.editing.borrow_mut().as_mut(), parse_edge(&text)) {
            editing.edit.long_edge = edge;
        }
        self.show_result();
    }

    fn show_result(&self) {
        let editor = self.editor();
        let text = editor.get_edge_text();
        editor.set_edge(EDGES.iter().position(|item| item.1 == text.trim()).map_or(-1, |index| index as i32));
        editor.set_valid(parse_edge(&text).is_some());
        if let Some(editing) = self.editing.borrow().as_ref() {
            let (width, height) = editing.edit.size(editing.original);
            editor.set_result(if editor.get_valid() {
                format!("결과 {width} × {height}px").into()
            } else {
                format!("긴 변은 1~{MAX_EDGE} 사이의 숫자로 입력하세요.").into()
            });
        }
    }

    fn image_files(&self) -> impl Iterator<Item = PathBuf> {
        self.files().into_iter().filter(|path| file_kind(path) == FileKind::Image)
    }

    fn apply_edit(&self, all: bool) {
        let Some(editing) = self.editing.borrow_mut().take() else { return };
        self.editor().set_open(false);
        let targets = if all { self.image_files().collect() } else { vec![editing.path] };
        let count = targets.len();
        for path in targets {
            if editing.edit == Edit::default() {
                self.edits.borrow_mut().remove(&path);
            } else {
                self.edits.borrow_mut().insert(path, editing.edit.clone());
            }
        }
        self.set_files(self.files());
        self.set_status(&format!("이미지 {count}개의 편집을 저장했습니다. 변환할 때 적용하며 원본은 바꾸지 않습니다."));
    }

    // ---- 작업 ----

    fn submit(self: &Rc<Self>) {
        if let Some(operation) = self.selected_operation() {
            let pages = if takes_pages(operation) { self.state().get_pages().to_string() } else { String::new() };
            if takes_pages(operation) && !self.check_pages() {
                return;
            }
            let options = Options { edits: self.edits.borrow().clone(), pages, ..self.settings.borrow().options() };
            self.start(self.files(), operation, options);
        }
    }

    /// 잘못 입력한 페이지 범위를 입력란 바로 아래에 알립니다.
    fn check_pages(&self) -> bool {
        let error = pages::check(&self.state().get_pages()).err();
        self.state().set_pages_error(error.as_ref().map(ToString::to_string).unwrap_or_default().into());
        error.is_none()
    }

    pub fn is_busy(&self) -> bool {
        self.state().get_busy()
    }

    /// 저장한 설정만으로 실행합니다. 원형 메뉴처럼 목록에 없는 파일을 처리할 때 사용합니다.
    pub fn execute(self: &Rc<Self>, files: Vec<PathBuf>, operation: &'static str) {
        let options = self.settings.borrow().options();
        self.start(files, operation, options);
    }

    fn start(self: &Rc<Self>, files: Vec<PathBuf>, operation: &'static str, options: Options) {
        if self.is_busy() {
            self.reveal();
            self.set_status("다른 작업이 진행 중입니다. 완료하거나 취소한 뒤 실행해 주세요.");
            return;
        }
        if operation == "path" {
            self.copy_paths(&files);
            return;
        }
        let ffmpeg = self.settings.borrow().ffmpeg();
        let cancel = Arc::new(AtomicBool::new(false));
        *self.cancel.borrow_mut() = cancel.clone();
        self.state().set_progress(0.0);
        self.state().set_reduce_motion(platform::reduce_motion());
        self.state().set_busy(true);
        self.state().set_cancelling(false);
        self.set_status("작업을 시작합니다. 원본 파일은 유지됩니다.");
        std::thread::spawn(move || {
            let report = |event| from_worker(move |this| this.report(event));
            let work = || run_batch(&files, operation, &options, ffmpeg.as_deref(), &cancel, &report);
            // 예상하지 못한 오류가 나도 화면이 '변환 중'에 멈추지 않게 합니다.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
                report(Event::Entry {
                    message: "변환 중 예상하지 못한 오류가 발생했습니다.".into(), failed: true
                });
                BatchResult { failed: 1, ..BatchResult::default() }
            });
            from_worker(move |this| this.job_completed(&result));
        });
    }

    fn copy_paths(&self, files: &[PathBuf]) {
        let text = files.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join("\n");
        match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text)) {
            Ok(()) => {
                self.add_history(&format!("파일 {}개의 경로 복사", files.len()), false);
                self.set_status("클립보드에 전체 파일 경로를 복사했습니다.");
            }
            Err(error) => self.set_status(&format!("클립보드에 복사하지 못했습니다: {error}")),
        }
    }

    fn report(&self, event: Event) {
        match event {
            Event::Progress { message, done } => {
                self.state().set_progress(done);
                if !self.state().get_cancelling() {
                    self.set_status(&message);
                }
            }
            Event::Entry { message, failed } => self.add_history(&message, failed),
        }
    }

    pub fn add_history(&self, message: &str, failed: bool) {
        // 성공 기록이 결과의 위치일 때만 폴더를 열 수 있습니다.
        let path = if !failed && Path::new(message).is_absolute() { message } else { "" };
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        self.history.insert(0, HistoryItem { time: time.into(), message: message.into(), path: path.into(), failed });
        while self.history.row_count() > HISTORY_LIMIT {
            self.history.remove(HISTORY_LIMIT);
        }
    }

    fn job_completed(&self, result: &BatchResult) {
        let state = self.state();
        state.set_busy(false);
        state.set_cancelling(false);
        let mut message = format!(
            "{}: {}건 성공, {}건 실패",
            if result.cancelled { "취소됨" } else { "완료" },
            result.succeeded,
            result.failed
        );
        if result.cancelled {
            message += ". 이미 완료된 결과는 유지됩니다.";
        }
        self.set_status(&message);
        self.shell.notify(&message);
        if self.exit_after_job.get() {
            self.exit();
        } else if result.failed > 0 {
            self.reveal();
        }
    }

    pub fn cancel_job(&self) {
        self.cancel.borrow().store(true, Ordering::Relaxed);
        self.state().set_cancelling(true);
        self.set_status("작업을 취소하는 중입니다. 이미지나 PDF 처리 중에는 잠시 걸릴 수 있습니다.");
    }

    // ---- 창과 종료 ----

    fn close_window(&self) {
        if self.shell.tray_available() {
            let _ = self.window.hide();
        } else {
            self.request_quit();
        }
    }

    pub fn request_quit(&self) {
        if self.is_busy() {
            self.reveal();
            self.state().set_about_open(false);
            self.state().set_settings_open(false);
            self.editor().set_open(false);
            self.state().set_quit_open(true);
        } else {
            self.exit();
        }
    }

    pub fn confirm_quit(&self) {
        self.state().set_quit_open(false);
        // 확인 창이 열려 있는 동안 작업이 끝났으면 기다릴 필요가 없습니다.
        if self.is_busy() {
            self.exit_after_job.set(true);
            self.cancel_job();
        } else {
            self.exit();
        }
    }

    fn exit(&self) {
        let _ = slint::quit_event_loop();
    }
}
