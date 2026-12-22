//! Mesin web di Linux: WebKitGTK. Antarmukanya sama dengan `engine.rs` (WebView2).
//! Callback di sini tidak pernah menyentuh state aplikasi langsung; semuanya lewat `post`.
use crate::app::{post, Cmd, Ev};
use crate::gfx::Image;
use crate::lang::{tr, trf};
use crate::shared::{ADCLEAN, READER_JS};
use crate::store::{host_of, BLOCKED};
use crate::sys::{self, windows::Win32::Foundation::{HWND, RECT}, Error};
use gtk::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use webkit2gtk::*;
use webkit2gtk::{PrintOperationExt, SettingsExt};
use webkit2gtk_sys as ffi;

thread_local! {
    pub static ADBLOCK: Cell<bool> = const { Cell::new(true) };
    /// Tema gelap, dan warna latar sebelum halaman pertama tampil.
    pub static LOOK: Cell<(bool, u32)> = const { Cell::new((true, 0)) };
    /// Selalu nol: WebKitGTK tidak melaporkan permintaan yang diblokir.
    pub static BLOCK_COUNT: Cell<u64> = const { Cell::new(0) };
    static LIVE: RefCell<Vec<Live>> = const { RefCell::new(Vec::new()) };
    static FILTER: Cell<*mut ffi::WebKitUserContentFilter> = const { Cell::new(std::ptr::null_mut()) };
    /// Halaman yang dibuka situs dan belum punya jendela.
    static POPS: RefCell<Vec<WebView>> = const { RefCell::new(Vec::new()) };
}

struct Live {
    id: u64,
    web: glib::WeakRef<WebView>,
    filtered: Cell<bool>,
}

/// Nomor tab untuk jendela kecil ekstensi; tidak dipakai di Linux.
pub const POP_ID: u64 = u64::MAX;

type Res<T> = Result<T, Error>;

/// Prosesor tanpa SSE4.1 (mis. Atom N455): WebAssembly di WebKit memakai instruksi yang tidak ada di sana,
/// dan kartu grafis seangkatannya lebih lambat daripada menggambar dengan prosesor.
/// MADIFY_HEMAT=1 memaksa setelan ini, untuk mencobanya di komputer lain.
pub fn old_cpu() -> bool {
    #[cfg(target_arch = "x86_64")]
    let old = !std::is_x86_feature_detected!("sse4.1");
    #[cfg(not(target_arch = "x86_64"))]
    let old = false;
    old || std::env::var_os("MADIFY_HEMAT").is_some()
}

/// Memori komputer di bawah 4 GB.
fn small() -> bool {
    let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kb = info.split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok());
    kb.is_some_and(|k| k < 4_000_000)
}

pub struct EnvData {
    root: PathBuf,
    normal: OnceCell<WebContext>,
    /// Dibuang bersama tab privat terakhir, jadi cookie-nya ikut hangus.
    private: RefCell<glib::WeakRef<WebContext>>,
}
pub type Env = Rc<EnvData>;

impl EnvData {
    fn context(&self, private: bool) -> WebContext {
        if private {
            if let Some(c) = self.private.borrow().upgrade() {
                return c;
            }
            let c = context(&WebsiteDataManager::new_ephemeral(), None);
            *self.private.borrow_mut() = c.downgrade();
            return c;
        }
        self.normal
            .get_or_init(|| {
                let dir = |n: &str| self.root.join(n).to_string_lossy().into_owned();
                let data = WebsiteDataManager::builder().base_data_directory(dir("data")).base_cache_directory(dir("cache")).build();
                let c = context(&data, Some(&dir("ikon")));
                if let Some(k) = c.cookie_manager() {
                    k.set_persistent_storage(&dir("cookie.sqlite"), CookiePersistentStorage::Sqlite);
                }
                c
            })
            .clone()
    }
}

fn context(data: &WebsiteDataManager, icons: Option<&str>) -> WebContext {
    let mut b = WebContext::builder().website_data_manager(data);
    if small() {
        // Halaman yang melewati batas ini diminta membuang cache-nya, bukan dimatikan.
        let mut m = MemoryPressureSettings::new();
        m.set_memory_limit(700);
        b = b.memory_pressure_settings(&m);
    }
    let c = b.build();
    c.set_cache_model(if small() { CacheModel::DocumentBrowser } else { CacheModel::WebBrowser });
    c.set_preferred_languages(&[crate::lang::code()]);
    c.set_favicon_database_directory(icons);
    c.connect_download_started(|_, d| download(d));
    c
}

/// DNS terenkripsi khusus aplikasi tidak tersedia di WebKitGTK.
pub fn dns_active() -> String {
    String::new()
}

// Kode galat yang dibawa Ev::Loaded.
const HOST: i32 = 1;
const TIMEOUT: i32 = 2;
const CERT: i32 = 3;
const CONNECT: i32 = 4;
const CRASH: i32 = 5;
const CANCELED: i32 = 6;

/// Judul dan keterangan untuk halaman yang gagal dibuka. None bila navigasinya hanya dibatalkan.
pub fn why_failed(code: i32) -> Option<(&'static str, &'static str)> {
    match code {
        HOST => Some(("Alamat ini tidak ditemukan", "Periksa ejaannya atau koneksi internet")),
        TIMEOUT => Some(("Situs ini terlalu lama menjawab", "Coba lagi sebentar lagi")),
        CERT => Some(("Koneksi ke situs ini tidak aman", "Sertifikatnya bermasalah, jadi Madify tidak membukanya")),
        CONNECT => Some(("Situs ini tidak bisa dihubungi", "Periksa koneksi internet, lalu coba lagi")),
        CRASH => Some(("Halaman ini berhenti bekerja", "Coba lagi sebentar lagi")),
        _ => None,
    }
}

fn code_of(e: &glib::Error) -> i32 {
    // Dibatalkan, atau berubah menjadi unduhan.
    if e.matches(NetworkError::Cancelled) || e.kind::<PolicyError>().is_some() || e.kind::<PluginError>().is_some() {
        CANCELED
    } else if e.kind::<gio::ResolverError>().is_some() || e.matches(gio::IOErrorEnum::HostNotFound) {
        HOST
    } else if e.matches(gio::IOErrorEnum::TimedOut) {
        TIMEOUT
    } else if e.kind::<gio::TlsError>().is_some() {
        CERT
    } else {
        CONNECT
    }
}

pub fn create_env(dir: &Path, _dns: &str) -> Res<()> {
    let root = dir.join("mesin");
    std::fs::create_dir_all(&root).map_err(|e| Error(e.to_string()))?;
    if FILTER.get().is_null() {
        compile_filter(&root.join("saring"));
    }
    post(Ev::EnvReady(Ok(Rc::new(EnvData { root, normal: OnceCell::new(), private: Default::default() }))));
    Ok(())
}

// ---- pemblokir iklan ----

/// Aturan untuk mesin: blokir domain iklan di semua jenis permintaan kecuali halamannya sendiri.
fn rules() -> String {
    let kinds = ["image", "style-sheet", "script", "font", "raw", "svg-document", "media", "popup"];
    let list: Vec<_> = BLOCKED
        .iter()
        .map(|d| {
            let f = format!("^[^:]+://+([^:/]+\\.)?{}[:/]", d.replace('.', "\\."));
            serde_json::json!({ "trigger": { "url-filter": f, "resource-type": kinds }, "action": { "type": "block" } })
        })
        .collect();
    serde_json::Value::from(list).to_string()
}

/// Pustaka Rust-nya belum membungkus penyimpanan filter, jadi fungsi C dipanggil langsung.
fn compile_filter(dir: &Path) {
    use glib::translate::*;
    unsafe extern "C" fn done(store: *mut glib::gobject_ffi::GObject, r: *mut gio::ffi::GAsyncResult, _: glib::ffi::gpointer) {
        let mut e = std::ptr::null_mut();
        let f = ffi::webkit_user_content_filter_store_save_finish(store as _, r as _, &mut e);
        if !e.is_null() {
            let e: glib::Error = from_glib_full(e);
            eprintln!("madify: pemblokir iklan tidak aktif: {e}");
        }
        FILTER.set(f);
        LIVE.with_borrow(|l| l.iter().for_each(apply_filter));
    }
    let raw = glib::Bytes::from_owned(rules().into_bytes());
    // Aman: semua penunjuk hidup selama panggilan, dan penyimpanannya memegang salinannya sendiri sampai `done`.
    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(dir.to_string_lossy().to_glib_none().0);
        ffi::webkit_user_content_filter_store_save(store, "iklan".to_glib_none().0, raw.to_glib_none().0, std::ptr::null_mut(), Some(done), std::ptr::null_mut());
        glib::gobject_ffi::g_object_unref(store as _);
    }
}

fn apply_filter(l: &Live) {
    use glib::translate::*;
    let Some(m) = l.web.upgrade().and_then(|w| w.user_content_manager()) else { return };
    let want = ADBLOCK.get() && !FILTER.get().is_null();
    if want == l.filtered.replace(want) {
        return;
    }
    if want {
        unsafe { ffi::webkit_user_content_manager_add_filter(m.to_glib_none().0, FILTER.get()) };
    } else {
        m.remove_all_filters();
    }
}

// ---- halaman ----

/// Halaman yang baru dibuat dan belum dipasang ke tab.
pub struct Ctl(WebView);

impl Ctl {
    #[allow(non_snake_case)]
    pub unsafe fn Close(&self) -> Res<()> {
        Ok(())
    }
}

pub fn create_view(env: &Env, _hwnd: HWND, id: u64, private: bool) -> Res<()> {
    let set = Settings::new();
    set.set_enable_developer_extras(true);
    set.set_enable_back_forward_navigation_gestures(false);
    if old_cpu() {
        set.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        set.set_enable_smooth_scrolling(false);
    }
    let web = WebView::builder().web_context(&env.context(private)).settings(&set).user_content_manager(&UserContentManager::new()).build();
    post(Ev::ViewReady(id, Ok(Ctl(web))));
    Ok(())
}

pub struct View {
    web: WebView,
    pub suspended: bool,
}

impl Drop for View {
    fn drop(&mut self) {
        LIVE.with_borrow_mut(|l| l.retain(|l| l.web.upgrade().is_some_and(|w| w != self.web)));
        self.web.stop_loading();
        sys::with(|u| u.area.remove(&self.web));
    }
}

/// Halaman web yang sedang tampil.
pub fn visible() -> Option<WebView> {
    LIVE.with_borrow(|l| l.iter().filter_map(|l| l.web.upgrade()).find(|w| w.get_visible()))
}

fn tab_of(web: &WebView) -> u64 {
    LIVE.with_borrow(|l| l.iter().find(|l| l.web.upgrade().as_ref() == Some(web)).map_or(0, |l| l.id))
}

fn nav(id: u64, w: &WebView) {
    post(Ev::Nav(id, w.can_go_back(), w.can_go_forward()));
}

impl View {
    pub fn new(ctl: Ctl, _env: &Env, id: u64) -> Res<Self> {
        let web = ctl.0;
        hook(&web, id);
        if let (true, Some(m)) = (ADBLOCK.get(), web.user_content_manager()) {
            m.add_script(&UserScript::new(ADCLEAN, UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start, &[], &[]));
        }
        LIVE.with_borrow_mut(|l| {
            l.push(Live { id, web: web.downgrade(), filtered: Cell::new(false) });
            l.last().into_iter().for_each(apply_filter);
        });
        web.set_no_show_all(true);
        sys::with(|u| u.area.put(&web, 0, 0));
        let v = Self { web, suspended: false };
        v.paper(LOOK.get().1);
        Ok(v)
    }
    /// Tema gelap berlaku untuk seluruh aplikasi lewat setelan GTK, lihat `frame_mode`.
    pub fn scheme(&self) {}
    /// Warna di balik halaman yang belum tergambar.
    pub fn paper(&self, rgb: u32) {
        let f = |s: u32| (rgb >> s & 255) as f64 / 255.0;
        self.web.set_background_color(&gdk::RGBA::new(f(16), f(8), f(0), 1.0));
    }
    pub fn source(&self) -> String {
        self.web.uri().map(Into::into).unwrap_or_default()
    }
    pub fn go(&self, url: &str) -> bool {
        self.web.load_uri(url);
        true
    }
    pub fn back(&self) {
        self.web.go_back();
    }
    pub fn forward(&self) {
        self.web.go_forward();
    }
    pub fn reload(&self) {
        self.web.reload();
    }
    pub fn stop(&self) {
        self.web.stop_loading();
    }
    pub fn bounds(&self, r: RECT) {
        sys::place(&self.web, r.left, r.top, r.right - r.left, r.bottom - r.top);
    }
    pub fn moved(&self) {}
    pub fn focus(&self) {
        self.web.grab_focus();
    }
    pub fn show(&mut self, on: bool) {
        self.suspended = false;
        self.web.set_visible(on);
    }
    /// WebKit sendiri yang memperlambat halaman tersembunyi; tidak ada perintah untuk membekukannya.
    pub fn suspend(&mut self) {
        self.suspended = true;
    }
    pub fn mute(&self, on: bool) {
        self.web.set_is_muted(on);
    }
    pub fn downloads(&self) {}
    pub fn clear_data(&self) {
        if let Some(m) = self.web.website_data_manager() {
            m.clear(WebsiteDataTypes::all(), glib::TimeSpan::from_seconds(0), None::<&gio::Cancellable>, |_| {});
        }
    }
    pub fn print(&self) {
        let op = PrintOperation::new(&self.web);
        let win = sys::with(|u| u.win.clone());
        // Dialognya memutar message loop sendiri, jadi dibuka setelah pinjaman `APP` dilepas.
        glib::idle_add_local_once(move || {
            op.run_dialog(win.as_ref());
        });
    }
    pub fn sync_exts(&self, _want: Vec<(String, PathBuf, bool, bool)>) {}
    pub fn measure(&self, _wait: u32) {}
    pub fn pip(&self, _id: u64) {}
    /// Mode Baca: menyederhanakan halaman jadi kolom artikel yang bersih, atau mengembalikannya.
    pub fn reader(&self, dark: bool) {
        let js = READER_JS.replace("__DARK__", if dark { "1" } else { "0" });
        self.web.evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, |_| {});
    }
    pub fn zoom_now(&self) -> f64 {
        self.web.zoom_level()
    }
    pub fn zoom(&self, step: f64) {
        self.web.set_zoom_level(if step == 0.0 { 1.0 } else { (self.web.zoom_level() + step).clamp(0.3, 4.0) });
    }
}

fn hook(web: &WebView, id: u64) {
    web.connect_title_notify(move |w| post(Ev::Title(id, w.title().map(Into::into).unwrap_or_default())));
    let (fail, first) = (Rc::new(Cell::new(0)), Cell::new(true));
    web.connect_uri_notify(move |w| {
        let url: String = w.uri().map(Into::into).unwrap_or_default();
        if !url.is_empty() {
            post(Ev::Source(id, url, w.is_loading()));
        }
        nav(id, w);
    });
    // WebKit kembali ke alamat sebelumnya saat gagal; halaman galat dan "Coba lagi" butuh alamat yang gagal.
    let failed = move |url: &str, code: i32| {
        if code != CANCELED {
            post(Ev::Source(id, url.to_string(), true));
        }
        post(Ev::Loaded(id, false, code));
    };
    let f = fail.clone();
    web.connect_load_changed(move |w, e| match e {
        LoadEvent::Started => {
            f.set(0);
            LIVE.with_borrow(|l| l.iter().filter(|l| l.id == id).for_each(apply_filter));
            post(Ev::Loading(id));
        }
        LoadEvent::Committed => {
            if first.replace(false) {
                post(Ev::Dom(id));
            }
            nav(id, w);
        }
        LoadEvent::Finished => {
            if f.get() == 0 {
                post(Ev::Loaded(id, true, 0));
            }
            nav(id, w);
        }
        _ => {}
    });
    let f = fail.clone();
    web.connect_load_failed(move |_, _, url, e| {
        let (url, code) = (url.to_string(), code_of(e));
        f.set(code);
        // Setelah WebKit selesai mengembalikan alamatnya.
        glib::idle_add_local_once(move || failed(&url, code));
        true // halaman galat Madify yang tampil
    });
    web.connect_load_failed_with_tls_errors(move |_, url, _, _| {
        fail.set(CERT);
        let url = url.to_string();
        glib::idle_add_local_once(move || failed(&url, CERT));
        true
    });
    web.connect_web_process_terminated(move |_, _| post(Ev::Loaded(id, false, CRASH)));
    web.connect_close(move |_| post(Ev::CloseTab(id)));
    // False: WebKit yang membesarkan jendela, aplikasi hanya menyembunyikan bar-nya.
    web.connect_enter_fullscreen(move |_| {
        post(Ev::PageFullscreen(id, true));
        false
    });
    web.connect_leave_fullscreen(move |_| {
        post(Ev::PageFullscreen(id, false));
        false
    });
    web.connect_is_playing_audio_notify(move |w| post(Ev::Audio(id, w.is_playing_audio())));
    web.connect_favicon_notify(move |w| {
        let Some(s) = w.favicon().and_then(|s| cairo::ImageSurface::try_from(s).ok()) else { return };
        let mut png = Vec::new();
        let _ = s.write_to_png(&mut png);
        post(Ev::Favicon(id, Some(Image::from_surface(s)), png));
    });
    web.connect_create(move |w, a| popup(w, a, id));
    web.connect_decide_policy(move |_, d, t| policy(d, t, id));
    web.connect_permission_request(permission);
    // Tombol samping tetikus.
    web.connect_button_press_event(|_, e| match e.button() {
        8 | 9 => {
            post(Ev::Cmd(if e.button() == 8 { Cmd::Back } else { Cmd::Forward }));
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
}

/// Benar bila keputusannya sudah diambil di sini.
fn policy(d: &PolicyDecision, t: PolicyDecisionType, id: u64) -> bool {
    if t == PolicyDecisionType::Response {
        let Some(r) = d.downcast_ref::<ResponsePolicyDecision>() else { return false };
        let head = r.response().and_then(|r| r.http_headers()).and_then(|h| h.one("Content-Disposition"));
        let file = head.is_some_and(|h| h.trim_start().to_ascii_lowercase().starts_with("attachment"));
        if file || !r.is_mime_type_supported() {
            d.download();
            return true;
        }
        return false;
    }
    if t != PolicyDecisionType::NavigationAction {
        return false;
    }
    let Some(a) = d.downcast_ref::<NavigationPolicyDecision>().and_then(|n| n.navigation_action()) else { return false };
    let url: String = a.request().and_then(|r| r.uri()).map(Into::into).unwrap_or_default();
    let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
    if ["mailto", "tel", "sms", "magnet"].contains(&scheme.as_str()) {
        if a.is_user_gesture() {
            crate::shell::open(&url);
        }
        d.ignore();
        return true;
    }
    let ctrl = a.modifiers() & gdk::ModifierType::CONTROL_MASK.bits() != 0;
    if a.navigation_type() == NavigationType::LinkClicked && (a.mouse_button() == 2 || a.mouse_button() == 1 && ctrl) {
        d.ignore();
        post(Ev::OpenTab(id, url));
        return true;
    }
    false
}

/// Situs membuka jendela baru. Yang berukuran khusus (mis. login Google) butuh window.opener,
/// jadi mendapat jendela sungguhan; selebihnya menjadi tab.
fn popup(web: &WebView, a: &NavigationAction, id: u64) -> Option<gtk::Widget> {
    if !a.is_user_gesture() {
        return None; // pop-up tanpa klik: blokir
    }
    let url: String = a.request().and_then(|r| r.uri()).map(Into::into).unwrap_or_default();
    if a.navigation_type() == NavigationType::LinkClicked {
        post(Ev::OpenTab(id, url));
        return None;
    }
    let mut b = WebView::builder().related_view(web);
    if let Some(s) = WebViewExt::settings(web) {
        b = b.settings(&s);
    }
    if let Some(m) = web.user_content_manager() {
        b = b.user_content_manager(&m);
    }
    let new = b.build();
    new.connect_ready_to_show(move |w| {
        let g = w.window_properties().map(|p| p.geometry());
        let (gw, gh) = g.map_or((0, 0), |g| (g.width(), g.height()));
        let blank = url.is_empty() || url.starts_with("about:");
        if gw > 0 || gh > 0 || blank {
            window(w, gw, gh, id);
        } else {
            post(Ev::OpenTab(id, url.clone()));
        }
        // Dilepas setelah sinyal ini selesai.
        let w = w.clone();
        glib::idle_add_local_once(move || POPS.with_borrow_mut(|p| p.retain(|x| *x != w)));
    });
    POPS.with_borrow_mut(|p| p.push(new.clone()));
    Some(new.upcast())
}

fn window(web: &WebView, w: i32, h: i32, id: u64) {
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    let size = |v: i32, d: i32, max: i32| if v > 0 { v.clamp(200, max) } else { d };
    let (mw, mh) = sys::with(|u| u.win.size()).unwrap_or((1024, 600));
    win.set_default_size(size(w, 520, mw.max(520)), size(h, 560, mh.max(480)));
    win.set_transient_for(sys::with(|u| u.win.clone()).as_ref());
    // Alamat situsnya selalu terlihat, supaya jendela login palsu mudah dikenali.
    let name = glib::clone!(#[weak] win, move |w: &WebView| {
        let url = w.uri().unwrap_or_default();
        win.set_title(&format!("{} - {}", host_of(&url), w.title().unwrap_or_default()));
    });
    web.connect_title_notify(name.clone());
    web.connect_uri_notify(name);
    web.connect_close(glib::clone!(#[weak] win, move |_| win.close()));
    web.connect_create(move |w, a| popup(w, a, id));
    web.connect_decide_policy(move |_, d, t| policy(d, t, id));
    web.connect_permission_request(permission);
    win.add(web);
    win.show_all();
}

/// Kamera, mikrofon, dan lokasi selalu ditanyakan; permintaan lain ditolak oleh WebKit.
fn permission(web: &WebView, r: &PermissionRequest) -> bool {
    let host = host_of(&web.uri().unwrap_or_default()).to_string();
    let text = if r.is::<UserMediaPermissionRequest>() {
        trf("{} ingin memakai kamera atau mikrofon", &[&host])
    } else if r.is::<GeolocationPermissionRequest>() {
        trf("{} ingin mengetahui lokasimu", &[&host])
    } else if r.is::<PointerLockPermissionRequest>() {
        r.allow();
        return true;
    } else {
        return false;
    };
    let win = web.toplevel().and_then(|w| w.downcast::<gtk::Window>().ok());
    let d = gtk::MessageDialog::new(win.as_ref(), gtk::DialogFlags::MODAL, gtk::MessageType::Question, gtk::ButtonsType::None, &text);
    d.add_button(tr("Tolak"), gtk::ResponseType::No);
    d.add_button(tr("Izinkan"), gtk::ResponseType::Yes);
    d.set_default_response(gtk::ResponseType::No);
    let r = r.clone();
    d.connect_response(move |d, a| {
        if a == gtk::ResponseType::Yes { r.allow() } else { r.deny() }
        d.close();
    });
    d.show();
    true
}

// ---- unduhan ----

pub const DL_HELD: &str = "Ditahan pemeriksaan keamanan";

#[derive(Clone, Copy)]
pub enum DlEnd {
    Done,
    #[allow(dead_code)] // WebKitGTK tidak bisa menjeda
    Paused,
    Stopped(&'static str),
}

pub struct DlRead {
    pub path: PathBuf,
    pub got: i64,
    pub total: i64,
    pub end: Option<DlEnd>,
}

pub struct DlData {
    d: Download,
    path: RefCell<PathBuf>,
    end: Cell<Option<DlEnd>>,
}

#[derive(Clone)]
pub struct DlOp(Rc<DlData>);

#[allow(non_snake_case)]
impl DlOp {
    pub unsafe fn Pause(&self) -> Res<()> {
        Ok(())
    }
    pub unsafe fn Resume(&self) -> Res<()> {
        Ok(())
    }
    pub unsafe fn Cancel(&self) -> Res<()> {
        self.0.d.cancel();
        Ok(())
    }
}

/// Nama dari situs hanya dipakai bagian akhirnya, dan tidak pernah menimpa berkas yang sudah ada.
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("").trim_start_matches('.').replace(|c: char| c.is_control(), "");
    let name = if name.trim().is_empty() { "unduhan".to_string() } else { name };
    // Batas nama berkas di Linux 255 byte; sisakan tempat untuk nomor dan akhiran sementara.
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.len() <= 16 => (s, format!(".{e}")),
        _ => (name.as_str(), String::new()),
    };
    let mut end = stem.len().min(200);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let stem = &stem[..end];
    let taken = |p: &Path| p.exists() || PathBuf::from(format!("{}.wkdownload", p.display())).exists();
    let mut p = dir.join(format!("{stem}{ext}"));
    let mut n = 1;
    while taken(&p) {
        p = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    p
}

fn download(d: &Download) {
    let id = d.web_view().map_or(0, |w| tab_of(&w));
    let op = DlOp(Rc::new(DlData { d: d.clone(), path: Default::default(), end: Cell::new(None) }));
    // Rujukan lemah: unduhan memegang callback-nya sendiri.
    let weak = Rc::downgrade(&op.0);
    d.connect_decide_destination(move |d, name| {
        let dir = glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(glib::home_dir);
        let _ = std::fs::create_dir_all(&dir);
        let p = free_path(&dir, name);
        // Tempati namanya sekarang, supaya unduhan lain yang bersamaan memilih nama lain.
        if let Some(o) = weak.upgrade() {
            *o.path.borrow_mut() = p.clone();
        }
        match glib::filename_to_uri(&p, None) {
            Ok(u) => d.set_destination(&u),
            Err(_) => d.cancel(),
        }
        true
    });
    let weak = Rc::downgrade(&op.0);
    d.connect_failed(move |_, e| {
        let why = match e.kind::<DownloadError>() {
            Some(DownloadError::CancelledByUser) => "Dibatalkan",
            Some(DownloadError::Destination) => "Berkas gagal ditulis",
            _ => "Koneksi terputus",
        };
        if let Some(o) = weak.upgrade() {
            o.end.set(Some(DlEnd::Stopped(why)));
        }
    });
    let weak = Rc::downgrade(&op.0);
    d.connect_finished(move |_| {
        if let Some(o) = weak.upgrade() {
            if o.end.get().is_none() {
                o.end.set(Some(DlEnd::Done));
            }
        }
        post(Ev::Download(id, -1));
    });
    post(Ev::Download(id, 1));
    post(Ev::DlNew(id, op));
}

/// Keadaan unduhan saat ini, langsung dari mesin.
pub fn dl_read(op: &DlOp) -> DlRead {
    let o = &op.0;
    let total = o.d.response().map_or(0, |r| r.content_length() as i64);
    DlRead { path: o.path.borrow().clone(), got: o.d.received_data_length() as i64, total, end: o.end.get() }
}

pub fn dl_url(op: &DlOp) -> String {
    op.0.d.request().and_then(|r| r.uri()).map(Into::into).unwrap_or_default()
}

pub fn dl_can_resume(_op: &DlOp) -> bool {
    false
}

// ---- laporan ----

/// Versi WebKitGTK yang terpasang.
pub fn version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    // Aman: ketiganya hanya mengembalikan angka tetap.
    V.get_or_init(|| unsafe {
        format!("{}.{}.{}", ffi::webkit_get_major_version(), ffi::webkit_get_minor_version(), ffi::webkit_get_micro_version())
    })
}

/// Induk dan nama proses dari isi /proc/PID/stat. Nama dalam kurung boleh berisi spasi.
fn parent_name(stat: &str) -> Option<(u32, &str)> {
    let (a, b) = (stat.find('(')?, stat.rfind(')')?);
    Some((stat.get(b + 2..)?.split(' ').nth(1)?.parse().ok()?, &stat[a + 1..b]))
}

/// Memori yang tidak dibagi dengan proses lain, dalam byte.
fn own_bytes(pid: u32) -> Option<u64> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let mut n = s.split(' ').skip(1).map(|n| n.parse::<u64>().unwrap_or(0));
    let (all, shared) = (n.next()?, n.next()?);
    // shortcut: halaman memori dianggap 4 KB, ganti dengan sysconf bila dipakai di ARM 16 KB
    Some(all.saturating_sub(shared) * 4096)
}

/// Nama proses dan memori miliknya sendiri.
pub fn memory_report(_env: Option<&Env>) -> Vec<(String, u64)> {
    let me = std::process::id();
    let mut out = vec![("Aplikasi Madify (Rust)".to_string(), own_bytes(me).unwrap_or(0))];
    let all: std::collections::HashMap<u32, (u32, String)> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let pid = e.file_name().to_str()?.parse().ok()?;
            let s = std::fs::read_to_string(e.path().join("stat")).ok()?;
            parent_name(&s).map(|(p, n)| (pid, (p, n.to_string())))
        })
        .collect();
    for (pid, (parent, name)) in &all {
        if !name.starts_with("WebKit") {
            continue;
        }
        let mut up = *parent;
        while up != me && up > 1 {
            up = all.get(&up).map_or(0, |p| p.0);
        }
        if up != me {
            continue;
        }
        let label = if name.starts_with("WebKitWeb") {
            "Mesin web: halaman"
        } else if name.starts_with("WebKitNetwork") {
            "Mesin web: jaringan/audio/penyimpanan"
        } else {
            "Mesin web: lainnya"
        };
        if let Some(b) = own_bytes(*pid) {
            out.push((label.to_string(), b));
        }
    }
    out[1..].sort_by_key(|x| std::cmp::Reverse(x.1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nama_unduhan() {
        let d = std::env::temp_dir().join(format!("madify-unduh-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(free_path(&d, "a.pdf"), d.join("a.pdf"));
        assert_eq!(free_path(&d, "../../.bashrc"), d.join("bashrc"));
        assert_eq!(free_path(&d, ".."), d.join("unduhan"));
        std::fs::write(d.join("a.pdf"), "x").unwrap();
        std::fs::write(d.join("a (1).pdf.wkdownload"), "x").unwrap();
        assert_eq!(free_path(&d, "a.pdf"), d.join("a (2).pdf"));
        assert!(free_path(&d, &"é".repeat(400)).file_name().unwrap().len() <= 200);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn proses() {
        assert_eq!(parent_name("12 (a) b) S 7 12 12 0"), Some((7, "a) b")));
        assert_eq!(parent_name("rusak"), None);
        assert!(memory_report(None)[0].1 > 100_000);
    }

    #[test]
    fn aturan_iklan() {
        let v: serde_json::Value = serde_json::from_str(&rules()).unwrap();
        assert_eq!(v.as_array().unwrap().len(), BLOCKED.len());
        assert_eq!(v[0]["trigger"]["url-filter"], "^[^:]+://+([^:/]+\\.)?doubleclick\\.net[:/]");
    }
}
