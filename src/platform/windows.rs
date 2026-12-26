//! Win32 연결부: 트레이, 원형 메뉴 창, OLE 파일 드롭, Shift 감지.
//!
//! 모든 함수는 Slint 이벤트 루프를 실행하는 스레드에서만 호출합니다.
use std::cell::{Cell, RefCell};
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, POINTL, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    SelectObject,
};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop,
    ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON, VK_SHIFT};
use windows::Win32::UI::Shell::{
    DragQueryFileW, HDROP, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Ref, Result as WinResult, implement, w};

use super::{EventHandler, ShellEvent};
use crate::gesture::{Action, GestureState, InputState};
use crate::models::{available_operations, normalize_files};
use crate::wheel::{Wheel, place};

const MESSAGE_CLASS: PCWSTR = w!("CitrusDropMessages");
const WHEEL_CLASS: PCWSTR = w!("CitrusDropWheel");
const TRAY_MESSAGE: u32 = WM_APP + 1;
const REVEAL_MESSAGE: u32 = WM_APP + 2;
const MENU_OPEN: usize = 1;
const MENU_QUIT: usize = 2;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn post(handler: EventHandler, event: ShellEvent) {
    let _ = slint::invoke_from_event_loop(move || handler(event));
}

fn module() -> WinResult<windows::Win32::Foundation::HINSTANCE> {
    // SAFETY: 현재 실행 파일의 핸들만 조회합니다.
    Ok(unsafe { GetModuleHandleW(None) }?.into())
}

fn register_class(name: PCWSTR, procedure: WNDPROC) -> WinResult<()> {
    let class = WNDCLASSW { lpfnWndProc: procedure, hInstance: module()?, lpszClassName: name, ..Default::default() };
    // SAFETY: 클래스 이름과 프로시저는 프로세스가 끝날 때까지 유효합니다. 중복 등록 실패는 무시해도 됩니다.
    unsafe { RegisterClassW(&class) };
    Ok(())
}

pub struct Shell {
    tray: Box<Tray>,
    wheel: Rc<WheelWindow>,
    window_target: IDropTarget,
    attached: Cell<isize>,
    gesture: RefCell<GestureState>,
    has_ffmpeg: Rc<Cell<bool>>,
}

impl Shell {
    pub const GESTURE_SUPPORTED: bool = true;

    pub fn new(tray: bool, handler: EventHandler) -> Result<Self, String> {
        Self::create(tray, handler).map_err(|error| error.message())
    }

    fn create(tray: bool, handler: EventHandler) -> WinResult<Self> {
        // SAFETY: 파일 드롭에 필요한 OLE를 이 스레드에서 시작합니다. 이미 시작한 상태여도 문제없습니다.
        unsafe { OleInitialize(None) }?;
        let has_ffmpeg = Rc::new(Cell::new(false));
        Ok(Self {
            tray: Tray::new(tray, handler)?,
            wheel: WheelWindow::new(handler, has_ffmpeg.clone())?,
            window_target: WindowTarget { handler, accepted: Cell::new(false) }.into(),
            attached: Cell::new(0),
            gesture: RefCell::default(),
            has_ffmpeg,
        })
    }

    pub fn tray_available(&self) -> bool {
        self.tray.visible.get()
    }

    /// 기본 창에 파일 드롭을 연결합니다. 창이 다시 만들어지면 새 핸들에도 연결합니다.
    pub fn attach(&self, window: &slint::Window) {
        let Some(raw) = window_id(window) else { return };
        if self.attached.get() == raw {
            return;
        }
        let hwnd = HWND(raw as *mut c_void);
        // SAFETY: 살아 있는 창의 핸들입니다. winit이 등록한 대상을 먼저 해제하고 이 앱의 대상으로 바꿉니다.
        unsafe {
            let _ = RevokeDragDrop(hwnd);
            if RegisterDragDrop(hwnd, &self.window_target).is_ok() {
                self.attached.set(raw);
            }
        }
    }

    pub fn attached(&self) -> bool {
        self.attached.get() != 0
    }

    pub fn bring_to_front(&self, window: &slint::Window) {
        if let Some(raw) = window_id(window) {
            // SAFETY: 살아 있는 창의 핸들입니다. 거부되면 작업 표시줄에서 깜빡입니다.
            let _ = unsafe { SetForegroundWindow(HWND(raw as *mut c_void)) };
        }
    }

    /// 입력 상태를 읽어 원형 메뉴를 열거나 닫습니다.
    pub fn poll(&self, enabled: bool, has_ffmpeg: bool) {
        self.has_ffmpeg.set(has_ffmpeg);
        let action = self.gesture.borrow_mut().update(read_input(), self.wheel.visible.get(), enabled, Instant::now());
        match action {
            Some(Action::Show) => self.wheel.open(),
            Some(Action::Hide) => self.wheel.hide(),
            None => {}
        }
    }

    pub fn notify(&self, message: &str) {
        self.tray.notify(message);
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        if self.attached.get() != 0 {
            // SAFETY: 등록했던 핸들입니다. 창이 이미 닫혔으면 오류만 반환합니다.
            let _ = unsafe { RevokeDragDrop(HWND(self.attached.get() as *mut c_void)) };
        }
    }
}

fn window_id(window: &slint::Window) -> Option<isize> {
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

fn cursor() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    // SAFETY: 지역 변수에 좌표를 받습니다.
    unsafe { GetCursorPos(&mut point) }.ok().map(|()| (point.x, point.y))
}

fn read_input() -> InputState {
    // SAFETY: 키 상태만 조회합니다. 입력 내용은 읽거나 저장하지 않습니다.
    let down = |key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0.into()) } < 0;
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    InputState {
        primary: down(if swapped { VK_RBUTTON } else { VK_LBUTTON }),
        shift: down(VK_SHIFT),
        escape: down(VK_ESCAPE),
        position: cursor(),
    }
}

// ---- 트레이 ----

struct Tray {
    window: HWND,
    handler: EventHandler,
    enabled: bool,
    visible: Cell<bool>,
    taskbar_created: u32,
}

impl Tray {
    fn new(enabled: bool, handler: EventHandler) -> WinResult<Box<Self>> {
        register_class(MESSAGE_CLASS, Some(tray_procedure))?;
        // SAFETY: 보이지 않는 최상위 창입니다. TaskbarCreated 방송을 받아야 해서 메시지 전용 창을 쓰지 않습니다.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                MESSAGE_CLASS,
                MESSAGE_CLASS,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module()?),
                None,
            )
        }?;
        // SAFETY: 고정 문자열을 등록합니다.
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let tray = Box::new(Self { window, handler, enabled, visible: Cell::new(false), taskbar_created });
        // SAFETY: Box의 주소는 Tray가 사라질 때까지 바뀌지 않으며, Drop에서 창을 먼저 없앱니다.
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, &raw const *tray as isize) };
        tray.add();
        Ok(tray)
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.window, uID: 1, ..Default::default() }
    }

    fn add(&self) {
        if !self.enabled {
            return;
        }
        let mut data = self.data();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        // SAFETY: 실행 파일의 아이콘 리소스(1번)를 공유로 읽습니다. 없으면 기본 아이콘을 사용합니다.
        data.hIcon = unsafe {
            module()
                .and_then(|module| {
                    let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
                    LoadImageW(Some(module), PCWSTR(std::ptr::without_provenance(1)), IMAGE_ICON, width, height, LR_SHARED)
                })
                .map(|handle| HICON(handle.0))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                .unwrap_or_default()
        };
        copy_text(&mut data.szTip, "Citrus Drop: 파일을 끌면서 Shift");
        // SAFETY: 구조체는 호출하는 동안 유효합니다.
        self.visible.set(unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool());
    }

    fn notify(&self, message: &str) {
        if !self.visible.get() {
            return;
        }
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        copy_text(&mut data.szInfoTitle, "Citrus Drop");
        copy_text(&mut data.szInfo, message);
        // SAFETY: 구조체는 호출하는 동안 유효합니다.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    fn show_menu(&self) {
        let Some((x, y)) = cursor() else { return };
        // SAFETY: 메뉴는 이 함수 안에서 만들고 없앱니다. 다른 곳을 클릭하면 닫히도록 먼저 앞으로 가져옵니다.
        let command = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Citrus Drop 열기"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("종료"));
            let _ = SetMenuDefaultItem(menu, MENU_OPEN as u32, 0);
            let _ = SetForegroundWindow(self.window);
            let command =
                TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, x, y, None, self.window, None);
            let _ = PostMessageW(Some(self.window), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            command.0 as usize
        };
        match command {
            MENU_OPEN => post(self.handler, ShellEvent::Reveal),
            MENU_QUIT => post(self.handler, ShellEvent::Quit),
            _ => {}
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: 창 프로시저가 더는 이 값을 참조하지 않도록 연결을 끊은 뒤 정리합니다.
        unsafe {
            if self.visible.get() {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            }
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
        }
    }
}

fn copy_text(target: &mut [u16], text: &str) {
    let limit = target.len() - 1;
    let mut length = 0;
    for character in text.chars() {
        let mut units = [0; 2];
        let units = character.encode_utf16(&mut units);
        if length + units.len() > limit {
            break;
        }
        target[length..length + units.len()].copy_from_slice(units);
        length += units.len();
    }
    target[length] = 0;
}

unsafe extern "system" fn tray_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: Tray::new가 저장한 주소이며 Tray가 사라지기 전에 0으로 지웁니다.
    let tray = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Tray).as_ref() };
    if let Some(tray) = tray {
        match message {
            TRAY_MESSAGE => {
                match lparam.0 as u32 & 0xFFFF {
                    WM_LBUTTONUP => post(tray.handler, ShellEvent::Reveal),
                    WM_RBUTTONUP => tray.show_menu(),
                    _ => {}
                }
                return LRESULT(0);
            }
            REVEAL_MESSAGE => {
                post(tray.handler, ShellEvent::Reveal);
                return LRESULT(0);
            }
            _ if message == tray.taskbar_created => {
                // 탐색기가 다시 시작되면 아이콘을 새로 등록해야 합니다.
                tray.add();
                return LRESULT(0);
            }
            _ => {}
        }
    }
    // SAFETY: 받은 인수를 그대로 전달합니다.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

// ---- 파일 드롭 ----

fn dropped_files(data: Ref<'_, IDataObject>) -> Vec<PathBuf> {
    let Some(data) = data.as_ref() else { return Vec::new() };
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: CF_HDROP을 HGLOBAL로 요청했고, 경로를 복사한 뒤 받은 저장소를 해제합니다.
    let paths = unsafe {
        let Ok(mut medium) = data.GetData(&format) else { return Vec::new() };
        let drop = HDROP(medium.u.hGlobal.0);
        let paths: Vec<PathBuf> = (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|index| {
                let mut buffer = vec![0; DragQueryFileW(drop, index, None) as usize + 1];
                let length = DragQueryFileW(drop, index, Some(&mut buffer)) as usize;
                OsString::from_wide(&buffer[..length]).into()
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        paths
    };
    normalize_files(paths)
}

/// 원본이 옮겨지지 않도록 복사 효과만 사용합니다.
fn set_effect(effect: *mut DROPEFFECT, accept: bool) {
    // SAFETY: OLE가 호출하는 동안 유효한 포인터를 전달합니다.
    if let Some(effect) = unsafe { effect.as_mut() } {
        *effect = if accept && effect.contains(DROPEFFECT_COPY) { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
    }
}

#[implement(IDropTarget)]
struct WindowTarget {
    handler: EventHandler,
    accepted: Cell<bool>,
}

impl IDropTarget_Impl for WindowTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        self.accepted.set(!dropped_files(data).is_empty());
        set_effect(effect, self.accepted.get());
        post(self.handler, ShellEvent::WindowDrag(self.accepted.get()));
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> WinResult<()> {
        set_effect(effect, self.accepted.get());
        Ok(())
    }
    fn DragLeave(&self) -> WinResult<()> {
        post(self.handler, ShellEvent::WindowDrag(false));
        Ok(())
    }
    fn Drop(&self, data: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> WinResult<()> {
        let files = dropped_files(data);
        set_effect(effect, !files.is_empty());
        post(self.handler, ShellEvent::WindowDrag(false));
        if !files.is_empty() {
            post(self.handler, ShellEvent::WindowDrop(files));
        }
        Ok(())
    }
}

// ---- 원형 메뉴 창 ----

struct WheelWindow {
    window: HWND,
    wheel: RefCell<Wheel>,
    visible: Cell<bool>,
    origin: Cell<(i32, i32)>,
    scale: Cell<f32>,
    has_ffmpeg: Rc<Cell<bool>>,
    handler: EventHandler,
}

unsafe extern "system" fn wheel_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: 받은 인수를 그대로 전달합니다.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

impl WheelWindow {
    fn new(handler: EventHandler, has_ffmpeg: Rc<Cell<bool>>) -> WinResult<Rc<Self>> {
        register_class(WHEEL_CLASS, Some(wheel_procedure))?;
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // SAFETY: 등록한 클래스로 숨은 창을 만듭니다. 포커스를 받지 않아 탐색기의 드래그를 끊지 않습니다.
        let window = unsafe {
            CreateWindowExW(style, WHEEL_CLASS, w!("Citrus Drop"), WS_POPUP, 0, 0, 0, 0, None, None, Some(module()?), None)
        }?;
        let result = Rc::new(Self {
            window,
            wheel: RefCell::default(),
            visible: Cell::new(false),
            origin: Cell::default(),
            scale: Cell::new(1.0),
            has_ffmpeg,
            handler,
        });
        let target: IDropTarget = WheelTarget { owner: Rc::downgrade(&result) }.into();
        // SAFETY: 살아 있는 창입니다. 대상은 창보다 먼저 사라지지 않도록 OLE가 참조를 보관합니다.
        unsafe { RegisterDragDrop(window, &target) }?;
        Ok(result)
    }

    fn open(&self) {
        let Some(cursor) = cursor() else { return };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut dpi_x, mut dpi_y) = (96, 96);
        // SAFETY: 지역 변수에 모니터 정보와 배율을 받습니다.
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: cursor.0, y: cursor.1 }, MONITOR_DEFAULTTONEAREST);
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return;
            }
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        }
        let area = info.rcWork;
        self.scale.set(dpi_x as f32 / 96.0);
        self.origin.set(place(cursor, (area.left, area.top, area.right, area.bottom), self.scale.get()));
        *self.wheel.borrow_mut() = Wheel::default();
        if self.paint().is_ok() {
            // SAFETY: 살아 있는 창입니다.
            let _ = unsafe { ShowWindow(self.window, SW_SHOWNOACTIVATE) };
            self.visible.set(true);
        }
    }

    fn hide(&self) {
        // SAFETY: 살아 있는 창입니다.
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        self.visible.set(false);
    }

    fn paint(&self) -> WinResult<()> {
        let pixmap = self.wheel.borrow().render(self.scale.get());
        let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let origin = POINT { x: self.origin.get().0, y: self.origin.get().1 };
        // SAFETY: 비트맵 버퍼의 크기는 폭×높이×4로 pixmap과 같습니다. 만든 GDI 객체는 모두 해제합니다.
        unsafe {
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let target = std::slice::from_raw_parts_mut(bits.cast::<u8>(), pixmap.data().len());
            for (target, source) in target.as_chunks_mut::<4>().0.iter_mut().zip(pixmap.data().as_chunks::<4>().0) {
                target.copy_from_slice(&[source[2], source[1], source[0], source[3]]);
            }
            let context = CreateCompatibleDC(None);
            let previous = SelectObject(context, bitmap.into());
            let result = UpdateLayeredWindow(
                self.window,
                None,
                Some(&origin),
                Some(&SIZE { cx: width, cy: height }),
                Some(context),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(context, previous);
            let _ = DeleteDC(context);
            let _ = DeleteObject(bitmap.into());
            result
        }
    }

    /// 커서 위치의 항목을 강조하고, 그 항목에 놓을 수 있는지 반환합니다.
    fn point_at(&self, point: &POINTL, repaint: bool) -> bool {
        let (x, y) = self.origin.get();
        let logical = |position: i32, origin: i32| (position - origin) as f32 / self.scale.get();
        let changed = self.wheel.borrow_mut().point_at(logical(point.x, x), logical(point.y, y));
        if changed || repaint {
            let _ = self.paint();
        }
        self.wheel.borrow().hover.is_some()
    }

    fn enter(&self, files: Vec<PathBuf>, point: &POINTL) -> bool {
        {
            let mut wheel = self.wheel.borrow_mut();
            wheel.operations = available_operations(&files, self.has_ffmpeg.get());
            wheel.files = files;
            wheel.entered = true;
        }
        self.point_at(point, true)
    }
}

impl Drop for WheelWindow {
    fn drop(&mut self) {
        // SAFETY: 이 값이 만든 창입니다.
        unsafe {
            let _ = RevokeDragDrop(self.window);
            let _ = DestroyWindow(self.window);
        }
    }
}

#[implement(IDropTarget)]
struct WheelTarget {
    owner: std::rc::Weak<WheelWindow>,
}

impl IDropTarget_Impl for WheelTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        let accept = self.owner.upgrade().is_some_and(|owner| owner.enter(dropped_files(data), point));
        set_effect(effect, accept);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, point: &POINTL, effect: *mut DROPEFFECT) -> WinResult<()> {
        set_effect(effect, self.owner.upgrade().is_some_and(|owner| owner.point_at(point, false)));
        Ok(())
    }
    fn DragLeave(&self) -> WinResult<()> {
        if let Some(owner) = self.owner.upgrade() {
            owner.wheel.borrow_mut().hover = None;
            let _ = owner.paint();
        }
        Ok(())
    }
    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> WinResult<()> {
        let Some(owner) = self.owner.upgrade() else { return Ok(()) };
        let accept = owner.enter(dropped_files(data), point);
        set_effect(effect, accept);
        owner.hide();
        let wheel = owner.wheel.borrow();
        if let Some(operation) = wheel.hovered() {
            post(owner.handler, ShellEvent::WheelDrop(wheel.files.clone(), operation.id));
        }
        Ok(())
    }
}

// ---- 기타 ----

/// 이미 실행 중인 앱의 창을 엽니다.
pub fn activate_running_instance() {
    // SAFETY: 고정된 클래스 이름으로 창을 찾아 알림만 보냅니다.
    unsafe {
        if let Ok(window) = FindWindowW(MESSAGE_CLASS, None) {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let _ = AllowSetForegroundWindow(process);
            let _ = PostMessageW(Some(window), REVEAL_MESSAGE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn show_error(message: &str) {
    let message = wide(message);
    // SAFETY: 버퍼는 대화 상자가 닫힐 때까지 살아 있습니다.
    unsafe { MessageBoxW(None, PCWSTR(message.as_ptr()), w!("Citrus Drop"), MB_OK | MB_ICONERROR) };
}

/// 연결된 기본 앱으로 엽니다.
pub fn open_file(path: &Path) -> Result<(), String> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: 버퍼는 호출이 끝날 때까지 살아 있습니다.
    let result = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(path.as_ptr()), None, None, SW_SHOWNORMAL) };
    // 32 이하의 값은 오류입니다.
    if result.0 as usize > 32 { Ok(()) } else { Err(windows::core::Error::from_thread().message()) }
}

/// 작업 표시줄을 제외한 기본 모니터의 높이(논리 픽셀)입니다.
pub fn work_area_height() -> Option<f32> {
    let mut area = RECT::default();
    // SAFETY: 지역 변수에 작업 영역을 받습니다.
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut area).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
            .ok()?;
        Some((area.bottom - area.top) as f32 * 96.0 / GetDpiForSystem().max(96) as f32)
    }
}

/// Windows 설정에서 애니메이션 효과를 껐는지 확인합니다.
pub fn reduce_motion() -> bool {
    let mut animated = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION은 BOOL 하나를 지역 변수에 씁니다.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animated).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && !animated.as_bool()
}

/// 탐색기에서 결과가 있는 폴더를 열고 그 파일을 선택합니다.
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    if !path.exists() {
        return Err("파일을 찾을 수 없습니다. 옮기거나 지웠는지 확인해 주세요.".into());
    }
    // 탐색기는 경로만 따옴표로 묶은 형식을 받습니다. Windows 경로에는 따옴표가 들어갈 수 없습니다.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(drop)
        .map_err(|error| error.to_string())
}
