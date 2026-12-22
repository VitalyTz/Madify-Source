//! Nama-nama Win32 yang dipakai `app` dan `ui`, dikerjakan oleh GTK. Dengan begitu kedua berkas itu
//! tetap sama dengan versi Windows dan pembaruan dari hulu mudah digabungkan.
//!
//! Semua "jendela" kecil (menu, saran, dialog) berada di dalam jendela utama, jadi koordinat
//! layar di sini sama dengan koordinat jendela utama.
#![allow(non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]
use gtk::gdk::{self, prelude::*};
use gtk::prelude::*;
use gtk::{cairo, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::time::Duration;
use windows::Win32::{Foundation::*, Graphics::Gdi::HFONT};

pub const MAIN_ID: usize = 1;
pub const EDIT_ID: usize = 2;
pub const POPUP_ID: usize = 3;
pub const MENU_ID: usize = 4;

pub struct Ui {
    pub win: gtk::Window,
    pub area: gtk::Layout,
    pub edit: gtk::Entry,
    /// GTK hanya menumpuk anak yang punya jendela sendiri; tanpa kotak ini isian alamat tergambar di atas menu.
    pub edit_box: gtk::EventBox,
    pub popup: gtk::DrawingArea,
    pub menu: gtk::DrawingArea,
    pub css: gtk::CssProvider,
}

thread_local! {
    static UI: OnceCell<Ui> = const { OnceCell::new() };
    /// Kotak ketik di dalam dialog.
    static EDITS: RefCell<Vec<(usize, gtk::EventBox, gtk::Entry)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<usize> = const { Cell::new(100) };
    static TIMERS: RefCell<Vec<(usize, glib::SourceId)>> = const { RefCell::new(Vec::new()) };
    /// Ukuran isi jendela, dan letaknya saat tidak diperbesar.
    pub static CLIENT: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    pub static NORMAL: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
    pub static MODS: Cell<gdk::ModifierType> = const { Cell::new(gdk::ModifierType::empty()) };
    /// Aplikasi meminta layar penuh.
    pub static FULL: Cell<bool> = const { Cell::new(false) };
    static FONT_PX: Cell<i32> = const { Cell::new(14) };
    static SCRATCH: RefCell<Option<(cairo::ImageSurface, cairo::Context)>> = const { RefCell::new(None) };
}

pub fn set_ui(u: Ui) {
    let _ = UI.with(|c| c.set(u));
}

pub fn with<R>(f: impl FnOnce(&Ui) -> R) -> Option<R> {
    UI.with(|u| u.get().map(f))
}

fn hwnd(id: usize) -> HWND {
    HWND(id as _)
}

fn id(h: HWND) -> usize {
    h.0 as usize
}

pub fn entry(h: HWND) -> Option<gtk::Entry> {
    match id(h) {
        EDIT_ID => with(|u| u.edit.clone()),
        n => EDITS.with_borrow(|e| e.iter().find(|e| e.0 == n).map(|e| e.2.clone())),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Letakkan anak `area` lalu naikkan ke paling atas.
pub fn place(w: &impl IsA<gtk::Widget>, x: i32, y: i32, width: i32, height: i32) {
    with(|u| {
        w.set_size_request(width.max(1), height.max(1));
        // Dipanggil di setiap kejadian, sedangkan `move_` selalu menata ulang seluruh jendela.
        if at(u, w) != (x, y) {
            u.area.move_(w, x, y);
        }
    });
}

fn at(u: &Ui, w: &impl IsA<gtk::Widget>) -> (i32, i32) {
    let at = |n| u.area.child_property_value(w, n).get::<i32>().unwrap_or(0);
    (at("x"), at("y"))
}

pub fn raise(w: &impl IsA<gtk::Widget>) {
    if let Some(g) = w.window() {
        g.raise();
    }
}

/// Warna dan huruf kotak ketik, bingkai jendela, serta kotak cari.
pub fn restyle() {
    let (fg, bg, _) = crate::app::EDIT_COLORS.get();
    let hex = |c: COLORREF| format!("#{:02x}{:02x}{:02x}", c.0 & 255, c.0 >> 8 & 255, c.0 >> 16 & 255);
    let (px, bar) = (FONT_PX.get(), crate::engine::LOOK.get().1);
    let css = format!(
        "window.madify {{ background: #{bar:06x}; }}\
         entry.madify {{ background: {b}; color: {f}; caret-color: {f}; border: none; border-radius: 0; box-shadow: none; outline: none;\
         min-height: 0; padding: 0 2px; font: {px}px {face}; }}\
         entry.madify selection {{ background: #3b78d8; color: #ffffff; }}\
         entry.cari {{ padding: 6px 12px; border: 1px solid {f}; }}",
        b = hex(bg), f = hex(fg), face = crate::gfx::FACE,
    );
    with(|u| {
        if let Err(e) = u.css.load_from_data(css.as_bytes()) {
            eprintln!("madify: {e}");
        }
    });
}

/// Tempat kursor tetikus di dalam jendela utama.
fn cursor() -> Option<(i32, i32)> {
    with(|u| {
        let w = u.area.bin_window()?;
        let p = w.display().default_seat()?.pointer()?;
        let (_, x, y, _) = w.device_position(&p);
        Some((x, y))
    })?
}

/// Pohon nama yang sama dengan crate `windows`.
pub mod windows {
    pub mod core {
        pub(crate) use super::super::w;
        pub use super::super::{Error, HSTRING};
        pub type Result<T> = std::result::Result<T, Error>;
    }
    pub mod Win32 {
        pub mod Foundation {
            macro_rules! handle {
                ($($n:ident)*) => {$(
                    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
                    pub struct $n(pub *mut std::ffi::c_void);
                    impl Default for $n {
                        fn default() -> Self {
                            Self(std::ptr::null_mut())
                        }
                    }
                )*};
            }
            pub(crate) use handle;
            handle!(HWND HINSTANCE);
            #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
            pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
            #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
            pub struct POINT { pub x: i32, pub y: i32 }
            #[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
            pub struct COLORREF(pub u32);
            pub struct WPARAM(pub usize);
            pub struct LPARAM(pub isize);
            #[derive(Default)]
            pub struct FILETIME { pub dwLowDateTime: u32, pub dwHighDateTime: u32 }
            #[derive(Default)]
            pub struct SYSTEMTIME { pub wYear: u16, pub wMonth: u16, pub wDayOfWeek: u16, pub wDay: u16, pub wHour: u16, pub wMinute: u16 }
            pub struct BOOL(pub bool);
            impl BOOL {
                pub fn as_bool(&self) -> bool {
                    self.0
                }
            }
        }
        pub mod Graphics {
            pub mod Gdi {
                use super::super::Foundation::*;
                handle!(HDC HFONT HBRUSH HMONITOR);
                #[derive(Default)]
                pub struct MONITORINFO { pub cbSize: u32, pub rcMonitor: RECT, pub rcWork: RECT }
                pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
                pub use crate::sys::{ClientToScreen, CreateSolidBrush, DeleteObject, GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, ReleaseDC, ScreenToClient};
            }
            pub mod Dwm {
                pub const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
                pub const DWMWCP_ROUND: u32 = 2;
                pub use crate::sys::DwmSetWindowAttribute;
            }
        }
        pub mod Globalization {
            pub struct ENUM_DATE_FORMATS_FLAGS(pub u32);
            pub const DATE_LONGDATE: ENUM_DATE_FORMATS_FLAGS = ENUM_DATE_FORMATS_FLAGS(2);
            pub use crate::sys::GetDateFormatEx;
        }
        pub mod System {
            pub mod SystemInformation {
                pub use crate::sys::GetLocalTime;
            }
            pub mod Time {
                pub use crate::sys::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
            }
        }
        pub mod UI {
            pub mod Shell {
                pub use crate::sys::ShellExecuteW;
            }
            pub mod Controls {
                pub use crate::sys::SetWindowTheme;
            }
            pub mod Input {
                pub mod KeyboardAndMouse {
                    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
                    pub struct VIRTUAL_KEY(pub u16);
                    macro_rules! keys {
                        ($($n:ident $v:literal)*) => {$( pub const $n: VIRTUAL_KEY = VIRTUAL_KEY($v); )*};
                    }
                    keys! {
                        VK_TAB 0x09 VK_RETURN 0x0D VK_SHIFT 0x10 VK_CONTROL 0x11 VK_MENU 0x12 VK_ESCAPE 0x1B VK_SPACE 0x20
                        VK_PRIOR 0x21 VK_NEXT 0x22 VK_HOME 0x24 VK_LEFT 0x25 VK_UP 0x26 VK_RIGHT 0x27 VK_DOWN 0x28
                        VK_B 0x42 VK_D 0x44 VK_E 0x45 VK_H 0x48 VK_J 0x4A VK_K 0x4B VK_L 0x4C VK_N 0x4E VK_O 0x4F
                        VK_P 0x50 VK_R 0x52 VK_T 0x54 VK_W 0x57 VK_F4 0x73 VK_F5 0x74 VK_F6 0x75 VK_F11 0x7A VK_OEM_COMMA 0xBC
                    }
                    pub use crate::sys::{GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus};
                }
            }
            pub mod WindowsAndMessaging {
                use super::super::Foundation::*;
                #[derive(Clone, Copy)]
                pub struct WINDOW_STYLE(pub u32);
                impl std::ops::BitOr for WINDOW_STYLE {
                    type Output = Self;
                    fn bitor(self, o: Self) -> Self {
                        Self(self.0 | o.0)
                    }
                }
                pub struct WINDOW_EX_STYLE(pub u32);
                pub struct HMENU;
                #[derive(Clone, Copy, PartialEq)]
                pub struct SHOW_WINDOW_CMD(pub i32);
                #[derive(Clone, Copy, Default)]
                pub struct PLACEMENT_FLAGS(pub u32);
                impl PLACEMENT_FLAGS {
                    pub fn contains(&self, o: Self) -> bool {
                        self.0 & o.0 == o.0
                    }
                }
                #[derive(Clone, Copy, Default)]
                pub struct WINDOWPLACEMENT { pub length: u32, pub flags: PLACEMENT_FLAGS, pub showCmd: u32, pub rcNormalPosition: RECT }
                pub const WPF_RESTORETOMAXIMIZED: PLACEMENT_FLAGS = PLACEMENT_FLAGS(2);
                pub const SW_HIDE: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(0);
                pub const SW_SHOWNORMAL: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(1);
                pub const SW_SHOWMINIMIZED: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(2);
                pub const SW_SHOWMAXIMIZED: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(3);
                pub const SW_MAXIMIZE: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(3);
                pub const SW_SHOW: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(5);
                pub const SW_MINIMIZE: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(6);
                pub const SW_SHOWNA: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(8);
                pub const SW_RESTORE: SHOW_WINDOW_CMD = SHOW_WINDOW_CMD(9);
                pub const WS_CHILD: WINDOW_STYLE = WINDOW_STYLE(0x4000_0000);
                pub const WS_VISIBLE: WINDOW_STYLE = WINDOW_STYLE(0x1000_0000);
                pub const WS_POPUP: WINDOW_STYLE = WINDOW_STYLE(0x8000_0000);
                pub const WS_OVERLAPPEDWINDOW: WINDOW_STYLE = WINDOW_STYLE(0x00cf_0000);
                pub const WS_EX_TOOLWINDOW: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x80);
                pub const ES_AUTOHSCROLL: i32 = 0x80;
                pub const HWND_TOP: HWND = HWND(std::ptr::null_mut());
                pub const SWP_NOSIZE: u32 = 0x1;
                pub const SWP_NOMOVE: u32 = 0x2;
                pub const SWP_NOZORDER: u32 = 0x4;
                pub const SWP_NOACTIVATE: u32 = 0x10;
                pub const SWP_FRAMECHANGED: u32 = 0x20;
                pub const SWP_SHOWWINDOW: u32 = 0x40;
                pub const GWL_STYLE: i32 = -16;
                pub const GWLP_HINSTANCE: i32 = -6;
                pub const WM_SETTEXT: u32 = 0x0C;
                pub const WM_SETFONT: u32 = 0x30;
                pub const WM_APP: u32 = 0x8000;
                pub const MB_OK: u32 = 0;
                pub const MB_ICONINFORMATION: u32 = 0x40;
                pub use crate::sys::{
                    CreateWindowExW, DestroyWindow, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement,
                    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible, IsZoomed, KillTimer, MessageBoxW, PostMessageW,
                    SendMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos, SetWindowTextW, ShowWindow,
                };
            }
        }
    }
}

/// Pegangan mesin web dengan nama aslinya di WebView2.
pub mod webview2_com {
    pub mod Microsoft {
        pub mod Web {
            pub mod WebView2 {
                pub mod Win32 {
                    pub use crate::engine::{Ctl as ICoreWebView2Controller, DlOp as ICoreWebView2DownloadOperation};
                }
            }
        }
    }
}

use windows::Win32::{Globalization::ENUM_DATE_FORMATS_FLAGS, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

#[derive(Clone, Debug)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type PCWSTR = &'static str;
macro_rules! w {
    ($s:literal) => {
        $s
    };
}
pub(crate) use w;

/// Teks UTF-16 yang diakhiri nol.
pub struct HSTRING(Vec<u16>);
impl HSTRING {
    pub fn from_wide(v: &[u16]) -> Self {
        Self(v.iter().copied().chain([0]).collect())
    }
    pub fn as_ptr(&self) -> *const u16 {
        self.0.as_ptr()
    }
}
impl From<&str> for HSTRING {
    fn from(s: &str) -> Self {
        Self(wide(s))
    }
}
impl From<String> for HSTRING {
    fn from(s: String) -> Self {
        Self(wide(&s))
    }
}
impl From<&std::path::Path> for HSTRING {
    fn from(p: &std::path::Path) -> Self {
        Self(wide(&p.to_string_lossy()))
    }
}
impl std::fmt::Display for HSTRING {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&String::from_utf16_lossy(&self.0[..self.0.len() - 1]))
    }
}

type Res<T> = windows::core::Result<T>;

// ---- pesan dan timer ----

/// Boleh dipanggil dari thread mana pun; pesannya sampai lewat putaran utama GTK.
pub unsafe fn PostMessageW(_h: Option<HWND>, msg: u32, _w: WPARAM, _l: LPARAM) -> Res<()> {
    glib::idle_add_full(glib::Priority::DEFAULT, move || {
        crate::os::message(msg);
        glib::ControlFlow::Break
    });
    Ok(())
}

pub unsafe fn SetTimer(_h: Option<HWND>, id: usize, ms: u32, _f: Option<()>) -> usize {
    let _ = KillTimer(None, id);
    let s = glib::timeout_add_local(Duration::from_millis(ms as u64), move || {
        crate::os::timer(id);
        glib::ControlFlow::Continue
    });
    TIMERS.with_borrow_mut(|t| t.push((id, s)));
    id
}

pub unsafe fn KillTimer(_h: Option<HWND>, id: usize) -> Res<()> {
    let old = TIMERS.with_borrow_mut(|t| t.iter().position(|t| t.0 == id).map(|i| t.remove(i)));
    if let Some((_, s)) = old {
        s.remove();
    }
    Ok(())
}

// ---- jendela ----

pub unsafe fn CreateWindowExW(
    _ex: WINDOW_EX_STYLE, class: &str, _title: Option<&str>, _style: WINDOW_STYLE, x: i32, y: i32, w: i32, h: i32,
    _parent: Option<HWND>, _menu: Option<HMENU>, _inst: Option<HINSTANCE>, _param: Option<*const std::ffi::c_void>,
) -> Res<HWND> {
    if class != "EDIT" {
        return Err(Error("jendela ini hanya ada di Windows".into()));
    }
    let (b, e) = (gtk::EventBox::new(), gtk::Entry::new());
    e.style_context().add_class("madify");
    e.set_width_chars(1);
    b.add(&e);
    let n = NEXT.replace(NEXT.get() + 1);
    e.connect_focus_out_event(|_, _| {
        crate::app::post(crate::app::Ev::PopBlur);
        glib::Propagation::Proceed
    });
    // Letaknya relatif terhadap menu, yang baru dipasang sesudah ini; lihat SetWindowPos.
    b.set_size_request(w, h);
    with(|u| u.area.put(&b, x, y));
    EDITS.with_borrow_mut(|v| v.push((n, b, e)));
    Ok(hwnd(n))
}

pub unsafe fn DestroyWindow(h: HWND) -> Res<()> {
    if id(h) == MAIN_ID {
        crate::os::quit();
        return Ok(());
    }
    let old = EDITS.with_borrow_mut(|v| v.iter().position(|e| e.0 == id(h)).map(|i| v.remove(i)));
    if let Some((_, b, _)) = old {
        with(|u| u.area.remove(&b));
    }
    Ok(())
}

pub unsafe fn SetWindowPos(h: HWND, _after: Option<HWND>, x: i32, y: i32, w: i32, he: i32, flags: u32) -> Res<()> {
    match id(h) {
        EDIT_ID => {
            with(|u| place(&u.edit_box, x, y, w, he));
        }
        POPUP_ID | MENU_ID => {
            with(|u| {
                let p = if id(h) == MENU_ID { &u.menu } else { &u.popup };
                place(p, x, y, w, he);
                if flags & SWP_SHOWWINDOW != 0 {
                    p.show();
                    raise(p);
                }
            });
            if id(h) == MENU_ID {
                // Kotak ketik dialog dibuat dengan letak di dalam menu; geser ke letak menu yang sebenarnya.
                EDITS.with_borrow(|v| {
                    for (_, b, _) in v {
                        with(|u| {
                            let (bx, by) = at(u, b);
                            u.area.move_(b, bx + x, by + y);
                        });
                        b.show_all();
                        raise(b);
                    }
                });
            }
        }
        _ => {}
    }
    Ok(())
}

pub unsafe fn ShowWindow(h: HWND, how: SHOW_WINDOW_CMD) -> BOOL {
    with(|u| match id(h) {
        MAIN_ID => match how {
            SW_MINIMIZE => u.win.iconify(),
            SW_MAXIMIZE => u.win.maximize(),
            _ => u.win.unmaximize(),
        },
        EDIT_ID => u.edit_box.set_visible(how != SW_HIDE),
        POPUP_ID => u.popup.set_visible(how != SW_HIDE),
        MENU_ID => {
            // Kotak ketik dialog dibuang lebih dulu, jadi fokusnya bisa sudah kosong.
            let had = GetForegroundWindow() == h || GetFocus() == HWND::default();
            u.menu.set_visible(how != SW_HIDE);
            if how == SW_HIDE && had {
                u.area.grab_focus();
                crate::app::post(crate::app::Ev::Focus);
            }
        }
        _ => {}
    });
    BOOL(true)
}

pub unsafe fn IsWindowVisible(h: HWND) -> BOOL {
    BOOL(entry(h).is_some_and(|e| WidgetExt::is_visible(&e)))
}

pub unsafe fn IsZoomed(_h: HWND) -> BOOL {
    BOOL(with(|u| u.win.is_maximized()).unwrap_or(false))
}

pub unsafe fn GetClientRect(h: HWND, r: &mut RECT) -> Res<()> {
    let size = |w: &gtk::DrawingArea| (w.allocated_width(), w.allocated_height());
    let (w, h) = match id(h) {
        POPUP_ID => with(|u| size(&u.popup)).unwrap_or_default(),
        MENU_ID => with(|u| size(&u.menu)).unwrap_or_default(),
        _ => CLIENT.get(),
    };
    *r = RECT { left: 0, top: 0, right: w, bottom: h };
    Ok(())
}

pub unsafe fn GetWindowRect(h: HWND, r: &mut RECT) -> Res<()> {
    GetClientRect(h, r)
}

pub unsafe fn ClientToScreen(_h: HWND, _p: &mut POINT) -> BOOL {
    BOOL(true)
}

pub unsafe fn ScreenToClient(_h: HWND, _p: &mut POINT) -> BOOL {
    BOOL(true)
}

pub unsafe fn MonitorFromWindow(_h: HWND, _f: u32) -> HMONITOR {
    HMONITOR::default()
}

/// Menu tidak bisa keluar dari jendela utama, jadi "monitornya" adalah jendela itu sendiri.
pub unsafe fn GetMonitorInfoW(_m: HMONITOR, i: &mut MONITORINFO) -> BOOL {
    let _ = GetClientRect(hwnd(MAIN_ID), &mut i.rcWork);
    i.rcMonitor = i.rcWork;
    BOOL(true)
}

pub unsafe fn GetCursorPos(p: &mut POINT) -> Res<()> {
    let (x, y) = cursor().ok_or_else(|| Error("tidak ada tetikus".into()))?;
    *p = POINT { x, y };
    Ok(())
}

pub unsafe fn GetWindowLongPtrW(_h: HWND, _i: i32) -> isize {
    WS_OVERLAPPEDWINDOW.0 as isize
}

/// Melepas gaya jendela biasa berarti layar penuh, seperti yang dilakukan `apply_fullscreen`.
pub unsafe fn SetWindowLongPtrW(_h: HWND, _i: i32, v: isize) -> isize {
    let full = v & WS_OVERLAPPEDWINDOW.0 as isize == 0;
    FULL.set(full);
    with(|u| if full { u.win.fullscreen() } else { u.win.unfullscreen() });
    0
}

pub unsafe fn GetWindowPlacement(_h: HWND, p: &mut WINDOWPLACEMENT) -> Res<()> {
    let big = IsZoomed(hwnd(MAIN_ID)).as_bool();
    p.showCmd = if big { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL }.0 as u32;
    p.rcNormalPosition = NORMAL.get();
    Ok(())
}

/// Pengelola jendela mengembalikan letaknya sendiri setelah layar penuh.
pub unsafe fn SetWindowPlacement(_h: HWND, _p: &WINDOWPLACEMENT) -> Res<()> {
    Ok(())
}

pub unsafe fn DwmSetWindowAttribute(_h: HWND, _a: u32, _v: *const std::ffi::c_void, _n: u32) -> Res<()> {
    Ok(())
}

// ---- fokus dan papan ketik ----

pub unsafe fn GetFocus() -> HWND {
    let f = with(|u| u.win.focused_widget().map(|f| {
        let is = |w: &gtk::Widget| w == &f;
        if is(u.edit.upcast_ref()) {
            EDIT_ID
        } else if is(u.menu.upcast_ref()) {
            MENU_ID
        } else if is(u.area.upcast_ref()) {
            MAIN_ID
        } else {
            EDITS.with_borrow(|v| v.iter().find(|e| is(e.2.upcast_ref())).map_or(0, |e| e.0))
        }
    }));
    hwnd(f.flatten().unwrap_or(0))
}

pub unsafe fn SetFocus(h: Option<HWND>) -> Res<HWND> {
    let h = h.unwrap_or_default();
    match entry(h) {
        Some(e) => e.grab_focus_without_selecting(),
        None => {
            with(|u| match id(h) {
                MENU_ID => u.menu.grab_focus(),
                _ => u.area.grab_focus(),
            });
        }
    }
    Ok(h)
}

/// Menu, selama fokus ada di menu atau di kotak ketiknya; selain itu jendela utama.
pub unsafe fn GetForegroundWindow() -> HWND {
    let f = id(GetFocus());
    let active = with(|u| u.win.is_active() && u.menu.get_visible()).unwrap_or(false);
    hwnd(if active && (f == MENU_ID || f >= 100) { MENU_ID } else { MAIN_ID })
}

pub unsafe fn SetForegroundWindow(_h: HWND) -> BOOL {
    BOOL(true)
}

/// Klik di luar menu ditangani di `main`, jadi tidak perlu tangkapan tetikus.
pub unsafe fn SetCapture(h: HWND) -> HWND {
    h
}

pub unsafe fn ReleaseCapture() -> Res<()> {
    Ok(())
}

/// Tombol pengubah dari kejadian papan ketik yang sedang ditangani.
pub unsafe fn GetKeyState(vk: i32) -> i16 {
    let m = match vk {
        0x10 => gdk::ModifierType::SHIFT_MASK,
        0x11 => gdk::ModifierType::CONTROL_MASK,
        _ => gdk::ModifierType::MOD1_MASK,
    };
    if MODS.get().contains(m) { -1 } else { 0 }
}

// ---- teks ----

pub unsafe fn SendMessageW(h: HWND, msg: u32, w: Option<WPARAM>, l: Option<LPARAM>) -> isize {
    let (Some(e), l) = (entry(h), l.map_or(0, |l| l.0)) else { return 0 };
    let w = w.map_or(0, |w| w.0);
    match msg {
        0x00B1 => e.select_region(w as i32, l as i32),
        WM_SETTEXT if l != 0 => {
            // Aman: pemanggil mengirim teks yang diakhiri nol, sesuai arti pesan ini di Windows.
            let p = l as *const u16;
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            e.set_text(&String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
        }
        WM_SETFONT if id(h) == EDIT_ID => {
            FONT_PX.set(crate::gfx::font_px(HFONT(w as _)));
            restyle();
        }
        _ => {}
    }
    0
}

fn text_of(h: HWND) -> String {
    match entry(h) {
        Some(e) => e.text().into(),
        None => with(|u| u.win.title()).flatten().map(Into::into).unwrap_or_default(),
    }
}

pub unsafe fn GetWindowTextLengthW(h: HWND) -> i32 {
    text_of(h).encode_utf16().count() as i32
}

pub unsafe fn GetWindowTextW(h: HWND, buf: &mut [u16]) -> i32 {
    let mut n = 0;
    for c in text_of(h).encode_utf16().take(buf.len().saturating_sub(1)) {
        buf[n] = c;
        n += 1;
    }
    n as i32
}

pub unsafe fn SetWindowTextW(h: HWND, s: &HSTRING) -> Res<()> {
    match entry(h) {
        Some(e) => e.set_text(&s.to_string()),
        None => {
            with(|u| u.win.set_title(&s.to_string()));
        }
    }
    Ok(())
}

pub unsafe fn SetWindowTheme(_h: HWND, _t: PCWSTR, _l: Option<&str>) -> Res<()> {
    restyle();
    Ok(())
}

pub unsafe fn MessageBoxW(_h: Option<HWND>, t: &HSTRING, title: PCWSTR, _f: u32) -> i32 {
    let win = with(|u| u.win.clone());
    let d = gtk::MessageDialog::new(win.as_ref(), gtk::DialogFlags::MODAL, gtk::MessageType::Info, gtk::ButtonsType::Ok, &t.to_string());
    d.set_title(title);
    d.run();
    d.close();
    1
}

// ---- gambar ----

/// Gambar ulang satu jendela. Halaman web yang menutupi jendela utama dilewati supaya tidak ikut digambar.
pub unsafe fn InvalidateRect(h: Option<HWND>, _r: Option<*const RECT>, _erase: bool) -> BOOL {
    with(|u| match id(h.unwrap_or_default()) {
        POPUP_ID => u.popup.queue_draw(),
        MENU_ID => u.menu.queue_draw(),
        MAIN_ID => {
            let (w, h) = CLIENT.get();
            let r = cairo::Region::create_rectangle(&cairo::RectangleInt::new(0, 0, w, h));
            if let Some(a) = crate::engine::visible().filter(|v| v.is_mapped()).map(|v| v.allocation()) {
                let _ = r.subtract_rectangle(&cairo::RectangleInt::new(a.x(), a.y(), a.width(), a.height()));
            }
            u.area.queue_draw_region(&r);
        }
        _ => {}
    });
    BOOL(true)
}

/// Kanvas kecil untuk mengukur teks di luar penggambaran.
pub unsafe fn GetDC(_h: Option<HWND>) -> HDC {
    SCRATCH.with_borrow_mut(|s| {
        let (_, c) = s.get_or_insert_with(|| {
            let i = cairo::ImageSurface::create(cairo::Format::Rgb24, 1, 1).expect("memori habis");
            let c = cairo::Context::new(&i).expect("memori habis");
            (i, c)
        });
        HDC(c.to_raw_none() as _)
    })
}

pub unsafe fn ReleaseDC(_h: Option<HWND>, _d: HDC) -> i32 {
    1
}

pub unsafe fn CreateSolidBrush(_c: COLORREF) -> HBRUSH {
    HBRUSH::default()
}

pub unsafe fn DeleteObject(_o: HBRUSH) -> BOOL {
    BOOL(true)
}

// ---- waktu ----

fn stamp(d: &glib::DateTime) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: d.year() as u16, wMonth: d.month() as u16, wDayOfWeek: (d.day_of_week() % 7) as u16, wDay: d.day_of_month() as u16,
        wHour: d.hour() as u16, wMinute: d.minute() as u16,
    }
}

pub unsafe fn GetLocalTime() -> SYSTEMTIME {
    glib::DateTime::now_local().map(|d| stamp(&d)).unwrap_or_default()
}

pub unsafe fn FileTimeToSystemTime(f: &FILETIME, t: &mut SYSTEMTIME) -> Res<()> {
    let ticks = (f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64;
    let d = glib::DateTime::from_unix_utc(ticks / 10_000_000 - 11_644_473_600).map_err(|e| Error(e.to_string()))?;
    *t = stamp(&d);
    Ok(())
}

pub unsafe fn SystemTimeToTzSpecificLocalTime(_z: Option<()>, t: &SYSTEMTIME, l: &mut SYSTEMTIME) -> Res<()> {
    let d = glib::DateTime::from_utc(t.wYear as i32, t.wMonth as i32, t.wDay as i32, t.wHour as i32, t.wMinute as i32, 0.0)
        .and_then(|d| d.to_local())
        .map_err(|e| Error(e.to_string()))?;
    *l = stamp(&d);
    Ok(())
}

/// `w!("…")` atau `None`, seperti di crate `windows`.
pub trait Pattern {}
impl Pattern for PCWSTR {}
impl Pattern for Option<PCWSTR> {}

/// Tanggal dalam bahasa aplikasi; locale sistem sering tidak punya keempatnya.
pub unsafe fn GetDateFormatEx(
    loc: &HSTRING, f: ENUM_DATE_FORMATS_FLAGS, t: Option<&SYSTEMTIME>, _p: impl Pattern, buf: Option<&mut [u16; 128]>, _c: Option<&str>,
) -> i32 {
    let (Some(t), Some(buf)) = (t, buf) else { return 0 };
    let s = date(&loc.to_string()[..2], t, f.0 == 0);
    let v = wide(&s);
    buf[..v.len()].copy_from_slice(&v);
    v.len() as i32
}

fn date(lang: &str, t: &SYSTEMTIME, short: bool) -> String {
    let (days, months) = match lang {
        "id" => ("Minggu Senin Selasa Rabu Kamis Jumat Sabtu", "Januari Februari Maret April Mei Juni Juli Agustus September Oktober November Desember"),
        "es" => ("domingo lunes martes miércoles jueves viernes sábado", "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre"),
        _ => ("Sunday Monday Tuesday Wednesday Thursday Friday Saturday", "January February March April May June July August September October November December"),
    };
    let (d, y, n) = (t.wDay, t.wYear, t.wMonth);
    let day = days.split(' ').nth(t.wDayOfWeek as usize).unwrap_or("");
    let month = months.split(' ').nth((n as usize).saturating_sub(1)).unwrap_or("");
    match (lang, short) {
        ("zh", true) => format!("{n}月{d}日"),
        ("zh", false) => format!("{y}年{n}月{d}日"),
        (_, true) => format!("{d} {}", month.chars().take(3).collect::<String>()),
        ("id", _) => format!("{day}, {d} {month} {y}"),
        ("es", _) => format!("{day}, {d} de {month} de {y}"),
        _ => format!("{day}, {month} {d}, {y}"),
    }
}

/// Buka berkas atau alamat dengan aplikasi bawaan sistem.
pub unsafe fn ShellExecuteW(_h: Option<HWND>, _verb: PCWSTR, what: &HSTRING, _a: Option<&str>, _d: Option<&str>, _s: SHOW_WINDOW_CMD) {
    crate::shell::open(&what.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanggal() {
        let t = SYSTEMTIME { wYear: 2026, wMonth: 12, wDayOfWeek: 2, wDay: 22, wHour: 0, wMinute: 0 };
        assert_eq!(date("en", &t, false), "Tuesday, December 22, 2026");
        assert_eq!(date("es", &t, false), "martes, 22 de diciembre de 2026");
        assert_eq!(date("id", &t, true), "22 Des");
        assert_eq!(date("zh", &t, true), "12月22日");
    }

    #[test]
    fn waktu_berkas() {
        let ticks = (1_700_000_000u64 + 11_644_473_600) * 10_000_000;
        let mut t = SYSTEMTIME::default();
        unsafe { FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut t).unwrap() };
        assert_eq!((t.wYear, t.wMonth, t.wDay, t.wDayOfWeek, t.wHour, t.wMinute), (2023, 11, 14, 2, 22, 13));
    }

    #[test]
    fn teks_lebar() {
        assert_eq!(HSTRING::from("é 中 😀").to_string(), "é 中 😀");
        assert_eq!(HSTRING::from_wide(&[65, 66]).to_string(), "AB");
    }
}
