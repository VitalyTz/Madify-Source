#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
// Sebagian fitur bersama hanya ada di Windows (ekstensi, jendela kecil video, DNS).
#![cfg_attr(not(windows), allow(dead_code))]
//! Madify: browser ringan. Jendela, tab, dan semua halaman bawaan digambar langsung oleh Rust;
//! mesin web hanya dinyalakan saat ada situs yang dibuka. Windows: `win`, Linux: folder `linux`.
mod app;
mod crx;
#[cfg_attr(not(windows), path = "linux/engine.rs")]
mod engine;
#[cfg_attr(not(windows), path = "linux/gfx.rs")]
mod gfx;
mod google;
mod lang;
mod scene;
mod shared;
mod shell;
mod store;
#[cfg(not(windows))]
#[path = "linux/sys.rs"]
mod sys;
mod update;
#[cfg(windows)]
#[path = "win.rs"]
mod os;
#[cfg(not(windows))]
#[path = "linux/main.rs"]
mod os;

use os::{frame_mode, pick_image, system_dark, EXTWIN};

fn main() {
    os::main();
}
