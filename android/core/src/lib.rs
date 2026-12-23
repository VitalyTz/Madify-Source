//! Inti Madify untuk Android: pengaturan, bookmark, riwayat, sesi, pemblokir iklan, terjemahan,
//! dan wallpaper. Berkasnya sama dengan versi desktop; Java hanya menggambar layar dan memegang WebView.
#![allow(dead_code)]

#[path = "../../../src/lang.rs"]
mod lang;
#[path = "../../../src/scene.rs"]
mod scene;
#[path = "../../../src/shared.rs"]
mod shared;
#[path = "../../../src/store.rs"]
mod store;

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jintArray, jstring};
use jni::JNIEnv;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use store::*;

/// Sama dengan `ui::THEMES`: nama, dua warna api, dan warna campuran latar.
const THEMES: [(&str, u32, u32, u32); 12] = [
    ("Api", 0xe02a55, 0xffa63a, 0x7a55b0),
    ("Ungu", 0x7b3cff, 0xff6ac8, 0x7b3cff),
    ("Laut", 0x2468ff, 0x2ee6d0, 0x2468d0),
    ("Hutan", 0x12996a, 0xb6e34a, 0x1a9a62),
    ("Emas", 0xb4631a, 0xffdc80, 0xb88020),
    ("Mawar", 0xff2f74, 0xffa9a0, 0xe03a78),
    ("Es", 0x1c8fd6, 0x9be8ff, 0x4aa8d8),
    ("Neon", 0xff2bd6, 0x22e0ff, 0x9a2be8),
    ("Senja", 0xf0562a, 0x9a4dff, 0xc84a60),
    ("Matcha", 0x5a8f3c, 0xd9e8a0, 0x7a9a4a),
    ("Kopi", 0x7a4a2c, 0xe0b083, 0x9a5f38),
    ("Grafit", 0x5a6472, 0xb9c2cf, 0x78828f),
];

static ADBLOCK: AtomicBool = AtomicBool::new(true);
static CORE: Mutex<Option<Core>> = Mutex::new(None);

struct Core {
    dir: PathBuf,
    set: Settings,
    marks: Vec<Bookmark>,
    history: Vec<Visit>,
    dirty: bool,
}

fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let f = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t) as u32) << s
    };
    f(16) | f(8) | f(0)
}

/// Warna yang sama dengan `app::colors`, siap dipakai Android (alfa penuh).
fn look(theme: usize, dark: bool) -> Value {
    let (_, a, b, tint) = THEMES[theme.min(THEMES.len() - 1)];
    let m = |base: u32, t: f32| 0xff00_0000 | lerp(base, tint, t);
    let (bar, field, text, dim, hover, page) = if dark {
        (m(0x141318, 0.08), m(0x232228, 0.13), 0xfff5_f3f8u32, m(0xa9a6af, 0.12), m(0x323138, 0.22), m(0x0f0e12, 0.045))
    } else {
        (m(0xd3d1d7, 0.10), m(0xecebee, 0.05), 0xff23_1f2au32, m(0x5a5661, 0.12), m(0xc3c1c9, 0.18), m(0xdddbe0, 0.07))
    };
    let accent = 0xff00_0000 | lerp(a, b, if dark { 0.7 } else { 0.15 });
    json!({ "bar": bar, "field": field, "text": text, "dim": dim, "hover": hover, "page": page,
            "a": 0xff00_0000 | a, "b": 0xff00_0000 | b, "accent": accent })
}

impl Core {
    fn open(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let c = Self {
            set: load(&dir, "pengaturan.json").unwrap_or_default(),
            // Seperti versi desktop, home page baru tidak kosong.
            marks: load(&dir, "bookmark.json").unwrap_or_else(|| {
                [("https://www.google.com/", "Google"), ("https://www.youtube.com/", "YouTube"), ("https://mail.google.com/", "Gmail")]
                    .map(|(u, t)| Bookmark { url: u.into(), title: t.into() })
                    .into()
            }),
            history: load(&dir, "riwayat.json").unwrap_or_default(),
            dir,
            dirty: false,
        };
        c.apply();
        c
    }

    fn apply(&self) {
        lang::set(self.set.lang);
        ADBLOCK.store(self.set.adblock, Ordering::Relaxed);
    }

    /// Satu pintu untuk Java. None berarti perintah atau isiannya salah.
    fn call(&mut self, cmd: &str, a: Value) -> Option<Value> {
        let text = |k: &str| a[k].as_str().map(str::to_string);
        Some(match cmd {
            "settings" => {
                let mut v = serde_json::to_value(&self.set).ok()?;
                let new = a.as_object()?;
                if !new.is_empty() {
                    v.as_object_mut()?.extend(new.clone());
                    self.set = serde_json::from_value(v.clone()).ok()?;
                    self.apply();
                    save(&self.dir, "pengaturan.json", &self.set);
                }
                v
            }
            "look" => look(self.set.accent, a["dark"].as_bool()?),
            "names" => json!({
                "engines": ENGINES.map(|e| e.0),
                "langs": lang::LANGS.map(|l| l.0),
                "themes": THEMES.map(|t| lang::tr(t.0)),
                "walls": scene::NAMES.map(lang::tr),
            }),
            "resolve" => resolve(&text("q")?, self.set.engine).into(),
            "suggest" => json!(suggest(&text("q")?, &self.marks, &self.history, 8)),
            "marks" => json!(self.marks),
            // Tambah, atau hapus bila sudah ada. Hasilnya: sekarang tersimpan atau tidak.
            "mark" => {
                let url = text("url")?;
                let n = self.marks.len();
                self.marks.retain(|m| m.url != url);
                let added = self.marks.len() == n;
                if added {
                    self.marks.push(Bookmark { url, title: text("title")? });
                }
                save(&self.dir, "bookmark.json", &self.marks);
                added.into()
            }
            "history" => {
                let q = text("q")?.to_lowercase();
                let hit = |v: &&Visit| v.url.to_lowercase().contains(&q) || v.title.to_lowercase().contains(&q);
                json!(self.history.iter().rev().filter(hit).take(1000).collect::<Vec<_>>())
            }
            "visit" => {
                let (url, title) = (text("url")?, text("title")?);
                if !url.starts_with("http") {
                    return None;
                }
                self.dirty = true;
                match self.history.last_mut() {
                    // Judulnya baru diketahui setelah halaman dimuat.
                    Some(v) if v.url == url => v.title = title,
                    _ => self.history.push(Visit { url, title, time: now() }),
                }
                let n = self.history.len().saturating_sub(HISTORY_MAX);
                self.history.drain(..n);
                Value::Null
            }
            "unvisit" => {
                let (url, time) = (text("url")?, a["time"].as_u64()?);
                self.history.retain(|v| v.url != url || v.time != time);
                self.dirty = true;
                self.flush()
            }
            "forget" => {
                self.history.clear();
                self.dirty = true;
                self.flush()
            }
            "flush" => self.flush(),
            "session" => json!(load::<Session>(&self.dir, "sesi.json").unwrap_or_default()),
            "keep" => save(&self.dir, "sesi.json", &serde_json::from_value::<Session>(a).ok()?).into(),
            "adclean" => shared::ADCLEAN.into(),
            "reader" => shared::READER_JS.replace("__DARK__", &a["dark"].as_bool()?.to_string()).into(),
            _ => return None,
        })
    }

    fn flush(&mut self) -> Value {
        if self.dirty {
            self.dirty = !save(&self.dir, "riwayat.json", &self.history);
        }
        (!self.dirty).into()
    }
}

fn arg(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

fn ret(env: &JNIEnv, s: &str) -> jstring {
    env.new_string(s).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[no_mangle]
pub extern "system" fn Java_io_github_vitalytz_madify_Core_open(mut env: JNIEnv, _: JClass, dir: JString) {
    let dir = arg(&mut env, &dir);
    *CORE.lock().unwrap() = Some(Core::open(dir.into()));
}

#[no_mangle]
pub extern "system" fn Java_io_github_vitalytz_madify_Core_call(mut env: JNIEnv, _: JClass, cmd: JString, a: JString) -> jstring {
    let (cmd, a) = (arg(&mut env, &cmd), arg(&mut env, &a));
    let a = serde_json::from_str(&a).unwrap_or_default();
    let v = CORE.lock().unwrap().as_mut().and_then(|c| c.call(&cmd, a)).unwrap_or_default();
    ret(&env, &v.to_string())
}

#[no_mangle]
pub extern "system" fn Java_io_github_vitalytz_madify_Core_tr(mut env: JNIEnv, _: JClass, key: JString) -> jstring {
    let key = arg(&mut env, &key);
    ret(&env, lang::tr(&key))
}

/// Dipanggil thread mesin web untuk setiap permintaan, jadi tidak menyentuh kunci `CORE`.
#[no_mangle]
pub extern "system" fn Java_io_github_vitalytz_madify_Core_blocked(mut env: JNIEnv, _: JClass, url: JString) -> jboolean {
    (ADBLOCK.load(Ordering::Relaxed) && is_blocked(&arg(&mut env, &url))) as jboolean
}

#[no_mangle]
pub extern "system" fn Java_io_github_vitalytz_madify_Core_paint(env: JNIEnv, _: JClass, scene: jint, hour: jint, w: jint, h: jint) -> jintArray {
    let px: Vec<jint> = scene::render(scene.max(0) as usize, 0.5, scene::phase(hour as u16), w.max(0) as usize, h.max(0) as usize)
        .into_iter()
        .map(|p| (p | 0xff00_0000) as jint)
        .collect();
    let Ok(out) = env.new_int_array(px.len() as jint) else { return std::ptr::null_mut() };
    let _ = env.set_int_array_region(&out, 0, &px);
    out.into_raw()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perintah_java() {
        let dir = std::env::temp_dir().join(format!("madify-android-{}", std::process::id()));
        let mut c = Core::open(dir.clone());
        assert_eq!(c.call("settings", json!({ "engine": 1 })).unwrap()["engine"], 1);
        assert_eq!(c.call("resolve", json!({ "q": "a b" })).unwrap(), "https://duckduckgo.com/?q=a+b");
        assert!(c.call("settings", json!({ "engine": "x" })).is_none() && c.set.engine == 1);

        let m = json!({ "url": "https://a.id/", "title": "A" });
        assert_eq!(c.call("mark", m.clone()).unwrap(), true);
        assert_eq!(c.call("mark", m.clone()).unwrap(), false);

        c.call("visit", json!({ "url": "https://b.id/", "title": "" }));
        c.call("visit", json!({ "url": "https://b.id/", "title": "Bé 🔥" }));
        assert!(c.call("visit", json!({ "url": "about:blank", "title": "" })).is_none());
        let h = c.call("history", json!({ "q": "bé" })).unwrap();
        assert_eq!((h.as_array().unwrap().len(), &h[0]["title"]), (1, &json!("Bé 🔥")));

        let s = json!({ "tabs": [{ "url": "https://b.id/", "title": "B", "group": 2 }], "active": 0, "groups": [{ "color": 2, "name": "G" }] });
        assert_eq!(c.call("keep", s).unwrap(), true);
        assert_eq!(c.call("flush", json!({})).unwrap(), true);

        let mut c = Core::open(dir.clone());
        assert_eq!((c.set.engine, c.history.len()), (1, 1));
        let s = c.call("session", json!({})).unwrap();
        assert_eq!((&s["tabs"][0]["group"], &s["groups"][0]["name"]), (&json!(2), &json!("G")));
        c.call("forget", json!({}));
        assert!(Core::open(dir.clone()).history.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Setiap teks yang dilewatkan ke tr/trf di Java harus ada di kamus.
    #[test]
    fn semua_kunci_java_ada() {
        let keys: Vec<&str> = include_str!("../../../assets/lang.txt").lines().filter_map(|l| l.split('|').next()).collect();
        let mut n = 0;
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src/main/java/io/github/vitalytz/madify")).unwrap() {
            let src = std::fs::read_to_string(f.unwrap().path()).unwrap();
            // Semua teks di dalam tr(...), termasuk pilihan seperti tr(a ? "x" : "y").
            for part in src.split("tr(").skip(1).chain(src.split("trf(").skip(1)) {
                let (mut depth, mut key, mut quoted) = (0, String::new(), false);
                for c in part.chars() {
                    match (quoted, c) {
                        (true, '"') => {
                            assert!(keys.contains(&key.as_str()), "belum diterjemahkan: {key}");
                            n += 1;
                            quoted = false;
                            key.clear();
                        }
                        (true, c) => key.push(c),
                        (false, '"') => quoted = true,
                        (false, '(') => depth += 1,
                        (false, ')') if depth > 0 => depth -= 1,
                        (false, ')' | ',') => break,
                        _ => {}
                    }
                }
            }
        }
        assert!(n > 50);
    }
}
