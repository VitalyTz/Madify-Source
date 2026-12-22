//! Jendela utama di Linux: GTK 3, tanpa bingkai bawaan. Isinya digambar `app` dan `ui`.
use crate::app::{self, dispatch, drain, key_to_cmd, post, App, Cmd, Ev, APP, MAIN, SETTING_TEXT};
use crate::sys::windows::Win32::{Foundation::*, Graphics::Gdi::HDC, UI::Input::KeyboardAndMouse::*, UI::WindowsAndMessaging::*};
use crate::sys::{self, Ui, CLIENT, EDIT_ID, FULL, MAIN_ID, MENU_ID, MODS, NORMAL, POPUP_ID};
use crate::{engine, lang, store};
use gtk::gdk::{self, prelude::*, EventMask, EventType, WindowState};
use gtk::glib::{self, Propagation};
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
use webkit2gtk::{FindControllerExt, FindOptions, WebViewExt};

pub const EXTWIN: &str = "";
/// Tepi jendela yang bisa ditarik untuk mengubah ukuran.
const EDGE: u32 = 4;
const FIND_W: i32 = 260;

thread_local! {
    /// Tempat bar tab ditekan, sampai jelas apakah ini klik atau geseran.
    static GRIP: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
    static FIND: RefCell<Option<(gtk::EventBox, gtk::Entry)>> = const { RefCell::new(None) };
    static DARK: Cell<bool> = const { Cell::new(false) };
}

pub fn main() {
    let mut private = false;
    let mut url = None;
    for a in std::env::args().skip(1) {
        if a == "--private" {
            private = true;
        } else if !a.starts_with("--") {
            // Berkas dengan alamat relatif: jendela yang sudah terbuka punya folder kerja sendiri.
            url = Some(Path::new(&a).canonicalize().map_or(a.clone(), |p| p.to_string_lossy().into_owned()));
        }
    }
    // Harus dipasang sebelum ada thread atau proses mesin.
    if engine::old_cpu() {
        std::env::set_var("JSC_useWasm", "0");
    }
    let dir = store::data_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return fatal(&format!("Folder data tidak bisa dibuat:\n{}\n\n{e}", dir.display()));
    }
    // Satu jendela biasa per folder data, supaya riwayat tidak saling menimpa.
    let sock = dir.join("madify.sock");
    if !private {
        if hand_over(&sock, url.as_deref()) {
            return;
        }
        listen(&sock);
    }
    glib::set_prgname(Some("madify"));
    if let Err(e) = gtk::init() {
        return eprintln!("Madify: {e}");
    }
    run(dir, private, url);
    if !private {
        let _ = std::fs::remove_file(&sock);
    }
}

fn fatal(t: &str) {
    eprintln!("Madify: {t}");
    if gtk::init().is_ok() {
        gtk::MessageDialog::new(None::<&gtk::Window>, gtk::DialogFlags::MODAL, gtk::MessageType::Error, gtk::ButtonsType::Ok, t).run();
    }
}

/// Serahkan alamat ke jendela yang sudah terbuka.
fn hand_over(sock: &Path, url: Option<&str>) -> bool {
    let Ok(mut s) = UnixStream::connect(sock) else { return false };
    s.write_all(url.unwrap_or("").as_bytes()).is_ok()
}

fn listen(sock: &Path) {
    let _ = std::fs::remove_file(sock); // sisa proses yang mati mendadak
    let l = match UnixListener::bind(sock) {
        Ok(l) => l,
        Err(e) => return eprintln!("Madify: {}: {e}", sock.display()),
    };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut t = String::new();
            if s.take(8192).read_to_string(&mut t).is_err() {
                continue;
            }
            glib::idle_add_full(glib::Priority::DEFAULT, move || {
                if !t.is_empty() {
                    dispatch(Ev::Go(std::mem::take(&mut t)));
                }
                sys::with(|u| u.win.present());
                glib::ControlFlow::Break
            });
        }
    });
}

/// Pesan dari `PostMessageW`.
pub fn message(msg: u32) {
    match msg {
        app::WM_DRAIN => drain(),
        app::WM_SCENE => dispatch(Ev::SceneReady),
        app::WM_LOGIN => dispatch(Ev::LoginDone),
        app::WM_UPDATE => dispatch(Ev::Update),
        app::WM_EXT => dispatch(Ev::ExtMsg),
        _ => {}
    }
}

pub fn timer(id: usize) {
    dispatch(match id {
        2 => Ev::Anim,
        3 => Ev::DlTick,
        4 => Ev::Peek,
        _ => Ev::Tick,
    });
}

/// Tutup semua halaman lalu keluar dari putaran utama.
pub fn quit() {
    drop(APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take())));
    gtk::main_quit();
}

fn theme_dark() -> bool {
    let name = gtk::Settings::default().and_then(|s| s.gtk_theme_name());
    name.is_some_and(|n| n.to_lowercase().contains("dark"))
}

/// Benar bila tema sistem gelap. Dibaca sebelum Madify mengubah setelan GTK-nya sendiri.
pub fn system_dark() -> bool {
    DARK.get() || theme_dark()
}

/// Samakan bingkai jendela, dialog GTK, dan halaman web dengan tema aplikasi.
pub unsafe fn frame_mode(_h: HWND, dark: bool, _bar: u32) {
    if let Some(s) = gtk::Settings::default() {
        s.set_gtk_application_prefer_dark_theme(dark);
    }
}

/// Dialog pilih gambar untuk wallpaper.
pub fn pick_image(_owner: HWND) -> Option<PathBuf> {
    let win = sys::with(|u| u.win.clone());
    let d = gtk::FileChooserNative::new(Some(lang::tr("Pilih wallpaper")), win.as_ref(), gtk::FileChooserAction::Open, None, None);
    let f = gtk::FileFilter::new();
    f.set_name(Some("JPG, PNG, BMP"));
    ["image/jpeg", "image/png", "image/bmp"].iter().for_each(|m| f.add_mime_type(m));
    d.add_filter(f);
    if d.run() == gtk::ResponseType::Accept { d.filename() } else { None }
}

fn dc(c: &gtk::cairo::Context) -> HDC {
    HDC(c.to_raw_none() as _)
}

fn run(dir: PathBuf, private: bool, url: Option<String>) {
    DARK.set(gtk::Settings::default().is_some_and(|s| s.is_gtk_application_prefer_dark_theme()));
    gtk::Window::set_default_icon_name("madify");
    let ui = Ui {
        win: gtk::Window::new(gtk::WindowType::Toplevel),
        area: gtk::Layout::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>),
        edit: gtk::Entry::new(),
        edit_box: gtk::EventBox::new(),
        popup: gtk::DrawingArea::new(),
        menu: gtk::DrawingArea::new(),
        css: gtk::CssProvider::new(),
    };
    let (win, area) = (ui.win.clone(), ui.area.clone());
    win.set_decorated(false);
    win.style_context().add_class("madify");
    win.set_size_request(480, 360);
    if let Some(s) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(&s, &ui.css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
    ui.edit.style_context().add_class("madify");
    ui.edit.set_width_chars(1);
    ui.edit.show();
    ui.edit_box.add(&ui.edit);
    ui.edit_box.set_no_show_all(true);
    area.set_can_focus(true);
    area.add_events(
        EventMask::BUTTON_PRESS_MASK | EventMask::BUTTON_RELEASE_MASK | EventMask::POINTER_MOTION_MASK | EventMask::LEAVE_NOTIFY_MASK
            | EventMask::SCROLL_MASK | EventMask::SMOOTH_SCROLL_MASK,
    );
    ui.menu.set_can_focus(true);
    for p in [&ui.popup, &ui.menu] {
        p.add_events(EventMask::BUTTON_PRESS_MASK | EventMask::BUTTON_RELEASE_MASK | EventMask::POINTER_MOTION_MASK);
        p.set_no_show_all(true);
        area.put(p, 0, 0);
    }
    area.put(&ui.edit_box, 0, 0);
    win.add(&area);
    hook(&ui);
    make_find(&area);

    // Layar netbook lebih kecil daripada ukuran bawaan: langsung diperbesar.
    let work = gdk::Display::default().and_then(|d| d.primary_monitor().or_else(|| d.monitor(0))).map(|m| m.workarea());
    let (sw, sh) = work.map_or((1200, 780), |w| (w.width(), w.height()));
    let (mut w, mut h) = (1200.min(sw), 780.min(sh));
    let mut big = sw < 1240 || sh < 820;
    let place = store::load::<store::Place>(&dir, "jendela.json");
    if let Some(p) = place.filter(|p| p.2 - p.0 >= 480 && p.3 - p.1 >= 360) {
        (w, h) = ((p.2 - p.0).min(sw), (p.3 - p.1).min(sh));
        big = p.4;
        // Monitornya bisa saja sudah dicabut: bilah atas harus tetap terjangkau.
        if work.is_some_and(|r| p.0 >= r.x() && p.1 >= r.y() && p.0 + 200 < r.x() + r.width() && p.1 + 40 < r.y() + r.height()) {
            win.move_(p.0, p.1);
        }
        NORMAL.set(RECT { left: p.0, top: p.1, right: p.2, bottom: p.3 });
    }
    win.set_default_size(w, h);
    if big {
        win.maximize();
    }
    CLIENT.set(if big { (sw, sh) } else { (w, h) });

    sys::set_ui(ui);
    let hwnd = |n: usize| HWND(n as _);
    MAIN.set(hwnd(MAIN_ID));
    let dpi = gtk::Settings::default().map_or(96, |s| s.gtk_xft_dpi() / 1024).clamp(96, 288);
    let a = App::new(hwnd(MAIN_ID), hwnd(EDIT_ID), hwnd(POPUP_ID), hwnd(MENU_ID), dir, private, dpi as u32);
    APP.set(Some(a));
    APP.with_borrow_mut(|a| {
        let a = a.as_mut().unwrap();
        a.saved_place();
        a.start(url);
    });
    win.show_all();
    drain();
    unsafe { SetTimer(None, 1, 5000, None) };
    // Matikan komputer atau `kill`: simpan dulu, seperti saat jendela ditutup.
    for sig in [1, 2, 15] {
        // Aman: `stop` dipanggil dari putaran utama, bukan dari penangan sinyalnya.
        unsafe { g_unix_signal_add(sig, stop, std::ptr::null_mut()) };
    }
    post(Ev::Focus);
    gtk::main();
}

extern "C" {
    // Ada di GLib, tetapi belum dibungkus oleh crate `glib`.
    fn g_unix_signal_add(sig: i32, f: unsafe extern "C" fn(*mut std::ffi::c_void) -> i32, data: *mut std::ffi::c_void) -> u32;
}

unsafe extern "C" fn stop(_: *mut std::ffi::c_void) -> i32 {
    dispatch(Ev::Save);
    quit();
    0
}

fn hook(ui: &Ui) {
    let (win, area) = (&ui.win, &ui.area);
    win.connect_delete_event(|_, _| {
        dispatch(Ev::Cmd(Cmd::Quit));
        Propagation::Stop
    });
    win.connect_key_press_event(|_, e| key(e));
    win.connect_focus_in_event(|_, _| {
        // Ketikan di kotak alamat atau dialog tidak direbut saat kembali ke jendela ini.
        if unsafe { GetFocus() }.0 as usize == MAIN_ID {
            post(Ev::Focus);
        }
        Propagation::Proceed
    });
    win.connect_window_state_event(|w, e| {
        let s = e.new_window_state();
        let framed = !s.intersects(WindowState::MAXIMIZED | WindowState::FULLSCREEN);
        w.set_border_width(if framed { EDGE } else { 0 });
        // Halaman yang keluar dari layar penuh ikut membatalkan F11; pasang lagi.
        if e.changed_mask().contains(WindowState::FULLSCREEN) && !s.contains(WindowState::FULLSCREEN) && FULL.get() {
            w.fullscreen();
        }
        post(Ev::Size(s.contains(WindowState::ICONIFIED)));
        Propagation::Proceed
    });
    win.connect_configure_event(|w, _| {
        let full = w.window().is_some_and(|g| g.state().intersects(WindowState::MAXIMIZED | WindowState::FULLSCREEN | WindowState::ICONIFIED));
        if !full {
            let ((x, y), (cw, ch)) = (w.position(), w.size());
            NORMAL.set(RECT { left: x, top: y, right: x + cw, bottom: y + ch });
        }
        false
    });
    // Tepi jendela (di luar `area`) dipakai untuk mengubah ukuran.
    win.add_events(EventMask::BUTTON_PRESS_MASK | EventMask::POINTER_MOTION_MASK);
    win.connect_button_press_event(|w, e| {
        if e.button() == 1 && e.window() == w.window() {
            if let Some(edge) = edge(w, e.position()) {
                let (x, y) = e.root();
                w.begin_resize_drag(edge, 1, x as i32, y as i32, e.time());
                return Propagation::Stop;
            }
        }
        Propagation::Proceed
    });
    win.connect_motion_notify_event(|w, e| {
        if e.window() == w.window() {
            let name = match edge(w, e.position()) {
                Some(gdk::WindowEdge::North | gdk::WindowEdge::South) => "ns-resize",
                Some(gdk::WindowEdge::West | gdk::WindowEdge::East) => "ew-resize",
                Some(gdk::WindowEdge::NorthWest | gdk::WindowEdge::SouthEast) => "nwse-resize",
                Some(_) => "nesw-resize",
                None => "default",
            };
            if let Some(g) = w.window() {
                g.set_cursor(gdk::Cursor::from_name(&g.display(), name).as_ref());
            }
        }
        Propagation::Proceed
    });

    area.connect_size_allocate(|_, a| {
        let now = (a.width(), a.height());
        if CLIENT.replace(now) != now {
            post(Ev::Size(false));
        }
    });
    area.connect_draw(|w, c| {
        if w.bin_window().is_some_and(|b| gtk::cairo_should_draw_window(c, &b)) {
            APP.with(|a| match a.try_borrow_mut() {
                Ok(mut a) => {
                    if let Some(a) = a.as_mut() {
                        a.paint(dc(c));
                    }
                }
                Err(_) => w.queue_draw(),
            });
        }
        Propagation::Proceed
    });
    // Kejadian dari halaman web dan menu naik ke sini dengan koordinat mereka sendiri: abaikan.
    let mine = |w: &gtk::Layout, g: Option<gdk::Window>| g.is_some() && g == w.bin_window();
    area.connect_button_press_event(move |w, e| {
        if !mine(w, e.window()) {
            return Propagation::Proceed;
        }
        if sys::with(|u| u.menu.get_visible()) == Some(true) {
            dispatch(Ev::PopKey(VK_ESCAPE.0));
            return Propagation::Stop;
        }
        let (x, y) = e.position();
        let (px, py) = (x as i32, y as i32);
        let strip = APP.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.strip_at(px, py)))).unwrap_or(0);
        match (e.button(), e.event_type()) {
            (1, EventType::DoubleButtonPress) if strip == 1 => {
                GRIP.set(None);
                sys::with(|u| if u.win.is_maximized() { u.win.unmaximize() } else { u.win.maximize() });
            }
            (1, EventType::ButtonPress) if strip == 1 => GRIP.set(Some((x, y))),
            (1, EventType::ButtonPress) => dispatch(Ev::MouseDown(px, py, 0)),
            (2, EventType::ButtonPress) => dispatch(Ev::MouseDown(px, py, 1)),
            (b @ (8 | 9), EventType::ButtonPress) => dispatch(Ev::Cmd(if b == 8 { Cmd::Back } else { Cmd::Forward })),
            _ => {}
        }
        Propagation::Stop
    });
    area.connect_button_release_event(move |w, e| {
        if !mine(w, e.window()) {
            return Propagation::Proceed;
        }
        let (x, y) = e.position();
        match e.button() {
            1 if GRIP.take().is_none() => dispatch(Ev::MouseUp(x as i32, y as i32)),
            3 => dispatch(Ev::MouseDown(x as i32, y as i32, 2)),
            _ => {}
        }
        Propagation::Stop
    });
    area.connect_motion_notify_event(move |w, e| {
        if !mine(w, e.window()) {
            return Propagation::Proceed;
        }
        let (x, y) = e.position();
        if let Some((gx, gy)) = GRIP.get() {
            if (x - gx).abs() + (y - gy).abs() > 4.0 {
                GRIP.set(None);
                let (rx, ry) = e.root();
                sys::with(|u| u.win.begin_move_drag(1, rx as i32, ry as i32, e.time()));
            }
            return Propagation::Stop;
        }
        dispatch(Ev::MouseMove(x as i32, y as i32, e.state().contains(gdk::ModifierType::BUTTON1_MASK)));
        Propagation::Stop
    });
    area.connect_leave_notify_event(move |w, e| {
        if mine(w, e.window()) {
            dispatch(Ev::MouseLeave);
        }
        Propagation::Proceed
    });
    area.connect_scroll_event(move |w, e| {
        if !mine(w, e.window()) {
            return Propagation::Proceed;
        }
        let d = match e.direction() {
            gdk::ScrollDirection::Up => 120,
            gdk::ScrollDirection::Down => -120,
            gdk::ScrollDirection::Smooth => (e.delta().1 * -120.0) as i32,
            _ => 0,
        };
        if d != 0 {
            dispatch(Ev::Wheel(d));
        }
        Propagation::Stop
    });

    ui.edit.connect_changed(|_| {
        if !SETTING_TEXT.get() {
            post(Ev::UrlTyped);
        }
    });
    ui.edit.connect_button_press_event(|w, e| {
        if e.button() == 1 && !w.has_focus() {
            dispatch(Ev::Cmd(Cmd::FocusUrl));
            return Propagation::Stop;
        }
        Propagation::Proceed
    });
    ui.edit.connect_focus_out_event(|_, _| {
        post(Ev::UrlBlur);
        Propagation::Proceed
    });

    ui.popup.connect_draw(|_, c| {
        APP.with(|a| {
            if let Some(a) = a.try_borrow().ok().as_ref().and_then(|a| a.as_ref()) {
                a.paint_suggest(dc(c));
            }
        });
        Propagation::Stop
    });
    ui.popup.connect_button_press_event(|_, e| {
        dispatch(Ev::SuggestClick(e.position().1 as i32));
        Propagation::Stop
    });

    ui.menu.connect_draw(|_, c| {
        APP.with(|a| {
            if let Some(a) = a.try_borrow().ok().as_ref().and_then(|a| a.as_ref()) {
                a.paint_pop(dc(c));
            }
        });
        Propagation::Stop
    });
    ui.menu.connect_motion_notify_event(|_, e| {
        let (x, y) = e.position();
        dispatch(Ev::PopMove(x as i32, y as i32));
        Propagation::Stop
    });
    ui.menu.connect_button_press_event(|_, _| Propagation::Stop);
    ui.menu.connect_button_release_event(|_, e| {
        let (x, y) = e.position();
        dispatch(Ev::PopClick(x as i32, y as i32));
        Propagation::Stop
    });
    ui.menu.connect_focus_out_event(|_, _| {
        post(Ev::PopBlur);
        Propagation::Proceed
    });
    if let Some(s) = gtk::Settings::default() {
        s.connect_gtk_theme_name_notify(|_| post(Ev::Theme));
    }
}

/// Sisi atau sudut jendela di bawah kursor.
fn edge(w: &gtk::Window, (x, y): (f64, f64)) -> Option<gdk::WindowEdge> {
    use gdk::WindowEdge::*;
    let (b, (ww, wh)) = (w.border_width() as f64, w.size());
    if b == 0.0 {
        return None;
    }
    // Sudut dibuat lebih panjang daripada tebal tepinya supaya mudah ditangkap.
    let near = |v: f64, max: i32, d: f64| if v < d { -1 } else if v >= max as f64 - d { 1 } else { 0 };
    let (ex, ey) = (near(x, ww, b), near(y, wh, b));
    if (ex, ey) == (0, 0) {
        return None;
    }
    Some(match (near(x, ww, 16.0), near(y, wh, 16.0)) {
        (-1, -1) => NorthWest,
        (1, -1) => NorthEast,
        (-1, 1) => SouthWest,
        (1, 1) => SouthEast,
        (-1, _) => West,
        (1, _) => East,
        (_, -1) => North,
        _ => South,
    })
}

// ---- papan ketik ----

/// Kode tombol Windows dari keyval X11; 0 bila tidak dipakai Madify.
fn vk(k: u32) -> u16 {
    match k {
        0x20 | 0x30..=0x39 | 0x41..=0x5a => k as u16,
        0x61..=0x7a => k as u16 - 0x20,
        0x2c | 0x3c => VK_OEM_COMMA.0,
        0xff09 | 0xfe20 => VK_TAB.0,
        0xff0d | 0xff8d => VK_RETURN.0,
        0xff1b => VK_ESCAPE.0,
        0xff50 => VK_HOME.0,
        0xff51 => VK_LEFT.0,
        0xff52 => VK_UP.0,
        0xff53 => VK_RIGHT.0,
        0xff54 => VK_DOWN.0,
        0xff55 => VK_PRIOR.0,
        0xff56 => VK_NEXT.0,
        0xffb0..=0xffb9 => (k - 0xffb0) as u16 + 0x30,
        0xffbe..=0xffc9 => (k - 0xffbe) as u16 + 0x70,
        _ => 0,
    }
}

fn key(e: &gdk::EventKey) -> Propagation {
    let mut k = *e.keyval();
    // Tata letak bukan Latin (mis. Rusia): pakai huruf pada tombol yang sama di tata letak pertama.
    if vk(k) == 0 && k < 0xfe00 {
        let t = gdk::Display::default().and_then(|d| gdk::Keymap::for_display(&d)).and_then(|m| m.translate_keyboard_state(e.hardware_keycode() as u32, gdk::ModifierType::empty(), 0));
        k = t.map_or(k, |t| t.0);
    }
    let (v, state) = (vk(k), e.state());
    MODS.set(state);
    let focus = unsafe { GetFocus() }.0 as usize;
    if focus == MENU_ID {
        dispatch(Ev::PopKey(v));
        return Propagation::Stop;
    }
    let (enter, esc) = (v == VK_RETURN.0, v == VK_ESCAPE.0);
    if focus >= 100 {
        // Kotak ketik di dalam dialog.
        if enter || esc {
            dispatch(Ev::PopKey(v));
            return Propagation::Stop;
        }
        return Propagation::Proceed;
    }
    let has = |m| state.contains(m);
    let (ctrl, shift, alt) = (has(gdk::ModifierType::CONTROL_MASK), has(gdk::ModifierType::SHIFT_MASK), has(gdk::ModifierType::MOD1_MASK));
    if (enter || esc) && finding() {
        find_step(esc, shift);
        return Propagation::Stop;
    }
    // Di Windows keempatnya ditangani WebView2 sendiri.
    let own = match k {
        _ if !ctrl || alt => None,
        0x2b | 0x3d | 0xffab => Some(Cmd::ZoomIn),
        0x2d | 0xffad => Some(Cmd::ZoomOut),
        0x30 | 0xffb0 => Some(Cmd::ZoomReset),
        0x50 | 0x70 if !shift => Some(Cmd::Print),
        0x46 | 0x66 if !shift && engine::visible().is_some() => {
            find_open();
            return Propagation::Stop;
        }
        _ => None,
    };
    if let Some(c) = own.or_else(|| key_to_cmd(v)).filter(|c| *c != Cmd::Pip) {
        dispatch(Ev::Cmd(c));
        return Propagation::Stop;
    }
    if focus == EDIT_ID {
        dispatch(match VIRTUAL_KEY(v) {
            VK_RETURN => Ev::UrlEnter,
            VK_ESCAPE => Ev::UrlEsc,
            VK_DOWN => Ev::UrlArrow(1),
            VK_UP => Ev::UrlArrow(-1),
            _ => return Propagation::Proceed,
        });
        return Propagation::Stop;
    }
    if focus == MAIN_ID {
        dispatch(Ev::Key(v));
        return Propagation::Stop;
    }
    Propagation::Proceed
}

// ---- cari di halaman ----

fn make_find(area: &gtk::Layout) {
    let (b, e) = (gtk::EventBox::new(), gtk::Entry::new());
    for c in ["madify", "cari"] {
        e.style_context().add_class(c);
    }
    b.add(&e);
    e.show();
    b.set_no_show_all(true);
    area.put(&b, 0, 0);
    e.connect_changed(|e| {
        if let Some(f) = engine::visible().and_then(|w| w.find_controller()) {
            let o = FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND;
            f.search(&e.text(), o.bits(), 1000);
        }
    });
    e.connect_focus_out_event(|_, _| {
        FIND.with_borrow(|f| f.iter().for_each(|f| f.0.hide()));
        if let Some(f) = engine::visible().and_then(|w| w.find_controller()) {
            f.search_finish();
        }
        Propagation::Proceed
    });
    FIND.set(Some((b, e)));
}

fn finding() -> bool {
    FIND.with_borrow(|f| f.as_ref().is_some_and(|f| f.1.has_focus()))
}

fn find_open() {
    let Some(a) = engine::visible().map(|w| w.allocation()) else { return };
    let Some((b, e)) = FIND.with_borrow(|f| f.clone()) else { return };
    let w = FIND_W.min(a.width());
    sys::place(&b, a.x() + a.width() - w - 16.min(a.width() - w), a.y() + 8, w, 1);
    e.set_placeholder_text(Some(lang::tr("Cari di halaman")));
    b.show();
    sys::raise(&b);
    e.grab_focus();
    e.emit_by_name::<()>("changed", &[]);
}

fn find_step(close: bool, back: bool) {
    let Some(w) = engine::visible() else { return };
    let Some(f) = w.find_controller() else { return };
    match (close, back) {
        (true, _) => w.grab_focus(),
        (_, true) => f.search_previous(),
        _ => f.search_next(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tombol() {
        assert_eq!((vk(0x74), vk(0x54)), (VK_T.0, VK_T.0));
        assert_eq!((vk(0xffc2), vk(0xffc8)), (VK_F5.0, VK_F11.0));
        assert_eq!((vk(0xfe20), vk(0xffb9), vk(0x6d4)), (VK_TAB.0, 0x39, 0));
    }

    #[test]
    fn satu_jendela() {
        let s = std::env::temp_dir().join(format!("madify-{}.sock", std::process::id()));
        assert!(!hand_over(&s, None));
        let l = UnixListener::bind(&s).unwrap();
        assert!(hand_over(&s, Some("https://a.id/")));
        let mut t = String::new();
        l.accept().unwrap().0.read_to_string(&mut t).unwrap();
        assert_eq!(t, "https://a.id/");
        std::fs::remove_file(&s).unwrap();
    }
}
