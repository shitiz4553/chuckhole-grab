//! A note in the corner of the screen that offers a video, and folds into a tiny monster if you close it or nobody touches it. Both can be dragged. Also the card with what's being got, and the icon by the clock.
//! Nothing is drawn while nothing changes, and none of them ever takes the keyboard.
use super::draw::{self, *};
use super::eyes::{self, Found, Tell};
use super::fetch::{self, Now, Want};
use super::panel::{self, Panel, Set};
use super::play::{self, Act};
use super::{host, keep, links};
use std::cell::RefCell;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = host::CLASS;
const WM_TRAY: u32 = WM_APP + 1;
const WM_EYES: u32 = WM_APP + 2;
const WM_JOBS: u32 = WM_APP + 3;
/// Opens the settings. The program around it sends this too, and so does a second start.
const WM_SET: u32 = WM_APP + 4;
const T_POP: usize = 1;
const T_CARD: usize = 3;
const T_FOLD: usize = 4;
const T_BITE: usize = 5;
const T_CHEW: usize = 6;
const T_PLAY: usize = 7;
const T_PANEL: usize = 8;
/// How long the note stays after your mouse has left it, in ms. How long it waits for you is in keep.rs.
const LEFT: u32 = 1500;
/// How long it takes to swallow a button, in seconds.
const BITE: f32 = 0.5;
/// The monster it folds into, and the small cross on it.
const TINY: f32 = 46.0;
const BADGE: f32 = 17.0;
/// So far the mouse has to go with its button down before it's dragging and not a click.
const PULL: f32 = 5.0;
/// When it has just opened or closed, a second click so soon, in ms, was meant for what was there before.
const TWICE: u128 = 400;
/// How high the note is, and how far it's from the corner.
const NOTE: f32 = 76.0;
const EDGE: f32 = 14.0;
/// The card.
const WIDE: f32 = 318.0;
const LINE: f32 = 62.0;
const FACE: f32 = 46.0;
/// So many at a time. The others wait.
const AT_ONCE: usize = 2;

struct Paper { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, bits: *mut u8, w: i32, h: i32 }
impl Paper {
    unsafe fn new(w: i32, h: i32) -> Option<Paper> {
        let dc = CreateCompatibleDC(None);
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(dc), &head, DIB_RGB_COLORS, &mut bits, None, 0) else { let _ = DeleteDC(dc); return None };
        Some(Paper { dc, bmp, old: SelectObject(dc, bmp.into()), bits: bits as *mut u8, w, h })
    }
}
impl Drop for Paper { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); } } }
/// Titles can be in any language, so Windows writes them.
fn written(t: &str, size: i32, bold: bool) -> Option<(usize, Vec<u8>)> {
    unsafe {
        let v: Vec<u16> = t.encode_utf16().collect();
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(-size, 0, 0, 0, if bold { 700 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(dc, font.into());
        let mut s = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &v, &mut s);
        let (w, h) = (s.cx.clamp(1, 3000), s.cy.clamp(1, 200));
        let got = Paper::new(w, h).map(|p| {
            let was = SelectObject(p.dc, font.into());
            SetBkMode(p.dc, TRANSPARENT);
            SetTextColor(p.dc, COLORREF(0xFFFFFF));
            let _ = TextOutW(p.dc, 0, 0, &v);
            let _ = GdiFlush();
            let d = std::slice::from_raw_parts(p.bits, (w * h * 4) as usize).chunks_exact(4).map(|d| d[1]).collect();
            SelectObject(p.dc, was);
            (w as usize, d)
        });
        SelectObject(dc, old); let _ = DeleteObject(font.into()); let _ = DeleteDC(dc);
        got
    }
}
/// How wide that will be.
pub fn wide_of(t: &str, size: f32) -> f32 { written(t, size.round() as i32, false).map_or(0.0, |w| w.0 as f32) }
pub fn write(px: &mut Pixmap, t: &str, x: f32, y: f32, size: f32, bold: bool, c: Rgb, a: f32, most: f32) {
    let mut s = t.to_string();
    let mut l = t.chars().count();
    while let Some((w, d)) = written(&s, size.round() as i32, bold) {
        if w as f32 <= most || l < 2 { return blend(px, &d, w, x.round() as i32, y.round() as i32, c, a) }
        l = (l - 1).min((l as f32 * most / w as f32) as usize + 1).max(1);
        s = t.chars().take(l).collect::<String>().trim_end().to_string() + "…";
    }
}

pub struct Job { url: String, want: Want, title: String, now: Now, stop: Arc<AtomicBool>, started: bool, ended: Option<Instant> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Do { Grab(Want), No, Ask, Never, Set, Stop(usize), Open(usize), Folder(usize), Send(usize) }
/// Where on it the mouse took hold, where the mouse was then, and whether it has really gone anywhere.
struct Drag { hold: POINT, from: POINT, moved: bool }
struct App {
    main: HWND, perch: HWND, card: HWND, letters: Letters,
    found: Option<Found>, pop: f32, hot: Option<Do>, corner: Option<(RECT, f32)>,
    // Where the note is, where the tiny monster is, how far it's folded (1 is the tiny monster), if it's folding now, and which videos it has asked about.
    at: POINT, nook: POINT, fold: f32, folding: bool, told: Vec<String>,
    // Whether you folded it yourself, when it last opened or closed by a click, what's being dragged, and where the monster was put for which video.
    shut: bool, turned: Instant, drag: Option<Drag>, put: Option<(String, POINT)>,
    // The button it's swallowing, since when, and of which video.
    bite: Option<(Do, Instant, String)>,
    panel: Panel, sky: HWND, act: Option<Act>, card_at: RECT, chewing: bool, gaping: bool,
    over_card: bool, spots: Vec<(RECT, Do)>, card_spots: Vec<(RECT, Do)>, drawn: Instant, pals: bool,
}
#[cfg(debug_assertions)]
#[allow(dead_code)]
impl Job { pub fn shown(title: &str, want: Want, now: Now) -> Job { Job { url: "https://a.com/".into(), want, title: title.into(), now, stop: Default::default(), started: true, ended: None } } }
thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }
static JOBS: Mutex<Vec<Job>> = Mutex::new(vec![]);
static TOLD: Mutex<Vec<Tell>> = Mutex::new(vec![]);
static MAIN: AtomicIsize = AtomicIsize::new(0);
fn post(m: u32) { unsafe { let _ = PostMessageW(Some(HWND(MAIN.load(SeqCst) as _)), m, WPARAM(0), LPARAM(0)); } }

unsafe fn show(win: HWND, px: &Pixmap, at: POINT, a: f32) {
    let (w, h) = (px.width() as i32, px.height() as i32);
    let Some(p) = Paper::new(w, h) else { return };
    let to = std::slice::from_raw_parts_mut(p.bits, (p.w * p.h * 4) as usize);
    for (d, s) in to.chunks_exact_mut(4).zip(px.data().chunks_exact(4)) { d.copy_from_slice(&[s[2], s[1], s[0], s[3]]) }
    let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (a * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
    let _ = UpdateLayeredWindow(win, None, Some(&at), Some(&SIZE { cx: w, cy: h }), Some(p.dc), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
    if !IsWindowVisible(win).as_bool() { let _ = SetWindowPos(win, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
}
fn hit(l: &[(RECT, Do)], x: i32, y: i32) -> Option<Do> { l.iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|v| v.1) }
pub fn area(x: f32, y: f32, w: f32, h: f32) -> RECT { RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 } }

/// The buttons on the note.
fn choices(pals: bool) -> Vec<(&'static str, Rgb, Do)> {
    let mut l = vec![("MP4", BLUE, Do::Grab(Want::Mp4)), ("MP3", PINK, Do::Grab(Want::Mp3))];
    if pals { l.push(("Send", MINT, Do::Grab(Want::Send))) }
    l
}
/// A picture of the note, and where its buttons are.
pub fn note(l: &Letters, s: f32, hot: Option<Do>, pals: bool, bite: Option<(Do, f32)>) -> Option<(Pixmap, Vec<(RECT, Do)>)> {
    let (w, h) = (WIDE * s, NOTE * s);
    let mut px = Pixmap::new(w.ceil() as u32, h.ceil() as u32)?;
    let t = tiny_skia::Transform::identity();
    let k = draw::skin(keep::dark());
    draw::sheet(&mut px, &k, w, h, 20.0 * s, s);
    // It opens its mouth for a button, and is happy once that's in.
    let open = match bite { Some((_, p)) if p < 0.72 => 1.0, Some(_) => 0.0, None if matches!(hot, Some(Do::Grab(_))) => 1.0, None => 0.2 };
    let face = 46.0 * s;
    draw::at(&mut px, Mood { open, eyes: (0.8, 0.1), happy: bite.is_some_and(|b| b.1 >= 0.72), ..Default::default() }, 11.0 * s, 15.0 * s, face);
    let x0 = 66.0 * s;
    write(&mut px, "Want to download this video?", x0, 11.0 * s, 13.0 * s, false, k.ink, 1.0, w - x0 - 68.0 * s);
    let mut spots = vec![];
    let b = 26.0 * s;
    let (cx, cy) = (w - b - 8.0 * s, 7.0 * s);
    for (g, d, x) in [(Sign::Cross, Do::No, cx), (Sign::Gear, Do::Set, cx - 27.0 * s)] {
        if hot == Some(d) { fill(&mut px, round(x, cy, b, b, 9.0 * s), k.ink, 0.13, t) }
        sign(&mut px, g, x + 5.0 * s, cy + 5.0 * s, 16.0 * s, k.soft);
        spots.push((area(x, cy, b, b), d));
    }
    let (mut x, y, h, size) = (x0, 36.0 * s, 28.0 * s, 13.5 * s);
    for (name, c, d) in choices(pals) {
        let w = l.wide(name, size) + 24.0 * s;
        if let Some((_, p)) = bite.filter(|b| b.0 == d) {
            // This one goes into its mouth, in an arc, and gets smaller.
            let e = (p / 0.72).min(1.0).powi(2);
            let (mx, my) = draw::mouth(face);
            let (tx, ty) = (11.0 * s + mx, 15.0 * s + my);
            let (cx, cy, k) = (x + w / 2.0 + (tx - x - w / 2.0) * e, y + h / 2.0 + (ty - y - h / 2.0) * e - (e * std::f32::consts::PI).sin() * 14.0 * s, 1.0 - 0.8 * e);
            if e < 1.0 {
                fill(&mut px, round(cx - w * k / 2.0, cy - h * k / 2.0, w * k, h * k, h * k / 2.0), c, 1.0, t);
                if k > 0.45 { l.put(&mut px, name, cx - l.wide(name, size * k) / 2.0, cy + size * k * 0.35, size * k, WHITE) }
            }
            x += w + 7.0 * s;
            continue;
        }
        fill(&mut px, round(x, y, w, h, h / 2.0), c, 1.0, t);
        if hot == Some(d) { fill(&mut px, round(x, y, w, h, h / 2.0), WHITE, 0.22, t) }
        l.put(&mut px, name, x + 12.0 * s, y + h / 2.0 + size * 0.35, size, WHITE);
        spots.push((area(x, y - 3.0 * s, w, h + 6.0 * s), d));
        x += w + 7.0 * s;
    }
    Some((px, spots))
}
/// The tiny monster, with a very small cross on it.
fn tiny(s: f32, hot: Option<Do>) -> Option<(Pixmap, Vec<(RECT, Do)>)> {
    let (w, b) = ((TINY * s).ceil(), BADGE * s);
    let mut px = Pixmap::new(w as u32, w as u32)?;
    let t = tiny_skia::Transform::identity();
    draw::at(&mut px, Mood { open: if hot == Some(Do::Ask) { 0.8 } else { 0.2 }, eyes: (-0.6, -0.4), ..Default::default() }, 0.0, 0.0, w);
    let k = draw::skin(keep::dark());
    let (back, cross) = if hot == Some(Do::Never) { (k.bad, k.back) } else { (k.back, k.ink) };
    fill(&mut px, round(w - b, 0.0, b, b, b / 2.0), k.ink, 0.35, t);
    fill(&mut px, round(w - b + s, s, b - 2.0 * s, b - 2.0 * s, b / 2.0), back, 1.0, t);
    sign(&mut px, Sign::Cross, w - b + 2.5 * s, 2.5 * s, b - 5.0 * s, cross);
    // A little more than what you see, because it's so small.
    let more = 3.0 * s;
    Some((px, vec![(area(w - b - more, 0.0, b + more, b + more), Do::Never), (area(0.0, 0.0, w, w), Do::Ask)]))
}
fn halves(t: &str, most: usize) -> (String, String) {
    if t.chars().count() <= most { return (t.into(), String::new()) }
    let at = t.char_indices().take(most).filter(|c| c.1 == ' ').last().map_or(t.len(), |c| c.0);
    (t[..at].into(), t[at..].trim().into())
}
/// A picture of the card with everything that's being got. `clock` runs while it chews, and `wide_open` is when something falls into its mouth.
pub fn card(s: f32, jobs: &[Job], hot: Option<Do>, pals: bool, clock: Option<f32>, wide_open: bool) -> Option<(Pixmap, Vec<(RECT, Do)>)> {
    let (w, line, pad) = (WIDE * s, LINE * s, 8.0 * s);
    let h = pad * 2.0 + line * jobs.len() as f32;
    let mut px = Pixmap::new(w.ceil() as u32, h.ceil() as u32)?;
    let t = tiny_skia::Transform::identity();
    let k = draw::skin(keep::dark());
    draw::sheet(&mut px, &k, w, h, 20.0 * s, s);
    let mut spots = vec![];
    let last = jobs.iter().rposition(|j| matches!(j.now, Now::Done(_)));
    for (i, j) in jobs.iter().enumerate() {
        let y = pad + line * i as f32;
        let (done, bad) = (matches!(j.now, Now::Done(_)), matches!(j.now, Now::Failed(_)));
        let eats = clock.filter(|_| j.started && matches!(j.now, Now::Loading(_)));
        let falls = wide_open && last == Some(i);
        // A piece of film is in its mouth every so often, and then it chews.
        let chew = if falls { 1.0 } else { eats.map_or(0.15, |c| 0.5 + 0.5 * (c * std::f32::consts::TAU * 1.6).cos()) };
        draw::at(&mut px, Mood { open: chew, eyes: if falls { (0.0, -1.0) } else { (0.7, if eats.is_some() { 0.6 } else { 0.0 }) }, happy: done && !falls, sad: bad, ..Default::default() }, 10.0 * s, y + (LINE - FACE) / 2.0 * s, FACE * s);
        let x = 64.0 * s;
        // From the right: what can be done with it.
        let mut signs: Vec<(Sign, Do)> = vec![(Sign::Cross, Do::Stop(i))];
        if done { signs.push((Sign::Folder, Do::Folder(i))); signs.push((Sign::Play, Do::Open(i))); if pals { signs.push((Sign::Plane, Do::Send(i))) } }
        let mut right = w - 10.0 * s;
        for (g, d) in signs {
            let b = 28.0 * s;
            right -= b;
            let top = y + (line - b) / 2.0;
            if hot == Some(d) { fill(&mut px, round(right, top, b, b, 9.0 * s), k.ink, 0.13, t) }
            sign(&mut px, g, right + 5.0 * s, top + 5.0 * s, 18.0 * s, if g == Sign::Plane { MINT } else { k.ink });
            spots.push((area(right, top, b, b), d));
            right -= 1.0 * s;
        }
        let most = right - x - 6.0 * s;
        let title = if j.title.is_empty() { links::site(&j.url).unwrap_or_default() } else { j.title.clone() };
        write(&mut px, &title, x, y + 10.0 * s, 13.0 * s, true, k.ink, 1.0, most);
        let kind = if j.want == Want::Mp3 { "MP3" } else { "MP4" };
        let (says, bar) = match &j.now {
            _ if !j.started => ("Waits for its turn".into(), None),
            Now::Tool(f) => (format!("Getting ready, only this once… {}%", (f * 100.0) as i32), Some(*f)),
            Now::Looking => ("Looking at it…".into(), None),
            Now::Loading(f) => (format!("{kind}, {}%", (f * 100.0) as i32), Some(*f)),
            Now::Packing(_) => (if j.want == Want::Mp3 { "Making the MP3…".into() } else { "Almost there…".into() }, Some(1.0)),
            Now::Done(_) => (format!("{kind} saved"), None),
            Now::Failed(e) => (e.clone(), None),
        };
        // What went wrong can need a second line.
        let (says, more) = if bad { halves(&says, 36) } else { (says, String::new()) };
        if !more.is_empty() { write(&mut px, &more, x, y + 43.0 * s, 12.0 * s, false, k.bad, 1.0, most) }
        write(&mut px, &says, x, y + 28.0 * s, 12.0 * s, false, if bad { k.bad } else { k.soft }, 1.0, most);
        if let Some(f) = bar {
            fill(&mut px, round(x, y + 50.0 * s, most, 5.0 * s, 2.5 * s), k.ink, 0.15, t);
            fill(&mut px, round(x, y + 50.0 * s, (most * f).max(5.0 * s), 5.0 * s, 2.5 * s), draw::coat().0, 1.0, t);
            if let Some(c) = eats {
                // What has come in goes to its mouth along the bar, one small piece of film after the other.
                let from = x + (most * f).max(18.0 * s);
                for n in 0..3 {
                    let p = (c * 0.8 + n as f32 / 3.0).fract();
                    let (px0, a) = (from + (x - 14.0 * s - from) * p, (p * 6.0).min(1.0));
                    let up = if px0 < x { (x - px0) / (14.0 * s) * 8.0 * s } else { 0.0 };
                    let (z, yy) = (10.0 * s * if p > 0.92 { (1.0 - p) / 0.08 } else { 1.0 }, y + 52.5 * s - up);
                    fill(&mut px, round(px0 - z / 2.0, yy - z / 2.0, z, z, 3.0 * s), SUN, a, t);
                    sign(&mut px, Sign::Play, px0 - z * 0.42, yy - z * 0.4, z * 0.8, INK);
                }
            }
        }
    }
    Some((px, spots))
}

/// Tests stay off the screen.
fn away() -> i32 { if eyes::driven() { 9000 } else { 0 } }
fn field(r: &RECT) -> RECT { RECT { left: r.left - away(), right: r.right - away(), ..*r } }
type Size = (i32, i32);
fn note_size(s: f32) -> Size { ((WIDE * s).ceil() as i32, (NOTE * s).ceil() as i32) }
fn tiny_size(s: f32) -> Size { ((TINY * s).ceil() as i32, (TINY * s).ceil() as i32) }
fn rect(p: POINT, (w, h): Size) -> RECT { RECT { left: p.x, top: p.y, right: p.x + w, bottom: p.y + h } }
/// The corners are numbered as in keep.rs.
fn cornered(r: &RECT, (w, h): Size, s: f32, corner: u8) -> POINT {
    let e = (EDGE * s) as i32;
    POINT { x: if corner & 1 != 0 { r.left + e } else { r.right - w - e }, y: if corner & 2 != 0 { r.top + e } else { r.bottom - h - e } }
}
fn nearest(r: &RECT, b: &RECT) -> u8 { (b.left + b.right < r.left + r.right) as u8 | ((b.top + b.bottom < r.top + r.bottom) as u8) << 1 }
/// All of it stays on the screen.
fn within(r: &RECT, (w, h): Size, p: POINT) -> POINT { POINT { x: p.x.min(r.right - w).max(r.left), y: p.y.min(r.bottom - h).max(r.top) } }
/// The note over the tiny monster it comes out of, away from the nearest edges.
fn over(r: &RECT, b: &RECT, (w, h): Size) -> POINT {
    let c = nearest(r, b);
    within(r, (w, h), POINT { x: if c & 1 != 0 { b.left } else { b.right - w }, y: if c & 2 != 0 { b.top } else { b.bottom - h } })
}
/// The card in its corner, or beside what's there already.
fn beside(r: &RECT, size: Size, s: f32, corner: u8, there: Option<RECT>) -> POINT {
    let mut p = cornered(r, size, s, corner);
    let (b, gap) = (rect(p, size), (8.0 * s) as i32);
    if let Some(o) = there.filter(|o| o.left < b.right && o.right > b.left && o.top < b.bottom && o.bottom > b.top) {
        p.y = if corner & 2 != 0 { o.bottom + gap } else { o.top - gap - size.1 };
    }
    within(r, size, p)
}
/// The note in the middle, for who wants it there. But never right under the mouse, or a click meant for the page would land on it.
fn middle(r: &RECT, s: f32, mouse: POINT) -> POINT {
    let (w, h) = note_size(s);
    let (x, mut y) = ((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2);
    let gap = (28.0 * s) as i32;
    if mouse.x > x - gap && mouse.x < x + w + gap && mouse.y > y - gap && mouse.y < y + h + gap {
        y = if mouse.y < y + h / 2 { mouse.y + gap } else { mouse.y - gap - h };
    }
    POINT { x, y }
}
impl App {
    fn lay(&mut self) {
        let Some(f) = &self.found else { return };
        let s = f.scale;
        let nook = self.nook;
        let (px, spots, at) = if self.fold >= 1.0 {
            let Some((px, spots)) = tiny(s, self.hot) else { return };
            (px, spots, nook)
        } else {
            let Some((px, spots)) = note(&self.letters, s, self.hot, self.pals, self.bite.as_ref().map(|b| (b.0, (b.1.elapsed().as_secs_f32() / BITE).min(1.0)))) else { return };
            if self.fold > 0.0 {
                // It gets smaller on its way to the corner, so that you see where it went.
                let (t, k) = (self.fold * self.fold, 1.0 - 0.8 * self.fold);
                let Some(mut less) = Pixmap::new((px.width() as f32 * k).ceil() as u32, (px.height() as f32 * k).ceil() as u32) else { return };
                less.draw_pixmap(0, 0, px.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() }, tiny_skia::Transform::from_scale(k, k), None);
                let go = |a: i32, b: i32| a + ((b - a) as f32 * t) as i32;
                (less, vec![], POINT { x: go(self.at.x, nook.x), y: go(self.at.y, nook.y) })
            } else { (px, spots, self.at) }
        };
        *eyes::OURS.lock().unwrap() = RECT { left: at.x, top: at.y, right: at.x + px.width() as i32, bottom: at.y + px.height() as i32 };
        self.spots = spots;
        // It comes up a little, softly.
        unsafe { show(self.perch, &px, POINT { x: at.x, y: at.y + ((1.0 - self.pop) * 10.0 * s) as i32 }, self.pop.max(0.15)) }
    }
    /// For a video that wasn't there before: in its corner, or where you put the monster for this one.
    fn settle(&mut self) {
        let Some(f) = &self.found else { return };
        let (r, s, k) = (field(&f.screen), f.scale, keep::get());
        self.nook = match &self.put { Some((u, p)) if *u == f.url => within(&r, tiny_size(s), *p), _ => cornered(&r, tiny_size(s), s, k.corner) };
        self.unfold();
        if k.place == 0 { self.at = middle(&r, s, eyes::hand().0) }
    }
    /// The note, open, where the tiny monster is.
    fn unfold(&mut self) {
        let Some(f) = &self.found else { return };
        self.at = over(&field(&f.screen), &rect(self.nook, tiny_size(f.scale)), note_size(f.scale));
        (self.fold, self.folding, self.shut) = (0.0, false, false);
    }
    /// It folds into the tiny monster, because nobody answers or because you closed it.
    fn tuck(&mut self, shut: bool) {
        unsafe { let _ = KillTimer(Some(self.main), T_FOLD); }
        let Some(f) = &self.found else { return };
        if self.folding || self.fold > 0.0 || self.bite.is_some() { return }
        if self.told.len() >= 60 { self.told.remove(0); }
        if !self.told.contains(&f.url) { self.told.push(f.url.clone()) }
        (self.folding, self.shut) = (true, shut);
        if shut { (self.hot, self.turned) = (None, Instant::now()) }
        unsafe { SetTimer(Some(self.main), T_POP, 16, None); }
    }
    /// What's on the screen of it, once it doesn't move any more.
    fn mine(&self) -> Option<RECT> {
        let s = self.found.as_ref()?.scale;
        Some(if self.folding || self.fold > 0.0 { rect(self.nook, tiny_size(s)) } else { rect(self.at, note_size(s)) })
    }
    /// The mouse has gone somewhere with its button down.
    fn pull(&mut self, m: POINT) {
        let (Some(d), Some(f)) = (&mut self.drag, &self.found) else { return };
        if !d.moved {
            if ((m.x - d.from.x).abs().max((m.y - d.from.y).abs()) as f32) < PULL * f.scale { return }
            d.moved = true;
            self.hot = None;
            unsafe { if let Ok(c) = LoadCursorW(None, IDC_SIZEALL) { SetCursor(Some(c)); } }
        }
        let (r, to) = (field(&f.screen), POINT { x: m.x - d.hold.x, y: m.y - d.hold.y });
        if self.fold >= 1.0 { self.nook = within(&r, tiny_size(f.scale), to) } else { self.at = within(&r, note_size(f.scale), to) }
        self.lay();
    }
    /// It stays where you let go of it. The next video begins in the corner that's nearest to there.
    fn let_go(&mut self) {
        if !self.drag.take().is_some_and(|d| d.moved) { return }
        let (Some(f), Some(b)) = (&self.found, self.mine()) else { return };
        let r = field(&f.screen);
        let c = nearest(&r, &b);
        if keep::get().corner != c { keep::change(|k| k.corner = c) }
        if self.fold >= 1.0 { self.put = Some((f.url.clone(), self.nook)) } else {
            (self.nook, self.put) = (cornered(&r, tiny_size(f.scale), f.scale, c), None);
            // At the edge of the screen the mouse can be beside it by now, and then nothing says that it has left.
            let m = eyes::hand().0;
            if m.x < b.left || m.x >= b.right || m.y < b.top || m.y >= b.bottom { self.wait(LEFT) }
        }
        self.lay();
        self.cards();
    }
    fn wait(&self, ms: u32) { unsafe { SetTimer(Some(self.main), T_FOLD, ms, None); } }
    fn away(&mut self) {
        if self.found.take().is_none() { return }
        (self.hot, self.bite, self.drag, self.shut) = (None, None, None, false);
        *eyes::OURS.lock().unwrap() = RECT::default();
        unsafe { let _ = ReleaseCapture(); let _ = ShowWindow(self.perch, SW_HIDE); for t in [T_POP, T_FOLD, T_BITE] { let _ = KillTimer(Some(self.main), t); } }
        self.cards();
    }
    fn cards(&mut self) {
        let jobs = JOBS.lock().unwrap();
        if jobs.is_empty() { self.card_spots.clear(); unsafe { let _ = ShowWindow(self.card, SW_HIDE); } return }
        unsafe {
            // On the screen where the last video was, in the same corner, and beside the note or the tiny monster if that's there.
            let (r, s) = self.corner.unwrap_or_else(|| {
                let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(m, &mut i);
                let (mut dx, mut dy) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                (i.rcWork, dx as f32 / 96.0)
            });
            if let Some((px, spots)) = card(s, &jobs, self.hot, self.pals, self.chewing.then(|| BORN.get_or_init(Instant::now).elapsed().as_secs_f32()), self.act.as_ref().is_some_and(Act::open) && !self.panel.chute) {
                self.card_spots = spots;
                let size = (px.width() as i32, px.height() as i32);
                let at = beside(&field(&r), size, s, keep::get().corner, self.mine());
                self.card_at = rect(at, size);
                show(self.card, &px, at, 1.0);
            }
        }
        self.drawn = Instant::now();
    }
    /// It chews only while something is loading, about 15 times a second.
    fn chew(&mut self) {
        let on = keep::get().eat && keep::lively() && JOBS.lock().unwrap().iter().any(|j| j.started && matches!(j.now, Now::Loading(_)));
        if on != self.chewing { self.chewing = on; unsafe { if on { SetTimer(Some(self.main), T_CHEW, 62, None); } else { let _ = KillTimer(Some(self.main), T_CHEW); } } }
    }
    /// Something is done. A film or a game that fills the screen isn't disturbed.
    fn celebrate(&mut self, tune: bool) {
        if self.act.is_some() || !keep::lively() || !eyes::driven() && eyes::whole_screen(unsafe { GetForegroundWindow() }) { return }
        let (Some((r, s)), Some(i)) = (self.corner, JOBS.lock().unwrap().iter().rposition(|j| matches!(j.now, Now::Done(_)))) else { return };
        let (mx, my) = draw::mouth(FACE * s);
        let to = (self.card_at.left as f32 + 10.0 * s + mx, self.card_at.top as f32 + (8.0 + LINE * i as f32 + (LINE - FACE) / 2.0) * s + my);
        self.fall(tune, to, r.top as f32, s);
    }
    fn fall(&mut self, tune: bool, to: (f32, f32), top: f32, s: f32) {
        self.act = Act::new(keep::get().end, tune, to, top, s);
        if self.act.is_some() { unsafe { SetTimer(Some(self.main), T_PLAY, 16, None); } }
    }
    fn settings(&mut self) {
        unsafe {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(m, &mut i);
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let r = i.rcWork;
            // On a small screen it gets smaller, so that all of it is there.
            let s = (dx as f32 / 96.0).min((r.bottom - r.top) as f32 / (panel::high() + 20.0));
            if !self.panel.open {
                self.panel.s = s;
                self.panel.at = POINT { x: r.right - ((panel::WIDE + EDGE) * s) as i32 - away(), y: r.bottom - ((panel::high() + EDGE) * s) as i32 };
                self.panel.start();
                self.panel.lay(&self.letters);
            }
            SetTimer(Some(self.main), T_PANEL, 16, None);
            if !eyes::driven() { let _ = SetForegroundWindow(self.panel.win); }
        }
    }
    fn close(&mut self) { self.panel.open = false; self.panel.chute = false; unsafe { let _ = ShowWindow(self.panel.win, SW_HIDE); let _ = KillTimer(Some(self.main), T_PANEL); } }
    /// Everything that's on the screen again, after a setting has changed how it looks.
    fn fresh(&mut self) {
        self.panel.lay(&self.letters);
        self.lay();
        self.cards();
        unsafe { SetTimer(Some(self.main), T_PANEL, 16, None); if host::ALONE && !eyes::driven() { tray(self.main, NIM_MODIFY) } }
    }
}
impl Panel {
    fn hit(&self, x: i32, y: i32) -> Option<Set> { self.spots.iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|v| v.1) }
    /// Draws it where it is: you can move it.
    fn lay(&mut self, l: &Letters) {
        if !self.open { return }
        let Some((px, spots)) = self.picture(l) else { return };
        self.spots = spots;
        let p = self.born.map_or(1.0, |b| (b.elapsed().as_secs_f32() / 0.2).min(1.0));
        unsafe { show(self.win, &px, POINT { x: self.at.x, y: self.at.y + ((1.0 - p) * 16.0 * self.s) as i32 }, 0.15 + 0.85 * p) }
    }
}
/// A click in the settings.
fn set(d: Set) {
    let Some(owner) = with(|a| a.panel.win) else { return };
    let mut film = None;
    match d {
        Set::Close => { with(|a| a.close()); return }
        Set::On => { keep::change(|k| k.off = !k.off); host::switched(!keep::get().off) }
        Set::Folder => {
            // Nothing may be borrowed while Windows' own window is open: it sends messages here.
            let Some(f) = (if eyes::driven() { std::env::var("GRAB_PICK").ok() } else { panel::ask_folder(owner) }) else { return };
            keep::change(|k| k.folder = f);
            with(|a| a.panel.feed(Sign::Folder, Some(Set::Folder)));
        }
        Set::Downloads => { with(|a| a.panel.feed(Sign::Folder, Some(Set::Downloads))); keep::change(|k| k.folder.clear()) }
        Set::Look(n) => keep::change(|k| k.look = n),
        Set::Color(n) => { keep::change(|k| k.color = n); with(|a| a.panel.cheer()); }
        Set::Hat(n) => { keep::change(|k| k.hat = n); with(|a| a.panel.cheer()); }
        Set::Place(n) => keep::change(|k| k.place = n),
        Set::Wait(n) => keep::change(|k| k.wait = n),
        Set::Eat => { keep::change(|k| k.eat = !k.eat); if keep::get().eat { with(|a| a.panel.feed(Sign::Play, Some(Set::Eat))); } }
        Set::End(n) => { keep::change(|k| k.end = n); film = Some(n) }
        Set::Starts => host::set_starts(!host::starts()),
        Set::Updates => keep::change(|k| k.updates = !k.updates),
    }
    with(|a| {
        // It shows what you've chosen, right on itself.
        if film.is_some_and(|n| n < 2) && a.act.is_none() && keep::lively() {
            let (to, s) = (a.panel.mouth(), a.panel.s);
            a.panel.chute = true;
            a.fall(false, to, a.panel.at.y as f32 - 60.0 * s, s);
        }
        a.fresh();
    });
}
static BORN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
/// What has just been finished: whether it's music.
static ENDED: Mutex<Vec<bool>> = Mutex::new(vec![]);
/// Starts what's waiting, as long as there aren't too many already.
fn next() {
    let mut l = JOBS.lock().unwrap();
    while l.iter().filter(|j| j.started && j.ended.is_none()).count() < AT_ONCE {
        let Some(j) = l.iter_mut().find(|j| !j.started) else { break };
        j.started = true;
        let (url, want, stop) = (j.url.clone(), j.want, j.stop.clone());
        std::thread::spawn(move || {
            let me = stop.clone();
            fetch::grab(&url, want, &stop, &|n, t| {
                let mut l = JOBS.lock().unwrap();
                let Some(j) = l.iter_mut().find(|j| Arc::ptr_eq(&j.stop, &me)) else { return };
                if let Some(t) = t { j.title = t }
                if matches!(n, Now::Done(_) | Now::Failed(_)) { j.ended = Some(Instant::now()) }
                if matches!(n, Now::Done(_)) { ENDED.lock().unwrap().push(want == Want::Mp3) }
                let first = if let (Now::Done(p), Want::Send) = (&n, want) { Some(p.clone()) } else { None };
                j.now = n;
                drop(l);
                if let Some(p) = first { send(&p) }
                post(WM_JOBS);
            });
        });
    }
}
fn send(p: &PathBuf) {
    if eyes::driven() { return keep::log(&format!("would send {}", p.display())) }
    host::send(p);
}
pub fn start(url: String, want: Want) {
    let mut l = JOBS.lock().unwrap();
    // The same one twice is a click too many.
    if l.iter().any(|j| j.url == url && j.want == want && j.ended.is_none()) { return }
    l.retain(|j| !(j.url == url && j.want == want));
    if l.len() >= 6 { if let Some(i) = l.iter().position(|j| j.ended.is_some()) { l.remove(i); } }
    l.push(Job { url, want, title: String::new(), now: Now::Looking, stop: Default::default(), started: false, ended: None });
    drop(l);
    next();
    post(WM_JOBS);
}
fn open(what: &std::ffi::OsStr, how: Option<&str>) {
    use std::os::windows::ffi::OsStrExt;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (f, a) = (wide(what), how.map(|a| wide(a.as_ref())));
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(f.as_ptr()), a.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())), None, SW_SHOWNORMAL); }
}
fn act(d: Do) {
    let path = |i: usize| JOBS.lock().unwrap().get(i).and_then(|j| if let Now::Done(p) = &j.now { Some(p.clone()) } else { None });
    match d {
        // The cross on the note only folds it. The one on the tiny monster is for good, for this video.
        Do::No => { with(|a| a.tuck(true)); }
        Do::Ask => { with(|a| { a.unfold(); a.turned = Instant::now(); a.hot = None; a.lay(); a.cards() }); }
        Do::Never => if let Some(Some(url)) = with(|a| { let u = a.found.as_ref().map(|f| f.url.clone()); a.away(); u }) { keep::never(&url) },
        // Once it's got it isn't offered again for a minute.
        Do::Grab(want) => if let Some(Some(url)) = with(|a| {
            if a.bite.is_some() { return None }
            let u = a.found.as_ref().map(|f| f.url.clone());
            // It swallows the button first, and then the note goes.
            if let (Some(u), true) = (&u, keep::get().eat && keep::lively() && a.fold <= 0.0) {
                a.bite = Some((d, Instant::now(), u.clone()));
                unsafe { let _ = KillTimer(Some(a.main), T_FOLD); SetTimer(Some(a.main), T_BITE, 16, None); }
            } else { a.away() }
            u
        }) {
            eyes::enough(&url, Duration::from_secs(60));
            start(url, want)
        },
        Do::Set => { with(|a| a.settings()); }
        Do::Stop(i) => { let mut l = JOBS.lock().unwrap(); if i < l.len() { l.remove(i).stop.store(true, SeqCst) } drop(l); next(); with(|a| a.cards()); }
        Do::Open(i) => if let Some(p) = path(i) { open(p.as_os_str(), None) },
        Do::Folder(i) => if let Some(p) = path(i) { open("explorer.exe".as_ref(), Some(&format!("/select,\"{}\"", p.display()))) },
        Do::Send(i) => if let Some(p) = path(i) { send(&p) },
    }
}

fn menu(site: Option<String>) {
    let main = HWND(MAIN.load(SeqCst) as _);
    let k = keep::get();
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let item = |id: usize, t: &str, on: bool| { let t: Vec<u16> = t.replace('&', "&&").encode_utf16().chain([0]).collect(); let _ = AppendMenuW(m, MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED }, id, PCWSTR(t.as_ptr())); };
        if let Some(s) = &site { item(1, &format!("Never on {s}"), false); } else { item(2, "Offer to download videos", !k.off); }
        item(3, if keep::resting().is_some() { "Come back" } else { "Hide for an hour" }, false);
        if site.is_none() {
            for (i, s) in k.not_on.iter().take(20).enumerate() { item(100 + i, &format!("Not on {s} (click to allow it again)"), true) }
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
            item(7, "Settings…", false);
            item(4, "Open the folder with your videos", false);
            item(5, "Start with Windows", host::starts());
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
            item(6, "Close Chuckhole Grab", false);
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(main); // or the menu would stay when you click somewhere else
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, main, None).0 as usize;
        let _ = DestroyMenu(m);
        match r {
            1 => if let Some(s) = site { keep::change(|k| k.not_on.push(s)); with(|a| a.away()); },
            2 => { keep::change(|k| k.off = !k.off); host::switched(!keep::get().off) }
            3 => keep::rest(keep::resting().is_none()),
            4 => open(keep::downloads().as_os_str(), None),
            5 => host::set_starts(!host::starts()),
            7 => { with(|a| a.settings()); }
            6 => { let _ = DestroyWindow(main); }
            n if n >= 100 => keep::change(|k| if n - 100 < k.not_on.len() { k.not_on.remove(n - 100); }),
            _ => {}
        }
    }
}
unsafe fn tray(main: HWND, how: NOTIFY_ICON_MESSAGE) {
    let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: main, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
    if how == NIM_DELETE { let _ = Shell_NotifyIconW(how, &n); return }
    let side = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).max(16);
    if let (Some(mut px), Some(p)) = (Pixmap::new(side as u32, side as u32), Paper::new(side, side)) {
        draw::at(&mut px, Mood::default(), 0.0, 0.0, side as f32);
        let to = std::slice::from_raw_parts_mut(p.bits, (side * side * 4) as usize);
        for (d, s) in to.chunks_exact_mut(4).zip(px.data().chunks_exact(4)) { d.copy_from_slice(&[s[2], s[1], s[0], s[3]]) }
        let mask = CreateBitmap(side, side, 1, 1, None);
        n.hIcon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: p.bmp, ..Default::default() }).unwrap_or_default();
        let _ = DeleteObject(mask.into());
    }
    for (d, c) in n.szTip.iter_mut().zip("Chuckhole Grab".encode_utf16()) { *d = c }
    let _ = Shell_NotifyIconW(how, &n);
    let _ = DestroyIcon(n.hIcon);
}
unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) { eyes::wake() }

/// A place in this window, on the screen.
unsafe fn on_screen(win: HWND, x: i32, y: i32) -> POINT { let mut p = POINT { x, y }; let _ = ClientToScreen(win, &mut p); p }
unsafe extern "system" fn on_message(win: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    let perched = with(|a| win == a.perch).unwrap_or(false);
    if with(|a| win == a.panel.win).unwrap_or(false) {
        match m {
            WM_MOUSEMOVE => {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: win, dwHoverTime: 0 });
                with(|a| { let h = a.panel.hit(x, y); if h != a.panel.hot { a.panel.hot = h; a.panel.lay(&a.letters) } });
            }
            WM_MOUSELEAVE => { with(|a| if a.panel.hot.take().is_some() { a.panel.lay(&a.letters) }); }
            WM_LBUTTONUP => { if let Some(Some(d)) = with(|a| a.panel.hit(x, y)) { set(d) } }
            WM_KEYDOWN if wp.0 == 27 => { with(|a| a.close()); }
            WM_CLOSE => { with(|a| a.close()); }
            // It can be moved wherever there's nothing to click.
            WM_NCHITTEST => { return LRESULT(with(|a| { let p = a.panel.at; if a.panel.hit(x - p.x, y - p.y).is_some() { HTCLIENT } else { HTCAPTION } }).unwrap_or(HTCLIENT) as isize) }
            WM_MOVE => { let mut r = RECT::default(); if GetWindowRect(win, &mut r).is_ok() { with(|a| if a.panel.born.is_none() { a.panel.at = POINT { x: r.left, y: r.top } }); } }
            WM_SETCURSOR => { if let Ok(c) = LoadCursorW(None, if (lp.0 & 0xFFFF) as u32 == HTCLIENT { IDC_HAND } else { IDC_ARROW }) { SetCursor(Some(c)); return LRESULT(1) } }
            _ => return DefWindowProcW(win, m, wp, lp),
        }
        return LRESULT(0)
    }
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN if perched => {
            let m = on_screen(win, x, y);
            let held = with(|a| {
                if a.found.is_none() || a.folding || a.bite.is_some() { return false }
                let _ = KillTimer(Some(a.main), T_FOLD);
                let p = if a.fold >= 1.0 { a.nook } else { a.at };
                a.drag = Some(Drag { hold: POINT { x: m.x - p.x, y: m.y - p.y }, from: m, moved: false });
                true
            });
            if held == Some(true) { SetCapture(win); }
        }
        // Something else took the mouse away in the middle of it.
        WM_CAPTURECHANGED if perched => { with(|a| a.let_go()); }
        WM_MOUSEMOVE if perched && with(|a| a.drag.is_some()) == Some(true) => { let m = on_screen(win, x, y); with(|a| a.pull(m)); }
        WM_MOUSEMOVE => {
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: win, dwHoverTime: 0 });
            with(|a| if perched {
                if let Some(f) = &a.found { fetch::ready(&f.url) }
                let _ = KillTimer(Some(a.main), T_FOLD);
                // A note on its way to the corner comes back, unless you sent it there. The tiny monster waits for a click, so that you can drag or close it.
                if a.folding && !a.shut { (a.fold, a.folding) = (0.0, false); a.lay(); a.cards() }
                let h = hit(&a.spots, x, y);
                if h != a.hot { a.hot = h; a.lay() }
            } else {
                a.over_card = true;
                let h = hit(&a.card_spots, x, y);
                if h != a.hot { a.hot = h; a.cards() }
            });
        }
        WM_MOUSELEAVE => { with(|a| if perched { a.hot = None; a.lay(); if a.found.is_some() && a.fold <= 0.0 && a.drag.is_none() { a.wait(LEFT) } } else { (a.over_card, a.hot) = (false, None); a.cards() }); }
        WM_LBUTTONUP if perched => {
            // Only what began here and went nowhere is a click.
            let click = with(|a| { let c = a.drag.as_ref().is_some_and(|d| !d.moved) && a.turned.elapsed().as_millis() > TWICE; a.let_go(); c });
            let _ = ReleaseCapture();
            if click == Some(true) { if let Some(Some(d)) = with(|a| hit(&a.spots, x, y)) { act(d) } }
        }
        WM_LBUTTONUP => { if let Some(Some(d)) = with(|a| hit(&a.card_spots, x, y)) { act(d) } }
        WM_RBUTTONUP if perched => { let s = with(|a| a.found.as_ref().and_then(|f| links::site(&f.url))).flatten(); menu(s) }
        WM_SETCURSOR => { if let Ok(c) = LoadCursorW(None, IDC_HAND) { SetCursor(Some(c)); return LRESULT(1) } }
        WM_EYES => {
            let l = std::mem::take(&mut *TOLD.lock().unwrap());
            if let Some(t) = l.into_iter().last() { with(|a| match t {
                Tell::Hide => if a.bite.is_none() { a.away() },
                Tell::Show(f) => {
                    a.pals = host::sends();
                    // Another video only changes what the buttons get. The note itself stays as it is, open or folded.
                    let new = a.found.is_none();
                    let moved = a.found.as_ref().is_some_and(|o| o.screen != f.screen || o.scale != f.scale);
                    // It asks once about a video. When you come back to it, the tiny monster is enough.
                    let known = a.told.contains(&f.url);
                    (a.corner, a.found) = (Some((f.screen, f.scale)), Some(f));
                    if new {
                        a.pop = 0.0;
                        SetTimer(Some(a.main), T_POP, 16, None);
                        let k = keep::get();
                        a.settle();
                        if known || k.place == 2 { a.fold = 1.0 } else { a.wait(keep::WAITS[k.wait as usize]) }
                    } else if moved { let small = a.folding || a.fold > 0.0; (a.drag, a.put) = (None, None); a.settle(); if small { a.fold = 1.0 } }
                    a.lay();
                    a.cards();
                }
            }); }
        }
        WM_SET => { with(|a| a.settings()); }
        WM_JOBS => {
            next();
            let done = std::mem::take(&mut *ENDED.lock().unwrap());
            with(|a| { a.chew(); if let Some(t) = done.last() { a.cards(); a.celebrate(*t) } });
            // While it's loading five times a second is plenty.
            with(|a| if a.drawn.elapsed() > Duration::from_millis(190) || JOBS.lock().unwrap().iter().any(|j| j.ended.is_some_and(|e| e.elapsed().as_millis() < 300)) { a.cards() });
            SetTimer(Some(HWND(MAIN.load(SeqCst) as _)), T_CARD, 400, None);
        }
        WM_TIMER => match wp.0 {
            T_POP => { with(|a| {
                a.pop = (a.pop + 0.14).min(1.0);
                if a.folding { a.fold = (a.fold + 0.08).min(1.0); if a.fold >= 1.0 { (a.folding, a.shut) = (false, false); a.cards() } }
                if a.pop >= 1.0 && !a.folding { let _ = KillTimer(Some(a.main), T_POP); }
                a.lay()
            }); }
            T_FOLD => { with(|a| a.tuck(false)); }
            T_BITE => { with(|a| {
                let Some(b) = &a.bite else { let _ = KillTimer(Some(a.main), T_BITE); return };
                if b.1.elapsed().as_secs_f32() < BITE { return a.lay() }
                let _ = KillTimer(Some(a.main), T_BITE);
                // Another video may be there by now, and then the note stays for that one.
                if a.found.as_ref().is_some_and(|f| f.url != b.2) { a.bite = None; a.lay(); a.wait(LEFT) } else { a.away() }
            }); }
            T_CHEW => { with(|a| { a.chew(); a.cards() }); }
            T_PLAY => { with(|a| {
                if let Some((px, at)) = a.act.as_ref().and_then(Act::frame) {
                    let was = a.act.as_ref().is_some_and(Act::open);
                    show(a.sky, &px, at, 1.0);
                    // Its mouth opens once, when the parachute comes near.
                    if was && !a.gaping { a.gaping = true; a.cards() }
                } else {
                    (a.act, a.gaping) = (None, false);
                    let _ = KillTimer(Some(a.main), T_PLAY);
                    let _ = ShowWindow(a.sky, SW_HIDE);
                    if a.panel.chute { a.panel.chute = false; a.panel.cheer() }
                    a.cards();
                }
            }); }
            T_PANEL => { with(|a| { if !a.panel.step() { let _ = KillTimer(Some(a.main), T_PANEL); } a.panel.lay(&a.letters) }); }
            T_CARD => {
                with(|a| {
                    let mut l = JOBS.lock().unwrap();
                    // What's done stays for a while, and as long as your mouse is on it.
                    if !a.over_card { l.retain(|j| j.ended.is_none_or(|e| e.elapsed().as_secs() < if matches!(j.now, Now::Failed(_)) { 9 } else { 14 })) }
                    let busy = !l.is_empty();
                    drop(l);
                    if !busy { let _ = KillTimer(Some(a.main), T_CARD); }
                    a.cards();
                });
            }
            _ => {}
        },
        WM_TRAY if [WM_LBUTTONUP, WM_RBUTTONUP].contains(&(lp.0 as u32)) => menu(None),
        #[cfg(debug_assertions)]
        WM_APP => { let w = [Want::Mp4, Want::Mp3, Want::Send][wp.0.min(2)]; act(Do::Grab(w)) }
        WM_DESTROY if win.0 as isize == MAIN.load(SeqCst) => { for j in JOBS.lock().unwrap().iter() { j.stop.store(true, SeqCst) } if host::ALONE { tray(win, NIM_DELETE) } PostQuitMessage(0) }
        WM_DISPLAYCHANGE => { with(|a| a.away()); }
        _ => {
            if m == *BAR.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated"))) && win.0 as isize == MAIN.load(SeqCst) && host::ALONE && !eyes::driven() { tray(win, NIM_ADD) }
            return DefWindowProcW(win, m, wp, lp);
        }
    }
    LRESULT(0)
}
static BAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();

const MAIN_NAME: PCWSTR = w!("Chuckhole Grab");
fn class() -> PCWSTR { if eyes::driven() { w!("ChuckholeGrabTest") } else { CLASS } }
fn tell_it(m: u32) -> bool { unsafe { FindWindowW(class(), MAIN_NAME).is_ok_and(|w| { let _ = AllowSetForegroundWindow(ASFW_ANY); PostMessageW(Some(w), m, WPARAM(0), LPARAM(0)).is_ok() }) } }
#[allow(dead_code)] // Chuckhole has its own way
pub fn quit() { tell_it(WM_CLOSE); }
/// Opens the settings of the one that's running. It may only just be starting.
pub fn settings() { for _ in 0..40 { if tell_it(WM_SET) { return } std::thread::sleep(Duration::from_millis(50)) } }
/// Nothing of it is on the screen, nothing is being got, and there's no game or film on. Then it can be closed for a moment, and nobody notices.
#[allow(dead_code)] // Chuckhole has its own way
pub fn idle() -> bool {
    let hidden = |n| unsafe { FindWindowW(class(), n).is_ok_and(|w| !IsWindowVisible(w).as_bool()) };
    let full = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s));
    JOBS.lock().unwrap().is_empty() && [w!("Chuckhole Grab monster"), w!("Chuckhole Grab card"), w!("Chuckhole Grab airdrop"), w!("Chuckhole Grab settings")].into_iter().all(hidden) && !full
}
pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _one = CreateMutexW(None, false, if eyes::driven() { w!("ChuckholeGrabTest") } else { host::ONLY });
        // Started again while it's running: then you're looking for its settings. Unless it was the installer, after an update.
        if GetLastError() == ERROR_ALREADY_EXISTS { return if host::ALONE && !std::env::args().any(|a| a == "--again") { settings() } }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let _ = keep::get();
        fetch::sweep();
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = class();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: inst, lpszClassName: class, ..Default::default() });
        let make = |ex, n| CreateWindowExW(ex, class, n, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None);
        let small = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let (Ok(main), Ok(perch), Ok(card)) = (make(WS_EX_TOOLWINDOW, MAIN_NAME), make(small, w!("Chuckhole Grab monster")), make(small, w!("Chuckhole Grab card"))) else { return };
        // Clicks go through what falls from the sky.
        let (Ok(sky), Ok(menu)) = (make(small | WS_EX_TRANSPARENT, w!("Chuckhole Grab airdrop")), make(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("Chuckhole Grab settings"))) else { return };
        MAIN.store(main.0 as isize, SeqCst);
        APP.with(|a| *a.borrow_mut() = Some(App { main, perch, card, letters: Letters::new(), found: None, pop: 1.0, hot: None, corner: None, at: POINT::default(), nook: POINT::default(), fold: 0.0, folding: false, told: vec![], shut: false, turned: Instant::now(), drag: None, put: None, bite: None, panel: Panel::on(menu, 1.0), sky, act: None, card_at: RECT::default(), chewing: false, gaping: false, over_card: false, spots: vec![], card_spots: vec![], drawn: Instant::now(), pals: false }));
        if host::ALONE && !eyes::driven() { tray(main, NIM_ADD) }
        let _ = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT);
        std::thread::spawn(|| eyes::watch(|t| { TOLD.lock().unwrap().push(t); post(WM_EYES) }));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    }
}

/// Pictures of everything, to look at without putting anything on the screen.
#[cfg(debug_assertions)]
#[allow(dead_code)]
pub fn sheet(to: &str) {
    let l = Letters::new();
    let mut px = Pixmap::new(1700, 1460).unwrap();
    px.fill(tiny_skia::Color::from_rgba8(150, 160, 178, 255));
    let mut lay = |p: &Pixmap, x: i32, y: i32| px.draw_pixmap(x, y, p.as_ref(), &Default::default(), tiny_skia::Transform::identity(), None);
    let j = |t: &str, want, now, started| Job { url: "https://www.pinterest.com/pin/1/".into(), want, title: t.into(), now, stop: Default::default(), started, ended: None };
    let all = [j("Big Buck Bunny, the whole film with a very long name", Want::Mp4, Now::Loading(0.62), true), j("", Want::Mp3, Now::Looking, true), j("नमस्ते दुनिया, origami", Want::Mp3, Now::Done("a".into()), true), j("", Want::Mp4, Now::Failed("Only for people who are signed in, so I can't get it".into()), true), j("", Want::Mp4, Now::Tool(0.7), true), j("Next one", Want::Mp4, Now::Looking, false)];
    for (i, (look, color, hat)) in [(1u8, 0u8, 1u8), (2, 4, 2)].into_iter().enumerate() {
        keep::change(|k| (k.look, k.color, k.hat, k.folder) = (look, color, hat, if i == 1 { std::env::temp_dir().display().to_string() } else { String::new() }));
        let x = i as i32 * 430;
        for (n, b) in [None, Some(0.25), Some(0.55), Some(0.9)].into_iter().enumerate() { if let Some((p, _)) = note(&l, 1.0, (n == 0).then_some(Do::Set), true, b.map(|b| (Do::Grab(Want::Mp3), b))) { lay(&p, 20 + x, 20 + n as i32 * 84) } }
        if let Some((p, _)) = card(1.0, &all, Some(Do::Folder(2)), true, Some(0.3), i == 1) { lay(&p, 20 + x, 365) }
        let mut m = Panel::on(HWND::default(), 1.0);
        m.start(); m.born = None;
        if let Some((p, _)) = m.picture(&l) { lay(&p, 20 + x, 780) }
    }
    for (i, hat) in (0..HATS as u8).enumerate() {
        keep::change(|k| (k.look, k.hat) = (1 + i as u8 % 2, hat));
        for (n, hot) in [None, Some(Do::Ask), Some(Do::Never)].into_iter().enumerate() { if let Some((p, _)) = tiny(1.0 + n as f32 * 0.5, hot) { lay(&p, 20 + i as i32 * 235 + [0, 50, 125][n], 1345) } }
    }
    if let Some((p, _)) = card(1.75, &all[..3], None, true, Some(0.1), false) { lay(&p, 900, 500) }
    let mut p = Pixmap::new(1010, 460).unwrap();
    play::sheet(&mut p);
    lay(&p, 880, 20);
    let _ = px.save_png(to);
}
/// The icon of the program, in every size Windows wants.
#[cfg(debug_assertions)]
#[allow(dead_code)]
pub fn icon(to: &str) {
    let all: Vec<(u32, Vec<u8>)> = [16u32, 20, 24, 32, 40, 48, 64, 128, 256].iter().map(|n| { let mut px = Pixmap::new(*n, *n).unwrap(); draw::at(&mut px, Mood::default(), 0.0, 0.0, *n as f32); (*n, px.encode_png().unwrap()) }).collect();
    let mut b = vec![0u8, 0, 1, 0, all.len() as u8, 0];
    let mut at = 6 + 16 * all.len() as u32;
    for (n, d) in &all { b.extend([*n as u8, *n as u8, 0, 0, 1, 0, 32, 0]); b.extend((d.len() as u32).to_le_bytes()); b.extend(at.to_le_bytes()); at += d.len() as u32 }
    for (_, d) in &all { b.extend(d) }
    let _ = std::fs::write(to, b);
}
#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
    #[test]
    fn the_note_and_the_monster_share_a_corner() {
        for s in [1.0, 1.25, 1.5, 2.0] { for c in 0..4 {
            let small = rect(cornered(&SCREEN, tiny_size(s), s, c), tiny_size(s));
            assert_eq!(nearest(&SCREEN, &small), c);
            assert_eq!(over(&SCREEN, &small, note_size(s)), cornered(&SCREEN, note_size(s), s, c), "{s} {c}");
        } }
        assert_eq!(cornered(&SCREEN, note_size(1.0), 1.0, 0), POINT { x: 1588, y: 950 });
        assert_eq!(cornered(&SCREEN, tiny_size(1.0), 1.0, 3), POINT { x: 14, y: 14 });
    }
    #[test]
    fn it_opens_over_the_monster_wherever_that_was_put() {
        for x in (-50..2000).step_by(41) { for y in (-50..1100).step_by(29) {
            let b = rect(within(&SCREEN, tiny_size(1.0), POINT { x, y }), tiny_size(1.0));
            let n = rect(over(&SCREEN, &b, note_size(1.0)), note_size(1.0));
            assert!(n.left >= 0 && n.top >= 0 && n.right <= 1920 && n.bottom <= 1040, "{n:?}");
            assert!(n.left <= b.left && n.top <= b.top && n.right >= b.right && n.bottom >= b.bottom, "{b:?} {n:?}");
        } }
    }
    #[test]
    fn the_card_makes_room() {
        let size = (318, 140);
        for c in 0..4 {
            let alone = beside(&SCREEN, size, 1.0, c, None);
            assert_eq!(alone, cornered(&SCREEN, size, 1.0, c));
            // Something far away doesn't matter.
            assert_eq!(beside(&SCREEN, size, 1.0, c, Some(rect(POINT { x: 900, y: 500 }, (46, 46)))), alone);
            for there in [tiny_size(1.0), note_size(1.0)] {
                let o = rect(cornered(&SCREEN, there, 1.0, c), there);
                let b = rect(beside(&SCREEN, size, 1.0, c, Some(o)), size);
                assert!(b.bottom + 8 == o.top || b.top == o.bottom + 8, "{c} {b:?} {o:?}");
            }
        }
    }
    #[test]
    fn the_small_cross_is_only_a_part_of_the_monster() {
        for s in [1.0, 1.5, 2.0] {
            let (px, l) = tiny(s, None).unwrap();
            let w = px.width() as i32;
            assert_eq!(hit(&l, w - 3, 3), Some(Do::Never));
            assert_eq!(hit(&l, w / 2, w / 2), Some(Do::Ask));
            assert_eq!(hit(&l, 3, w - 3), Some(Do::Ask));
        }
    }
    #[test]
    fn the_note_is_in_the_middle_but_not_under_the_mouse() {
        let r = SCREEN;
        assert_eq!(middle(&r, 1.0, POINT { x: 10, y: 10 }), POINT { x: 801, y: 482 });
        for s in [1.0, 1.25, 2.0] { for x in (0..1920).step_by(37) { for y in (0..1040).step_by(23) {
            let a = middle(&r, s, POINT { x, y });
            let (w, h) = ((WIDE * s) as i32, (NOTE * s) as i32);
            assert!(!(x >= a.x && x < a.x + w && y >= a.y && y < a.y + h), "{x},{y} {a:?}");
            assert!(a.y >= 0 && a.y + h <= 1040);
        } } }
    }
}
