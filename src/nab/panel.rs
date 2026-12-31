//! The small menu with the settings. It's drawn here too, so that it looks like the rest and needs nothing else.
use super::draw::{self, *};
use super::ui::{area, wide_of, write};
use super::{host, keep};
use std::time::Instant;
use tiny_skia::*;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;

pub const WIDE: f32 = 400.0;
const TOP: f32 = 86.0;
const ROW: f32 = 38.0;
const HEADS: f32 = 48.0;
const FACE: f32 = 58.0;
const FLIGHT: f32 = 0.55;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Set { Close, On, Folder, Downloads, Look(u8), Color(u8), Hat(u8), Place(u8), Wait(u8), Eat, End(u8), Starts, Updates }
#[derive(Default)]
pub struct Panel {
    pub win: HWND, pub open: bool, pub at: POINT, pub s: f32, pub hot: Option<Set>, pub spots: Vec<(RECT, Set)>,
    /// Where each switch is on its way to its new place.
    slide: [f32; 8],
    /// What flies into the monster's mouth, since when, and from where.
    fly: Option<(Sign, Instant, (f32, f32))>,
    happy: Option<Instant>,
    pub born: Option<Instant>,
    pub chute: bool,
}
pub fn high() -> f32 { TOP + ROW * if host::ALONE { 10.0 } else { 8.0 } + HEADS + 14.0 }

fn want(k: &keep::Keep) -> [f32; 8] { [!k.off as u8 as f32, k.look as f32, k.place as f32, k.wait as f32, k.eat as u8 as f32, k.end as f32, (host::ALONE && host::starts()) as u8 as f32, k.updates as u8 as f32] }
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb { let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8; (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2)) }
fn ease(t: f32) -> f32 { t * t * (3.0 - 2.0 * t) }

impl Panel {
    pub fn on(win: HWND, s: f32) -> Panel { Panel { win, s, ..Default::default() } }
    pub fn start(&mut self) { (self.open, self.born, self.slide, self.fly, self.happy, self.hot) = (true, Some(Instant::now()), want(&keep::get()), None, None, None) }
    /// Something flies from there into its mouth.
    pub fn feed(&mut self, g: Sign, from: Option<Set>) {
        if !keep::lively() { return }
        let p = self.spots.iter().find(|s| Some(s.1) == from).map(|s| ((s.0.left + s.0.right) as f32 / 2.0, (s.0.top + s.0.bottom) as f32 / 2.0)).unwrap_or((200.0 * self.s, 200.0 * self.s));
        self.fly = Some((g, Instant::now(), p));
    }
    pub fn cheer(&mut self) { self.happy = Some(Instant::now()) }
    /// Where its mouth is on the screen.
    pub fn mouth(&self) -> (f32, f32) { let (x, y) = draw::mouth(FACE * self.s); (self.at.x as f32 + 16.0 * self.s + x, self.at.y as f32 + 14.0 * self.s + y) }
    /// One step on. False once nothing moves any more.
    pub fn step(&mut self) -> bool {
        let to = want(&keep::get());
        let mut busy = self.chute;
        for (a, b) in self.slide.iter_mut().zip(to) { if (*a - b).abs() < 0.01 || !keep::lively() { *a = b } else { *a += (b - *a) * 0.28; busy = true } }
        if self.fly.is_some_and(|f| f.1.elapsed().as_secs_f32() > FLIGHT) { self.fly = None; self.cheer() }
        if self.happy.is_some_and(|h| h.elapsed().as_millis() > 700) { self.happy = None }
        if self.born.is_some_and(|b| b.elapsed().as_millis() > 220) { self.born = None }
        busy || self.fly.is_some() || self.happy.is_some() || self.born.is_some()
    }
    pub fn picture(&self, l: &Letters) -> Option<(Pixmap, Vec<(RECT, Set)>)> {
        let (s, k, t) = (self.s, keep::get(), Transform::identity());
        let skin = draw::skin(keep::dark());
        let coat = mix(draw::coat().0, draw::coat().1, 0.25);
        let (w, h) = (WIDE * s, high() * s);
        let mut px = Pixmap::new(w.ceil() as u32, h.ceil() as u32)?;
        let mut spots = vec![];
        draw::sheet(&mut px, &skin, w, h, 24.0 * s, s);
        // Itself, on top. It likes what you give it.
        let near = self.fly.map(|f| f.1.elapsed().as_secs_f32() / FLIGHT);
        let hop = self.happy.map_or(0.0, |h| (h.elapsed().as_secs_f32() * 9.0).sin().abs() * (0.7 - h.elapsed().as_secs_f32()).max(0.0) * 6.0);
        draw::at(&mut px, Mood { open: if near.is_some() || self.chute { 1.0 } else { 0.25 }, eyes: (0.5, 0.6), happy: self.happy.is_some(), ..Default::default() }, 16.0 * s, (14.0 - hop) * s, FACE * s);
        l.put(&mut px, host::NAME, 88.0 * s, 40.0 * s, 21.0 * s, skin.ink);
        write(&mut px, "Saves the video you're watching", 88.0 * s, 48.0 * s, 12.5 * s, false, skin.soft, 1.0, w);
        let hot = |d: Set| self.hot == Some(d);
        let b = 30.0 * s;
        let (cx, cy) = (w - b - 14.0 * s, 14.0 * s);
        if hot(Set::Close) { fill(&mut px, round(cx, cy, b, b, 10.0 * s), skin.ink, 0.10, t) }
        sign(&mut px, Sign::Cross, cx + 6.0 * s, cy + 6.0 * s, 18.0 * s, skin.soft);
        spots.push((area(cx, cy, b, b), Set::Close));

        let end = w - 20.0 * s;
        let mut y = TOP * s;
        let row = |px: &mut Pixmap, y: f32, t: &str, high: f32| write(px, t, 20.0 * s, y + (high * s - 13.5 * s * 1.33) / 2.0, 13.5 * s, false, skin.ink, 1.0, w);
        let switch = |px: &mut Pixmap, spots: &mut Vec<(RECT, Set)>, y: f32, on: f32, d: Set| {
            let (a, b) = (42.0 * s, 24.0 * s);
            let (x, y0) = (end - a, y + (ROW * s - b) / 2.0);
            fill(px, round(x, y0, a, b, b / 2.0), mix(mix(skin.back, skin.ink, if hot(d) { 0.32 } else { 0.24 }), coat, on), 1.0, t);
            fill(px, round(x + 3.0 * s + on * (a - b), y0 + 3.0 * s, b - 6.0 * s, b - 6.0 * s, b / 2.0), WHITE, 1.0, t);
            spots.push((area(20.0 * s, y, end - 20.0 * s, ROW * s), d));
        };
        let choice = |px: &mut Pixmap, spots: &mut Vec<(RECT, Set)>, y: f32, at: f32, l: &[(&str, Set)], a: f32| {
            let size = 12.5 * s;
            let wide: Vec<f32> = l.iter().map(|o| wide_of(o.0, size) + 22.0 * s).collect();
            let (all, h) = (wide.iter().sum::<f32>(), 28.0 * s);
            let (x0, y0) = (end - all, y + (ROW * s - h) / 2.0);
            fill(px, round(x0 - 2.0 * s, y0 - 2.0 * s, all + 4.0 * s, h + 4.0 * s, 16.0 * s), skin.ink, 0.08 * a, t);
            // The light part slides over to what's chosen.
            let left = |i: usize| x0 + wide[..i].iter().sum::<f32>();
            let (i, f) = ((at.max(0.0) as usize).min(l.len() - 1), at.max(0.0).fract());
            let j = (i + 1).min(l.len() - 1);
            fill(px, round(left(i) + (left(j) - left(i)) * f, y0, wide[i] + (wide[j] - wide[i]) * f, h, 14.0 * s), coat, a, t);
            for (n, (name, d)) in l.iter().enumerate() {
                let lit = (1.0 - (at - n as f32).abs()).clamp(0.0, 1.0);
                if hot(*d) && lit < 0.5 { fill(px, round(left(n), y0, wide[n], h, 14.0 * s), skin.ink, 0.08, t) }
                write(px, name, left(n) + 11.0 * s, y0 + (h - size * 1.33) / 2.0, size, false, mix(skin.soft, WHITE, lit), a, w);
                spots.push((area(left(n), y0, wide[n], h), *d));
            }
        };

        row(&mut px, y, "Ask me about videos", ROW); switch(&mut px, &mut spots, y, self.slide[0], Set::On); y += ROW * s;

        row(&mut px, y, "Save to", ROW);
        {
            let (size, h) = (12.5 * s, 28.0 * s);
            let y0 = y + (ROW * s - h) / 2.0;
            let c = wide_of("Change", size) + 22.0 * s;
            fill(&mut px, round(end - c, y0, c, h, 14.0 * s), coat, 1.0, t);
            if hot(Set::Folder) { fill(&mut px, round(end - c, y0, c, h, 14.0 * s), WHITE, 0.2, t) }
            write(&mut px, "Change", end - c + 11.0 * s, y0 + (h - size * 1.33) / 2.0, size, false, WHITE, 1.0, w);
            spots.push((area(end - c, y0, c, h), Set::Folder));
            let mut right = end - c - 8.0 * s;
            if !k.folder.is_empty() {
                // Back to Downloads.
                right -= 22.0 * s;
                if hot(Set::Downloads) { fill(&mut px, round(right, y0 + 3.0 * s, 22.0 * s, 22.0 * s, 8.0 * s), skin.ink, 0.1, t) }
                sign(&mut px, Sign::Cross, right + 4.0 * s, y0 + 7.0 * s, 14.0 * s, skin.soft);
                spots.push((area(right, y0, 22.0 * s, h), Set::Downloads));
                right -= 4.0 * s;
            }
            let p = keep::downloads();
            let gone = !k.folder.is_empty() && !std::path::Path::new(&k.folder).is_dir();
            let name = if gone { "Not there, so Downloads".to_string() } else if k.folder.is_empty() { "Downloads".into() } else { p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into()) };
            let n = wide_of(&name, size).min(right - 110.0 * s);
            write(&mut px, &name, right - n, y0 + (h - size * 1.33) / 2.0, size, false, if gone { skin.bad } else { skin.ink }, 1.0, n + 1.0);
            sign(&mut px, Sign::Folder, right - n - 23.0 * s, y0 + 5.0 * s, 17.0 * s, SUN);
        }
        y += ROW * s;

        row(&mut px, y, "Look", ROW); choice(&mut px, &mut spots, y, self.slide[1], &[("Like Windows", Set::Look(0)), ("Light", Set::Look(1)), ("Dark", Set::Look(2))], 1.0); y += ROW * s;

        row(&mut px, y, "Colour", ROW);
        for (i, c) in COATS.iter().enumerate() {
            let (d, r) = (Set::Color(i as u8), 12.0 * s);
            let x = end - r - (COATS.len() - 1 - i) as f32 * 32.0 * s;
            let ym = y + ROW * s / 2.0;
            if k.color == i as u8 { fill(&mut px, round(x - r - 3.5 * s, ym - r - 3.5 * s, 2.0 * r + 7.0 * s, 2.0 * r + 7.0 * s, r * 2.0), skin.ink, 0.85, t); fill(&mut px, round(x - r - 1.5 * s, ym - r - 1.5 * s, 2.0 * r + 3.0 * s, 2.0 * r + 3.0 * s, r * 2.0), skin.back, 1.0, t) }
            let r = if hot(d) { r + 1.0 * s } else { r };
            fill(&mut px, round(x - r, ym - r, 2.0 * r, 2.0 * r, r), c.0, 1.0, t);
            spots.push((area(x - 16.0 * s, y, 32.0 * s, ROW * s), d));
        }
        y += ROW * s;

        row(&mut px, y, "Wears", HEADS);
        for i in 0..HATS {
            let (d, a) = (Set::Hat(i as u8), 40.0 * s);
            let x = end - (HATS - i) as f32 * a;
            let y0 = y + (HEADS * s - a) / 2.0;
            if k.hat == i as u8 { fill(&mut px, round(x, y0, a, a, 12.0 * s), coat, 0.32, t) } else if hot(d) { fill(&mut px, round(x, y0, a, a, 12.0 * s), skin.ink, 0.08, t) }
            draw::in_suit(&mut px, Mood { open: 0.2, ..Default::default() }, x + 4.0 * s, y0 + 4.0 * s, a - 8.0 * s, k.color, i as u8);
            spots.push((area(x, y0, a, a), d));
        }
        y += HEADS * s;

        row(&mut px, y, "Where it asks", ROW); choice(&mut px, &mut spots, y, self.slide[2], &[("Middle", Set::Place(0)), ("Corner", Set::Place(1)), ("Only the monster", Set::Place(2))], 1.0); y += ROW * s;
        row(&mut px, y, "Waits for you", ROW); choice(&mut px, &mut spots, y, self.slide[3], &[("2 seconds", Set::Wait(0)), ("4", Set::Wait(1)), ("8", Set::Wait(2))], if k.place == 2 { 0.45 } else { 1.0 }); y += ROW * s;
        row(&mut px, y, "Eats the video while it loads", ROW); switch(&mut px, &mut spots, y, self.slide[4], Set::Eat); y += ROW * s;
        row(&mut px, y, "When it's done", ROW); choice(&mut px, &mut spots, y, self.slide[5], &[("Airdrop", Set::End(0)), ("Confetti", Set::End(1)), ("Nothing", Set::End(2))], 1.0); y += ROW * s;
        if host::ALONE {
            row(&mut px, y, "Starts with Windows", ROW); switch(&mut px, &mut spots, y, self.slide[6], Set::Starts); y += ROW * s;
            row(&mut px, y, "Updates by itself", ROW); switch(&mut px, &mut spots, y, self.slide[7], Set::Updates);
        }

        if let (Some((g, _, from)), Some(p)) = (self.fly, near) {
            let (mx, my) = draw::mouth(FACE * s);
            let (to, e) = ((16.0 * s + mx, 14.0 * s + my), ease(p.min(1.0)));
            let size = 30.0 * s * (1.0 - 0.72 * e);
            let (x, y) = (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e - (e * std::f32::consts::PI).sin() * 34.0 * s);
            sign(&mut px, g, x - size / 2.0, y.max(size / 2.0) - size / 2.0, size, SUN);
        }
        Some((px, spots))
    }
}
/// Windows' own window to choose a folder.
pub fn ask_folder(owner: HWND) -> Option<String> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST).ok()?;
        let t: Vec<u16> = "Where should your videos go?".encode_utf16().chain([0]).collect();
        let _ = d.SetTitle(PCWSTR(t.as_ptr()));
        let now: Vec<u16> = keep::downloads().to_string_lossy().encode_utf16().chain([0]).collect();
        if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(now.as_ptr()), None) { let _ = d.SetFolder(&i); }
        d.Show(Some(owner)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
