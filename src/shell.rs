//! Hubungan dengan sistem dan browser lain: browser default, dan bookmark yang bisa diimpor.
use crate::store::Bookmark;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
    Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
    Win32::UI::Shell::*,
    Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
};

#[cfg(windows)]
const PROG: &str = "MadifyHTML";
#[cfg(windows)]
const CLIENT: &str = "Software\\Clients\\StartMenuInternet\\Madify";

#[cfg(not(windows))]
const DESKTOP: &str = "madify.desktop";

/// Dibaca langsung dari berkasnya karena dipanggil setiap kali jendela mendapat fokus.
#[cfg(not(windows))]
pub fn is_default() -> bool {
    std::fs::read_to_string(crate::store::xdg("XDG_CONFIG_HOME", ".config").join("mimeapps.list")).is_ok_and(|t| handles_https(&t))
}

#[cfg(not(windows))]
fn handles_https(list: &str) -> bool {
    let mut part = "";
    for l in list.lines().map(str::trim) {
        if l.starts_with('[') {
            part = l;
        } else if let ("[Default Applications]", Some(("x-scheme-handler/https", v))) = (part, l.split_once('=')) {
            return v.split(';').next() == Some(DESKTOP);
        }
    }
    false
}

/// Buka berkas, folder, atau alamat dengan aplikasi bawaan sistem.
#[cfg(not(windows))]
pub fn open(what: &str) {
    let what = what.to_string();
    // Ditunggu di thread sendiri supaya tidak meninggalkan proses zombi.
    std::thread::spawn(move || std::process::Command::new("xdg-open").arg(what).status());
}

pub fn open_folder(dir: &Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
    #[cfg(not(windows))]
    open(&dir.to_string_lossy());
}

/// Tunjukkan berkas di pengelola berkas.
pub fn reveal(file: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", file.display())).spawn();
    }
    #[cfg(not(windows))]
    open_folder(file.parent().unwrap_or(file));
}

/// Isi berkas .desktop. Di dalam tanda kutip Exec, empat huruf ini harus didahului garis miring terbalik,
/// lalu garis miringnya digandakan sekali lagi karena nilainya sendiri berupa string; % ditulis %%.
#[cfg(not(windows))]
fn desktop(exe: &Path) -> String {
    let mut path = String::new();
    for c in exe.to_string_lossy().chars() {
        if "\"`$\\".contains(c) {
            path.push('\\');
        }
        path.push(c);
    }
    let path = path.replace('\\', "\\\\").replace('%', "%%");
    format!(
        "[Desktop Entry]\nType=Application\nName=Madify\nComment=Lightweight web browser written in Rust\nExec=\"{path}\" %u\n\
         Terminal=false\nCategories=Network;WebBrowser;\nMimeType=text/html;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;\n"
    )
}

/// Di Linux pilihannya langsung berlaku, tanpa halaman pengaturan.
#[cfg(not(windows))]
pub fn ask_default() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    // Paket .deb sudah membawa berkas .desktop-nya sendiri.
    if !exe.starts_with("/usr") {
        let apps = crate::store::xdg("XDG_DATA_HOME", ".local/share").join("applications");
        std::fs::create_dir_all(&apps)?;
        std::fs::write(apps.join(DESKTOP), desktop(&exe))?;
    }
    let out = std::process::Command::new("xdg-mime")
        .args(["default", DESKTOP, "text/html", "x-scheme-handler/http", "x-scheme-handler/https"])
        .output()?;
    if out.status.success() { Ok(()) } else { Err(std::io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string())) }
}

/// Madify sudah menjadi browser default untuk alamat https.
#[cfg(windows)]
pub fn is_default() -> bool {
    unsafe {
        let Ok(r) = CoCreateInstance::<_, IApplicationAssociationRegistration>(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER) else {
            return false;
        };
        let Ok(p) = r.QueryCurrentDefault(w!("https"), AT_URLPROTOCOL, AL_EFFECTIVE) else { return false };
        let id = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        id == PROG
    }
}

/// Daftarkan Madify sebagai browser, khusus pengguna ini. Uninstaller menghapus kunci yang sama.
#[cfg(windows)]
fn register(exe: &Path) -> windows::core::Result<()> {
    let exe = exe.display();
    let (icon, open) = (format!("\"{exe}\",0"), format!("\"{exe}\" \"%1\""));
    let prog = format!("Software\\Classes\\{PROG}");
    let caps = format!("{CLIENT}\\Capabilities");
    let mut all: Vec<(String, &str, String)> = vec![
        (prog.clone(), "", "Madify Document".into()),
        (format!("{prog}\\DefaultIcon"), "", icon.clone()),
        (format!("{prog}\\shell\\open\\command"), "", open),
        (format!("{prog}\\Application"), "ApplicationName", "Madify".into()),
        (format!("{prog}\\Application"), "ApplicationIcon", icon.clone()),
        (CLIENT.into(), "", "Madify".into()),
        (format!("{CLIENT}\\DefaultIcon"), "", icon.clone()),
        (format!("{CLIENT}\\shell\\open\\command"), "", format!("\"{exe}\"")),
        (caps.clone(), "ApplicationName", "Madify".into()),
        (caps.clone(), "ApplicationDescription", "Lightweight web browser written in Rust".into()),
        (caps.clone(), "ApplicationIcon", icon),
        (format!("{caps}\\StartMenu"), "StartMenuInternet", "Madify".into()),
        ("Software\\RegisteredApplications".into(), "Madify", caps.clone()),
    ];
    all.extend(["http", "https"].map(|p| (format!("{caps}\\URLAssociations"), p, PROG.into())));
    all.extend([".htm", ".html", ".xhtml"].map(|p| (format!("{caps}\\FileAssociations"), p, PROG.into())));
    for (key, name, value) in all {
        let v: Vec<u16> = value.encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2) }.ok()?;
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

/// Windows hanya mengizinkan pengguna sendiri yang memilih, jadi halaman pengaturannya dibuka.
#[cfg(windows)]
pub fn ask_default() -> windows::core::Result<()> {
    register(&std::env::current_exe()?)?;
    unsafe { ShellExecuteW(None, w!("open"), w!("ms-settings:defaultapps?registeredAppUser=Madify"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    Ok(())
}

/// Berkas bookmark dari browser Chromium di komputer ini: nama browser dan profilnya.
pub fn sources() -> Vec<(String, PathBuf)> {
    #[cfg(not(windows))]
    let roots = [
        ("Chrome", "google-chrome"),
        ("Edge", "microsoft-edge"),
        ("Brave", "BraveSoftware/Brave-Browser"),
        ("Vivaldi", "vivaldi"),
        ("Chromium", "chromium"),
        ("Opera", "opera"),
    ]
    .map(|(name, dir)| (name, crate::store::xdg("XDG_CONFIG_HOME", ".config").join(dir)));
    #[cfg(windows)]
    let env = |n: &str| PathBuf::from(std::env::var_os(n).unwrap_or_default());
    #[cfg(windows)]
    let (local, roam) = (env("LOCALAPPDATA"), env("APPDATA"));
    #[cfg(windows)]
    let roots = [
        ("Chrome", local.join("Google\\Chrome\\User Data")),
        ("Edge", local.join("Microsoft\\Edge\\User Data")),
        ("Brave", local.join("BraveSoftware\\Brave-Browser\\User Data")),
        ("Vivaldi", local.join("Vivaldi\\User Data")),
        ("Chromium", local.join("Chromium\\User Data")),
        ("Opera", roam.join("Opera Software\\Opera Stable")),
    ];
    let mut out = vec![];
    for (name, root) in roots {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).collect();
        dirs.push(root);
        dirs.sort();
        let found: Vec<PathBuf> = dirs.into_iter().map(|d| d.join("Bookmarks")).filter(|f| f.is_file()).collect();
        for f in &found {
            let profile = f.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy();
            out.push((if found.len() > 1 { format!("{name} ({profile})") } else { name.into() }, f.clone()));
        }
    }
    out
}

/// Isi berkas bookmark, bar bookmark lebih dulu. Folder diratakan karena Madify tidak memakainya.
pub fn read(raw: &[u8]) -> Option<Vec<Bookmark>> {
    fn walk(v: &serde_json::Value, out: &mut Vec<Bookmark>, depth: u32) {
        let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default();
        let url = text("url");
        if url.starts_with("http://") || url.starts_with("https://") {
            let title = if text("name").is_empty() { crate::store::host_of(url) } else { text("name") };
            out.push(Bookmark { url: url.into(), title: title.into() });
        }
        for c in v.get("children").and_then(|c| c.as_array()).into_iter().flatten().filter(|_| depth < 64) {
            walk(c, out, depth + 1);
        }
    }
    let v: serde_json::Value = serde_json::from_slice(raw).ok()?;
    let roots = v.get("roots")?;
    let mut out = vec![];
    for k in ["bookmark_bar", "other", "synced"] {
        if let Some(r) = roots.get(k) {
            walk(r, &mut out, 0);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[cfg(not(windows))]
    #[test]
    fn berkas_desktop() {
        let d = super::desktop(std::path::Path::new("/opt/a b/$x%/madify"));
        assert!(d.contains("Exec=\"/opt/a b/\\\\$x%%/madify\" %u\n"), "{d}");
    }

    #[cfg(not(windows))]
    #[test]
    fn browser_bawaan() {
        let ok = "[Added Associations]\nx-scheme-handler/https=lain.desktop\n[Default Applications]\nx-scheme-handler/https=madify.desktop;\n";
        assert!(super::handles_https(ok));
        assert!(!super::handles_https(&ok.replace("Default", "Removed")));
        assert!(!super::handles_https(&ok.replace("madify", "firefox")));
    }

    #[test]
    fn bookmark_chrome() {
        let raw = br#"{"roots":{"other":{"children":[{"name":"C","url":"https://c.id/"}]},
            "bookmark_bar":{"children":[{"name":"A","url":"https://a.id/"},{"name":"F","children":[{"name":"","url":"http://b.id/x"},
            {"name":"js","url":"javascript:alert(1)"}]}]}}}"#;
        let b = super::read(raw).unwrap();
        assert_eq!(b.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["A", "b.id", "C"]);
        assert!(super::read(b"{}").is_none() && super::read(b"rusak").is_none());
    }
}
