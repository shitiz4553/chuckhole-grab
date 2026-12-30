//! The monster, and what's around it. Its shapes are on the same grid of 200 as Chuckhole's, so that it fits in there later.
use std::sync::atomic::{AtomicU16, Ordering::Relaxed};
use tiny_skia::*;

pub type Rgb = (u8, u8, u8);
pub const INK: Rgb = (29, 18, 51);
pub const WHITE: Rgb = (255, 255, 255);
pub const PINK: Rgb = (255, 92, 154);
pub const SUN: Rgb = (255, 200, 40);
pub const MINT: Rgb = (44, 204, 141);
pub const BLUE: Rgb = (47, 123, 255);
const DEEP: Rgb = (22, 13, 41);
const RED: Rgb = (232, 62, 78);
/// What it can be: its colour, the darker one below, and the lighter one of its hands.
pub const COATS: [(Rgb, Rgb, Rgb); 7] = [
    (MINT, (24, 158, 108), (92, 226, 172)), ((72, 150, 255), (38, 104, 206), (132, 188, 255)), ((255, 122, 172), (214, 74, 128), (255, 170, 204)), ((255, 178, 52), (216, 132, 20), (255, 206, 118)),
    ((160, 116, 255), (114, 72, 212), (192, 160, 255)), ((255, 124, 84), (212, 80, 44), (255, 166, 136)), ((120, 128, 150), (80, 88, 110), (160, 168, 190)),
];
/// Nothing, a party hat, a crown, headphones, a bow, cool glasses, and a winter hat.
pub const HATS: usize = 7;
static SUIT: AtomicU16 = AtomicU16::new(0);
pub fn dress(color: u8, hat: u8) { SUIT.store((color as u16) << 8 | hat as u16, Relaxed) }
pub fn suit() -> (u8, u8) { let s = SUIT.load(Relaxed); ((s >> 8) as u8, s as u8) }
pub fn coat() -> (Rgb, Rgb, Rgb) { COATS[suit().0 as usize % COATS.len()] }

/// What the note, the card and the settings are made of: light or dark.
#[derive(Clone, Copy)]
pub struct Skin { pub back: Rgb, pub ink: Rgb, pub soft: Rgb, pub bad: Rgb, pub rim: f32 }
pub fn skin(dark: bool) -> Skin {
    if dark { Skin { back: INK, ink: WHITE, soft: (206, 198, 224), bad: (255, 170, 160), rim: 0.10 } } else { Skin { back: (254, 253, 255), ink: INK, soft: (108, 98, 130), bad: (200, 48, 60), rim: 0.16 } }
}
/// One of the round cards everything is on.
pub fn sheet(px: &mut Pixmap, k: &Skin, w: f32, h: f32, r: f32, s: f32) {
    let t = Transform::identity();
    fill(px, round(0.0, 0.0, w, h, r), k.back, 0.98, t);
    if let Some(p) = round(0.6 * s, 0.6 * s, w - 1.2 * s, h - 1.2 * s, r - 0.6 * s).and_then(|p| p.stroke(&Stroke { width: 1.2 * s, ..Default::default() }, 2.0)) { fill(px, Some(p), k.ink, k.rim, t) }
}

pub fn paint(c: Rgb, a: f32) -> Paint<'static> { let mut p = Paint::default(); p.set_color(Color::from_rgba(c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, a.clamp(0.0, 1.0)).unwrap()); p.anti_alias = true; p }
pub fn round(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.4477;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y); p.line_to(x + w - r, y); p.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    p.line_to(x + w, y + h - r); p.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h); p.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    p.line_to(x, y + r); p.cubic_to(x, y + k, x + k, y, x + r, y); p.close();
    p.finish()
}
fn oval(x: f32, y: f32, a: f32, b: f32) -> Option<Path> { Rect::from_ltrb(x - a, y - b, x + a, y + b).and_then(PathBuilder::from_oval) }
pub fn fill(px: &mut Pixmap, p: Option<Path>, c: Rgb, a: f32, t: Transform) { if let Some(p) = p { px.fill_path(&p, &paint(c, a), FillRule::Winding, t, None); } }

/// How it is: how far its mouth is open, where it looks, and whether it holds on to the edge of a video.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Mood { pub open: f32, pub eyes: (f32, f32), pub hold: bool, pub happy: bool, pub sad: bool }

pub fn dressed(px: &mut Pixmap, m: Mood, t: Transform, color: u8, hat: u8) {
    let (body_c, shade, hand) = COATS[color as usize % COATS.len()];
    let o = m.open.clamp(0.0, 1.0);
    let mut f = |p: Option<Path>, c: Rgb, a: f32| fill(px, p, c, a, t);
    let line = |b: PathBuilder, w: f32| b.finish().and_then(|p| p.stroke(&Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }, 2.0));
    // Two small feelers with a play sign's colour at their ends.
    for s in if [0, 5].contains(&hat) { &[-1.0f32, 1.0][..] } else { &[] } {
        let mut b = PathBuilder::new();
        b.move_to(100.0 + s * 34.0, 34.0);
        b.quad_to(100.0 + s * 42.0, 10.0, 100.0 + s * 58.0, 4.0);
        f(line(b, 11.0), shade, 1.0);
        f(oval(100.0 + s * 61.0, 3.0, 13.0, 13.0), SUN, 1.0);
    }
    let body = || round(14.0, 24.0, 172.0, 166.0, 74.0);
    f(body().and_then(|p| p.transform(Transform::from_translate(1.5, 7.0))), shade, 1.0);
    f(body(), body_c, 1.0);
    // The mouth.
    let (y, rx, ry) = (134.0 - 4.0 * o, 50.0 + 12.0 * o, if m.sad { 10.0 } else { 25.0 + 22.0 * o });
    if m.sad {
        let mut b = PathBuilder::new();
        b.move_to(66.0, y + 12.0); b.quad_to(100.0, y - 18.0, 134.0, y + 12.0);
        f(line(b, 11.0), DEEP, 1.0);
    } else {
        let (top, low) = (y - ry * 0.55, y + ry);
        let mut b = PathBuilder::new();
        b.move_to(100.0 - rx, top); b.quad_to(100.0, top - ry * 0.3, 100.0 + rx, top); b.quad_to(100.0 + rx, low, 100.0, low); b.quad_to(100.0 - rx, low, 100.0 - rx, top); b.close();
        f(b.finish(), DEEP, 1.0);
        f(oval(100.0, low - ry * 0.3, rx * 0.46, ry * 0.24), PINK, 1.0);
        for s in [-1.0f32, 1.0] {
            let x = 100.0 + s * rx * 0.45;
            let mut b = PathBuilder::new();
            b.move_to(x - 13.0, top - ry * 0.10); b.quad_to(x, top - ry * 0.16, x + 13.0, top - ry * 0.10); b.quad_to(x + 9.0, top + 15.0, x, top + 17.0); b.quad_to(x - 9.0, top + 15.0, x - 13.0, top - ry * 0.10); b.close();
            f(b.finish(), WHITE, 1.0);
        }
    }
    for s in [-1.0f32, 1.0] {
        let (x, y, r) = (100.0 + s * 33.0, 78.0, 25.0);
        if m.happy {
            let mut b = PathBuilder::new();
            b.move_to(x - r * 0.75, y + r * 0.35); b.quad_to(x, y - r, x + r * 0.75, y + r * 0.35);
            f(line(b, 11.0), INK, 1.0);
            continue;
        }
        f(oval(x, y, r, r), WHITE, 1.0);
        f(oval(x + m.eyes.0 * 9.0, y + m.eyes.1 * 9.0, 13.0, 13.0), INK, 1.0);
        f(oval(x + m.eyes.0 * 9.0 + 4.5, y + m.eyes.1 * 9.0 - 5.0, 4.5, 4.5), WHITE, 1.0);
    }
    wear(px, hat, t);
    if m.hold {
        for s in [-1.0f32, 1.0] { fill(px, round(100.0 + s * 64.0 - 22.0, 172.0, 44.0, 32.0, 16.0), shade, 1.0, t); fill(px, round(100.0 + s * 64.0 - 22.0, 168.0, 44.0, 30.0, 15.0), hand, 1.0, t); }
    }
}
fn wear(px: &mut Pixmap, hat: u8, t: Transform) {
    let mut f = |p: Option<Path>, c: Rgb, a: f32| fill(px, p, c, a, t);
    let line = |b: PathBuilder, w: f32| b.finish().and_then(|p| p.stroke(&Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }, 2.0));
    let shape = |l: &[(f32, f32)]| { let mut b = PathBuilder::new(); b.move_to(l[0].0, l[0].1); for p in &l[1..] { b.line_to(p.0, p.1) } b.close(); b.finish() };
    match hat {
        1 => {
            f(shape(&[(62.0, 34.0), (100.0, -40.0), (138.0, 34.0)]), PINK, 1.0);
            f(shape(&[(72.3, 14.0), (81.5, -4.0), (128.0, 14.5), (134.0, 26.0)]), SUN, 1.0);
            f(oval(100.0, 34.0, 39.0, 8.0), (214, 58, 116), 1.0);
            f(oval(100.0, -42.0, 13.0, 13.0), WHITE, 1.0);
        }
        2 => {
            f(shape(&[(54.0, 38.0), (46.0, -14.0), (76.0, 10.0), (100.0, -30.0), (124.0, 10.0), (154.0, -14.0), (146.0, 38.0)]), SUN, 1.0);
            f(round(54.0, 26.0, 92.0, 14.0, 6.0), (230, 156, 14), 1.0);
            for (x, y, c) in [(46.0, -16.0, PINK), (100.0, -32.0, BLUE), (154.0, -16.0, PINK)] { f(oval(x, y, 8.5, 8.5), c, 1.0) }
        }
        3 => {
            let mut b = PathBuilder::new();
            b.move_to(12.0, 92.0); b.cubic_to(8.0, -14.0, 192.0, -14.0, 188.0, 92.0);
            f(line(b, 14.0), (104, 92, 140), 1.0);
            for x in [-2.0, 172.0] { f(round(x, 74.0, 30.0, 54.0, 14.0), PINK, 1.0); f(round(x + if x < 0.0 { 18.0 } else { 0.0 }, 78.0, 12.0, 46.0, 6.0), INK, 1.0) }
        }
        4 => {
            for s in [-1.0f32, 1.0] {
                let mut b = PathBuilder::new();
                b.move_to(138.0, 26.0); b.quad_to(138.0 + s * 24.0, -14.0, 138.0 + s * 48.0, 2.0); b.quad_to(138.0 + s * 54.0, 30.0, 138.0 + s * 44.0, 52.0); b.quad_to(138.0 + s * 20.0, 52.0, 138.0, 26.0); b.close();
                f(b.finish(), RED, 1.0);
            }
            f(oval(138.0, 26.0, 13.0, 13.0), (190, 36, 54), 1.0);
        }
        5 => {
            let mut b = PathBuilder::new();
            b.move_to(16.0, 66.0); b.line_to(184.0, 66.0);
            f(line(b, 9.0), INK, 1.0);
            for x in [36.0, 104.0] { f(round(x, 58.0, 60.0, 42.0, 17.0), INK, 1.0); f(shape(&[(x + 13.0, 91.0), (x + 28.0, 65.0), (x + 37.0, 65.0), (x + 22.0, 91.0)]), WHITE, 0.28) }
        }
        6 => {
            let mut b = PathBuilder::new();
            b.move_to(46.0, 30.0); b.quad_to(64.0, -46.0, 122.0, -38.0); b.quad_to(164.0, -30.0, 172.0, 8.0); b.quad_to(150.0, -8.0, 138.0, 0.0); b.line_to(154.0, 30.0); b.close();
            f(b.finish(), RED, 1.0);
            f(round(36.0, 16.0, 128.0, 28.0, 14.0), WHITE, 1.0);
            f(oval(174.0, 14.0, 15.0, 15.0), WHITE, 1.0);
        }
        _ => {}
    }
}
/// At a place, this big.
pub fn at(px: &mut Pixmap, m: Mood, x: f32, y: f32, size: f32) { let (c, h) = suit(); in_suit(px, m, x, y, size, c, h) }
/// With a tall hat it's a little smaller, so that all of it has room.
pub fn in_suit(px: &mut Pixmap, m: Mood, x: f32, y: f32, size: f32, color: u8, hat: u8) {
    let (whole, dx, dy) = if [1, 2, 4, 6].contains(&hat) { (254.0, 27.0, 56.0) } else { (212.0, 6.0, 10.0) };
    dressed(px, m, Transform::from_translate(dx, dy).post_scale(size / whole, size / whole).post_translate(x, y), color, hat)
}
/// Where its mouth is, from its own corner, if it's this big.
pub fn mouth(size: f32) -> (f32, f32) { if [1, 2, 4, 6].contains(&suit().1) { (size * 0.5, size * 0.75) } else { (size * 0.5, size * 0.68) } }

pub struct Letters(fontdue::Font);
impl Letters {
    pub fn new() -> Self { Letters(fontdue::Font::from_bytes(super::host::FONT, Default::default()).expect("the font")) }
    pub fn wide(&self, t: &str, size: f32) -> f32 { t.chars().map(|c| self.0.metrics(c, size).advance_width).sum() }
    /// Short words on buttons. `y` is the line they stand on.
    pub fn put(&self, px: &mut Pixmap, t: &str, x: f32, y: f32, size: f32, c: Rgb) {
        let mut x = x;
        for ch in t.chars() {
            let (m, d) = self.0.rasterize(ch, size);
            blend(px, &d, m.width, (x + m.xmin as f32).round() as i32, (y - m.ymin as f32 - m.height as f32).round() as i32, c, 1.0);
            x += m.advance_width;
        }
    }
}
/// Lays letters on it: how dark each dot of them is.
pub fn blend(px: &mut Pixmap, d: &[u8], w: usize, x: i32, y: i32, c: Rgb, a: f32) {
    let (pw, ph) = (px.width() as i32, px.height() as i32);
    let out = px.data_mut();
    for (i, v) in d.iter().enumerate().filter(|v| *v.1 > 0) {
        let (x, y) = (x + (i % w.max(1)) as i32, y + (i / w.max(1)) as i32);
        if x < 0 || y < 0 || x >= pw || y >= ph { continue }
        let (o, k) = (((y * pw + x) * 4) as usize, *v as f32 / 255.0 * a);
        for (j, c) in [c.0, c.1, c.2, 255].into_iter().enumerate() { out[o + j] = (c as f32 * k + out[o + j] as f32 * (1.0 - k)).round().min(255.0) as u8 }
    }
}
/// Small signs: a cross, a folder, a play sign, a paper plane, a wheel for settings, and music.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sign { Cross, Folder, Play, Plane, Gear, Tune }
pub fn sign(px: &mut Pixmap, s: Sign, x: f32, y: f32, size: f32, c: Rgb) {
    let t = Transform::from_scale(size / 24.0, size / 24.0).post_translate(x, y);
    let mut b = PathBuilder::new();
    match s {
        Sign::Cross => { b.move_to(6.0, 6.0); b.line_to(18.0, 18.0); b.move_to(18.0, 6.0); b.line_to(6.0, 18.0); let p = b.finish().and_then(|p| p.stroke(&Stroke { width: 3.0, line_cap: LineCap::Round, ..Default::default() }, 3.0)); return fill(px, p, c, 1.0, t) }
        Sign::Gear => {
            for i in 0..8 { let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos(); b.move_to(12.0 + c * 6.0, 12.0 + s * 6.0); b.line_to(12.0 + c * 8.6, 12.0 + s * 8.6) }
            fill(px, b.finish().and_then(|p| p.stroke(&Stroke { width: 3.4, line_cap: LineCap::Round, ..Default::default() }, 3.0)), c, 1.0, t);
            return fill(px, oval(12.0, 12.0, 4.7, 4.7).and_then(|p| p.stroke(&Stroke { width: 3.6, ..Default::default() }, 3.0)), c, 1.0, t);
        }
        Sign::Tune => {
            for x in [7.5, 17.0] { fill(px, oval(x, 17.5 - (x - 7.5) * 0.15, 3.4, 2.8), c, 1.0, t); fill(px, round(x + 1.4, 5.5 - (x - 7.5) * 0.15, 2.0, 12.0, 0.6), c, 1.0, t) }
            b.move_to(8.9, 4.2); b.line_to(20.4, 2.6); b.line_to(20.4, 6.6); b.line_to(8.9, 8.2); b.close();
        }
        Sign::Folder => { fill(px, round(3.0, 5.0, 9.0, 8.0, 2.0), c, 1.0, t); return fill(px, round(3.0, 8.0, 18.0, 12.0, 2.5), c, 1.0, t) }
        Sign::Play => { b.move_to(8.0, 5.0); b.line_to(19.0, 12.0); b.line_to(8.0, 19.0); b.close() }
        Sign::Plane => { b.move_to(3.0, 11.0); b.line_to(21.0, 3.0); b.line_to(14.0, 21.0); b.line_to(11.0, 13.5); b.close() }
    }
    fill(px, b.finish(), c, 1.0, t);
}
