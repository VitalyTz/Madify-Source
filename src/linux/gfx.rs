//! Penggambar untuk Linux: Cairo dan Pango, dengan antarmuka yang sama seperti `gfx.rs` di Windows.
use crate::shared::{LOGO_L, LOGO_R};
use crate::sys::windows::Win32::{Foundation::{COLORREF, RECT}, Graphics::Gdi::{HDC, HFONT}};
use gtk::cairo::{Context, Extend, FillRule, Filter, Format, ImageSurface, LineCap, LinearGradient};
use gtk::gdk::prelude::GdkPixbufExt;
use gtk::pango::{self, Alignment, EllipsizeMode, FontDescription, Weight, SCALE};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

pub fn hit(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 0xRRGGBB menjadi COLORREF (0xBBGGRR).
pub fn cr(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16 & 0xff)
}

fn argb(c: u32) -> (f64, f64, f64, f64) {
    let f = |s: u32| (c >> s & 255) as f64 / 255.0;
    (f(16), f(8), f(0), f(24))
}

/// Gambar siap lukis. Hanya gagal bila memori habis, sama seperti alokasi biasa.
fn blank(format: Format, w: i32, h: i32) -> ImageSurface {
    ImageSurface::create(format, w.max(1), h.max(1)).expect("memori habis")
}

pub struct Image(ImageSurface);

impl Image {
    pub fn from_file(path: &std::path::Path) -> Option<Self> {
        let s = gtk::gdk_pixbuf::Pixbuf::from_file(path).ok()?.create_surface(1, None::<&gtk::gdk::Window>)?;
        ImageSurface::try_from(s).ok().map(Self)
    }
    pub fn from_surface(s: ImageSurface) -> Self {
        Self(s)
    }
    fn size(&self) -> (i32, i32) {
        (self.0.width().max(1), self.0.height().max(1))
    }
}

/// Bitmap di memori, dipakai untuk double-buffer dan cache wallpaper.
pub struct Surface {
    pub dc: HDC,
    /// Menjaga `dc` tetap hidup.
    _cr: Context,
    bmp: ImageSurface,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(_reference: HDC, w: i32, h: i32) -> Self {
        Self::wrap(blank(Format::Rgb24, w, h), w, h)
    }
    fn wrap(bmp: ImageSurface, w: i32, h: i32) -> Self {
        let cr = Context::new(&bmp).expect("memori habis");
        Self { dc: HDC(cr.to_raw_none() as _), _cr: cr, bmp, w, h }
    }
    pub fn from_pixels(reference: HDC, px: &[u32], w: i32, h: i32) -> Self {
        if w <= 0 || h <= 0 || px.len() != w as usize * h as usize {
            return Self::new(reference, w, h);
        }
        let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_ne_bytes()).collect();
        match ImageSurface::create_for_data(bytes, Format::Rgb24, w, h, w * 4) {
            Ok(bmp) => Self::wrap(bmp, w, h),
            Err(_) => Self::new(reference, w, h),
        }
    }
    /// Tampilkan memenuhi ukuran lain (dipakai sebentar saat jendela diubah ukurannya).
    pub fn stretch_to(&self, dc: HDC, x: i32, y: i32, w: i32, h: i32) {
        stamp(&context(dc), &self.bmp, (self.w, self.h), &rect(x, y, w, h));
    }
    pub fn copy_to(&self, dc: HDC, x: i32, y: i32) {
        stamp(&context(dc), &self.bmp, (self.w, self.h), &rect(x, y, self.w, self.h));
    }
}

fn context(dc: HDC) -> Context {
    // Aman: setiap HDC berasal dari Context yang masih hidup selama penggambaran.
    unsafe { Context::from_raw_none(dc.0 as _) }
}

fn stamp(c: &Context, s: &ImageSurface, (iw, ih): (i32, i32), r: &RECT) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let _ = c.save();
    c.rectangle(r.left as f64, r.top as f64, w as f64, h as f64);
    c.translate(r.left as f64, r.top as f64);
    if (w, h) != (iw, ih) {
        c.scale(w as f64 / iw.max(1) as f64, h as f64 / ih.max(1) as f64);
    }
    let _ = c.set_source_surface(s, 0.0, 0.0);
    c.source().set_extend(Extend::Pad);
    c.source().set_filter(if (w, h) == (iw, ih) { Filter::Nearest } else { Filter::Good });
    let _ = c.fill();
    let _ = c.restore();
}

/// Bit 0..15 ukuran, 16..30 ketebalan, 31 ikon: cukup disimpan di pegangannya sendiri.
pub struct Font(pub HFONT);

impl Font {
    pub fn new(px: i32, weight: i32, icon: bool) -> Self {
        Self(HFONT((px.clamp(1, 0xffff) as usize | (weight as usize) << 16 | (icon as usize) << 31) as _))
    }
}

pub fn font_px(f: HFONT) -> i32 {
    (f.0 as usize & 0xffff) as i32
}

fn is_icon(f: HFONT) -> bool {
    f.0 as usize >> 31 & 1 == 1
}

pub const FACE: &str = "Noto Sans, Liberation Sans, DejaVu Sans, Sans";

thread_local! {
    static PANGO: RefCell<Option<pango::Context>> = const { RefCell::new(None) };
    static FACES: RefCell<HashMap<usize, FontDescription>> = RefCell::new(HashMap::new());
}

fn layout(text: &str, font: &Font) -> pango::Layout {
    let l = PANGO.with_borrow_mut(|c| {
        pango::Layout::new(c.get_or_insert_with(|| {
            use pango::prelude::FontMapExt;
            pangocairo::FontMap::default().create_context()
        }))
    });
    FACES.with_borrow_mut(|m| {
        let d = m.entry(font.0 .0 as usize).or_insert_with(|| {
            let mut d = FontDescription::from_string(if is_icon(font.0) { "Material Icons" } else { FACE });
            d.set_absolute_size((font_px(font.0) * SCALE) as f64);
            if font.0 .0 as usize >> 16 & 0x7fff < 350 {
                d.set_weight(Weight::Light);
            }
            d
        });
        l.set_font_description(Some(d));
    });
    let mut one = text.chars();
    match (is_icon(font.0), one.next(), one.next()) {
        (true, Some(g), None) => l.set_text(icon(g)),
        _ => l.set_text(&text.chars().take(1000).collect::<String>()),
    }
    l
}

/// Ikon Segoe yang dipakai di kode menjadi nama ligatur di fon Material Icons.
fn icon(g: char) -> &'static str {
    match g {
        '\u{E706}' => "wb_sunny",
        '\u{E708}' => "brightness_3",
        '\u{E70F}' | '\u{E8AC}' => "edit",
        '\u{E710}' => "add",
        '\u{E711}' | '\u{E8BB}' => "close",
        '\u{E712}' => "more_horiz",
        '\u{E713}' => "settings",
        '\u{E716}' => "people",
        '\u{E718}' => "bookmark",
        '\u{E719}' => "store",
        '\u{E721}' => "search",
        '\u{E727}' => "visibility_off",
        '\u{E72A}' => "arrow_forward",
        '\u{E72B}' => "arrow_back",
        '\u{E72C}' => "refresh",
        '\u{E72E}' => "lock",
        '\u{E733}' => "block",
        '\u{E734}' => "star_border",
        '\u{E735}' => "star",
        '\u{E736}' => "chrome_reader_mode",
        '\u{E738}' | '\u{E921}' => "remove",
        '\u{E73E}' => "check",
        '\u{E740}' => "fullscreen",
        '\u{E749}' => "print",
        '\u{E74D}' => "delete",
        '\u{E74F}' => "volume_off",
        '\u{E765}' => "keyboard",
        '\u{E767}' => "volume_up",
        '\u{E768}' => "play_arrow",
        '\u{E769}' => "pause",
        '\u{E771}' => "format_paint",
        '\u{E774}' => "language",
        '\u{E77A}' => "bookmark_border",
        '\u{E77B}' => "person",
        '\u{E790}' => "palette",
        '\u{E7A7}' => "undo",
        '\u{E7BA}' => "warning",
        '\u{E7E8}' => "power_settings_new",
        '\u{E7F8}' => "laptop",
        '\u{E80F}' => "home",
        '\u{E81C}' => "history",
        '\u{E894}' => "clear_all",
        '\u{E895}' => "sync",
        '\u{E896}' => "file_download",
        '\u{E8A7}' => "open_in_new",
        '\u{E8B5}' => "input",
        '\u{E8B7}' => "folder",
        '\u{E8B9}' => "photo_library",
        '\u{E8C8}' => "content_copy",
        '\u{E8FD}' => "list",
        '\u{E916}' => "timer",
        '\u{E91B}' => "photo",
        '\u{E922}' => "crop_square",
        '\u{E923}' => "filter_none",
        '\u{E946}' => "info",
        '\u{E950}' => "memory",
        '\u{EA18}' => "security",
        '\u{EA3B}' => "lens",
        '\u{EA86}' => "extension",
        '\u{EC4A}' => "speed",
        '\u{ECAD}' => "whatshot",
        '\u{F2B7}' => "translate",
        _ => "help_outline",
    }
}

/// Kotak bersudut bulat sebagai jalur Cairo.
fn add_round(c: &Context, r: &RECT, radius: i32) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let k = radius.min(w / 2).min(h / 2) as f64;
    if w <= 0 || h <= 0 || k <= 0.0 {
        return;
    }
    let (l, t, rr, b) = (r.left as f64, r.top as f64, r.right as f64, r.bottom as f64);
    c.new_sub_path();
    c.arc(l + k, t + k, k, PI, PI + FRAC_PI_2);
    c.arc(rr - k, t + k, k, -FRAC_PI_2, 0.0);
    c.arc(rr - k, b - k, k, 0.0, FRAC_PI_2);
    c.arc(l + k, b - k, k, FRAC_PI_2, PI);
    c.close_path();
}

pub const LEFT: Alignment = Alignment::Left;
pub const CENTER: Alignment = Alignment::Center;
pub const RIGHT: Alignment = Alignment::Right;

pub struct Canvas(Context);

impl Canvas {
    pub fn new(dc: HDC) -> Self {
        Self(context(dc))
    }

    fn color(&self, c: u32) {
        let (r, g, b, a) = argb(c);
        self.0.set_source_rgba(r, g, b, a);
    }

    pub fn fill(&self, r: &RECT, rgb: u32) {
        self.shade(r, 0xff00_0000 | rgb);
    }

    /// Lapisan warna tembus pandang di atas satu area.
    pub fn shade(&self, r: &RECT, argb: u32) {
        self.color(argb);
        self.0.rectangle(r.left as f64, r.top as f64, (r.right - r.left).max(0) as f64, (r.bottom - r.top).max(0) as f64);
        let _ = self.0.fill();
    }

    /// Kotak bersudut bulat; warna 0xAARRGGBB.
    pub fn round(&self, r: &RECT, radius: i32, argb: u32) {
        self.round2(r, radius, argb, argb);
    }

    /// Kotak bersudut bulat dengan gradasi warna dari kiri ke kanan.
    pub fn round2(&self, r: &RECT, radius: i32, argb: u32, argb2: u32) {
        self.shape(r, argb, argb2, |c| add_round(c, r, radius));
    }

    /// Bingkai bersudut bulat setebal `t`, digambar di dalam `r`.
    pub fn ring(&self, r: &RECT, radius: i32, t: i32, argb: u32, argb2: u32) {
        let inner = RECT { left: r.left + t, top: r.top + t, right: r.right - t, bottom: r.bottom - t };
        self.shape(r, argb, argb2, |c| {
            add_round(c, r, radius);
            add_round(c, &inner, radius - t);
        });
    }

    /// Tutup keempat sudut `r` dengan warna latar, supaya gambar di dalamnya tampak bersudut bulat.
    pub fn corners(&self, r: &RECT, radius: i32, argb: u32) {
        self.shape(r, argb, argb, |c| {
            c.rectangle(r.left as f64 - 1.0, r.top as f64 - 1.0, (r.right - r.left + 2) as f64, (r.bottom - r.top + 2) as f64);
            add_round(c, r, radius);
        });
    }

    fn shape(&self, r: &RECT, a: u32, b: u32, build: impl FnOnce(&Context)) {
        if r.right <= r.left || r.bottom <= r.top {
            return;
        }
        if a == b {
            self.color(a);
        } else {
            self.gradient((r.left as f64 - 1.0, 0.0), (r.right as f64 + 1.0, 0.0), a, b);
        }
        self.0.new_path();
        build(&self.0);
        self.0.set_fill_rule(FillRule::EvenOdd);
        let _ = self.0.fill();
    }

    fn gradient(&self, p: (f64, f64), q: (f64, f64), a: u32, b: u32) {
        let g = LinearGradient::new(p.0, p.1, q.0, q.1);
        for (at, c) in [(0.0, a), (1.0, b)] {
            let (r, gr, bl, al) = argb(c);
            g.add_color_stop_rgba(at, r, gr, bl, al);
        }
        let _ = self.0.set_source(&g);
    }

    /// Busur setebal `t` di dalam `r`; sudut dalam derajat, 0 = kanan.
    pub fn arc(&self, r: &RECT, t: i32, argb: u32, start: f32, sweep: f32) {
        let t = t.max(1) as f64;
        let k = ((r.right - r.left) as f64 - t) / 2.0;
        if k <= 0.0 {
            return;
        }
        let (x, y) = ((r.left + r.right) as f64 / 2.0, (r.top + r.bottom) as f64 / 2.0);
        self.color(argb);
        self.0.set_line_width(t);
        self.0.set_line_cap(if sweep < 360.0 { LineCap::Round } else { LineCap::Butt });
        self.0.new_path();
        self.0.arc(x, y, k, (start as f64).to_radians(), ((start + sweep) as f64).to_radians());
        let _ = self.0.stroke();
    }

    /// Logo Madify: huruf M dari dua lidah api, digambar sebagai vektor.
    pub fn logo(&self, x: i32, y: i32, size: i32) {
        let k = size as f64 / 100.0;
        for (pts, top, a, b) in [(LOGO_L, 16.0, 0xffff_7a2f, 0xffa3_125e), (LOGO_R, 3.0, 0xffff_d84a, 0xffff_4b2b)] {
            let p: Vec<(f64, f64)> = pts.chunks(2).map(|c| (x as f64 + c[0] as f64 * k, y as f64 + c[1] as f64 * k)).collect();
            self.gradient((0.0, y as f64 + top * k), (0.0, y as f64 + 96.0 * k), a, b);
            self.0.new_path();
            self.0.move_to(p[0].0, p[0].1);
            for c in p[1..].chunks_exact(3) {
                self.0.curve_to(c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1);
            }
            self.0.close_path();
            let _ = self.0.fill();
        }
    }

    pub fn image(&self, img: &Image, r: &RECT) {
        stamp(&self.0, &img.0, img.size(), r);
    }

    /// Gambar yang dipotong menjadi bersudut bulat.
    pub fn image_round(&self, img: &Image, r: &RECT, radius: i32) {
        let _ = self.0.save();
        self.0.new_path();
        add_round(&self.0, r, radius);
        self.0.clip();
        self.image(img, r);
        let _ = self.0.restore();
    }

    /// Gambar memenuhi area tanpa mengubah rasio (seperti "cover").
    pub fn cover(&self, img: &Image, w: i32, h: i32) {
        let (iw, ih) = img.size();
        let k = (w as f64 / iw as f64).max(h as f64 / ih as f64);
        let (dw, dh) = ((iw as f64 * k).ceil() as i32, (ih as f64 * k).ceil() as i32);
        self.image(img, &rect((w - dw) / 2, (h - dh) / 2, dw, dh));
    }

    pub fn text(&self, s: &str, r: &RECT, font: &Font, rgb: u32, align: Alignment) {
        let w = r.right - r.left;
        if s.is_empty() || w <= 0 {
            return;
        }
        let l = layout(s, font);
        l.set_single_paragraph_mode(true);
        // Ikon di kotak sempit tetap utuh di tengah, bukan dipotong menjadi titik-titik.
        let x = if is_icon(font.0) {
            r.left as f64 + (w as f64 - l.size().0 as f64 / SCALE as f64) / 2.0
        } else {
            l.set_width(w * SCALE);
            l.set_ellipsize(EllipsizeMode::End);
            l.set_alignment(align);
            r.left as f64
        };
        let h = l.size().1 as f64 / SCALE as f64;
        self.color(0xff00_0000 | rgb);
        self.0.move_to(x, (r.top as f64 + ((r.bottom - r.top) as f64 - h) / 2.0).round());
        pangocairo::functions::show_layout(&self.0, &l);
    }

    /// Teks beberapa baris.
    pub fn para(&self, s: &str, r: &RECT, font: &Font, rgb: u32) {
        let l = layout(s, font);
        l.set_width((r.right - r.left).max(1) * SCALE);
        l.set_wrap(pango::WrapMode::WordChar);
        self.color(0xff00_0000 | rgb);
        self.0.move_to(r.left as f64, r.top as f64);
        pangocairo::functions::show_layout(&self.0, &l);
    }

    pub fn para_height(&self, s: &str, w: i32, font: &Font) -> i32 {
        let l = layout(s, font);
        l.set_width(w.max(1) * SCALE);
        l.set_wrap(pango::WrapMode::WordChar);
        (l.size().1 + SCALE - 1) / SCALE
    }

    pub fn text_width(&self, s: &str, font: &Font) -> i32 {
        if s.is_empty() {
            return 0;
        }
        let l = layout(s, font);
        l.set_single_paragraph_mode(true);
        (l.size().0 + SCALE - 1) / SCALE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Setiap ikon di kode punya padanan, dan fonnya benar-benar memuat gambar itu (bukan mengeja namanya).
    #[test]
    fn ikon_lengkap() {
        let s = Surface::new(HDC::default(), 10, 10);
        let (c, f) = (Canvas::new(s.dc), Font::new(20, 400, true));
        for src in [include_str!("../app.rs"), include_str!("../ui.rs"), include_str!("../dl.rs"), include_str!("../ext.rs"), include_str!("../intro.rs")] {
            for p in src.split("\\u{").skip(1) {
                let Some(g) = p.split('}').next().and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) else { continue };
                if ('\u{E000}'..='\u{F8FF}').contains(&g) {
                    assert_ne!(icon(g), "help_outline", "{:x}", g as u32);
                    let w = c.text_width(&g.to_string(), &f);
                    assert!((15..=25).contains(&w), "{} lebarnya {w}", icon(g));
                }
            }
        }
    }

    #[test]
    fn warna_dan_salinan() {
        let a = Surface::from_pixels(HDC::default(), &[0x102030; 16], 4, 4);
        let mut b = Surface::new(HDC::default(), 8, 8);
        Canvas::new(b.dc).fill(&rect(0, 0, 8, 8), 0xff0000);
        a.copy_to(b.dc, 4, 4);
        b._cr = Context::new(blank(Format::Rgb24, 1, 1)).unwrap();
        let (st, px) = (b.bmp.stride() as usize, b.bmp.data().unwrap());
        let at = |x: usize, y: usize| u32::from_ne_bytes(px[y * st + x * 4..][..4].try_into().unwrap()) & 0xffffff;
        assert_eq!((at(1, 1), at(5, 5)), (0xff0000, 0x102030));
    }
}
