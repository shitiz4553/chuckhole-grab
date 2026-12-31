//! The moving pictures for its page on GitHub, made of the app's own drawings: see clips.sh. Never in a release.
use super::draw::{self, *};
use super::fetch::{Now, Want};
use super::panel::{self, Panel};
use super::play::Act;
use super::ui::{card, note, write, Do, Job};
use super::keep;
use std::io::Write;
use tiny_skia::*;
use windows::Win32::Foundation::HWND;

const RATE: f32 = 20.0;
fn ease(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * ease(t) }
fn put(px: &mut Pixmap, p: &Pixmap, x: f32, y: f32, a: f32) { px.draw_pixmap(x as i32, y as i32, p.as_ref(), &PixmapPaint { opacity: a, ..Default::default() }, Transform::identity(), None) }
fn send(px: &Pixmap) { let _ = std::io::stdout().lock().write_all(px.data()); }
fn hand(px: &mut Pixmap, x: f32, y: f32, down: bool) {
    let mut b = PathBuilder::new();
    b.move_to(0.0, 0.0); for p in [(0.0, 21.0), (5.3, 16.2), (9.0, 24.6), (12.9, 23.0), (9.2, 14.8), (16.4, 14.6)] { b.line_to(p.0, p.1) } b.close();
    let (p, k) = (b.finish(), if down { 0.86 } else { 1.0 });
    let t = Transform::from_scale(k, k).post_translate(x, y);
    if let Some(e) = p.as_ref().and_then(|p| p.stroke(&Stroke { width: 3.0, line_join: LineJoin::Round, ..Default::default() }, 2.0)) { fill(px, Some(e), INK, 1.0, t) }
    fill(px, p, WHITE, 1.0, t);
}
/// A browser with a film in it: a small monster walks over hills.
fn page(px: &mut Pixmap, t: f32) {
    let id = Transform::identity();
    px.fill(Color::from_rgba8(196, 206, 236, 255));
    fill(px, round(40.0, 26.0, 800.0, 500.0, 16.0), WHITE, 1.0, id);
    fill(px, round(40.0, 26.0, 800.0, 40.0, 16.0), (233, 228, 245), 1.0, id);
    fill(px, round(40.0, 50.0, 800.0, 16.0, 0.0), (233, 228, 245), 1.0, id);
    for (i, c) in [(255, 92, 108), (255, 200, 40), (44, 204, 141)].into_iter().enumerate() { fill(px, round(58.0 + i as f32 * 20.0, 40.0, 12.0, 12.0, 6.0), c, 1.0, id) }
    fill(px, round(140.0, 35.0, 420.0, 22.0, 11.0), WHITE, 1.0, id);
    let mut v = Pixmap::new(720, 405).unwrap();
    v.fill(Color::from_rgba8(126, 178, 255, 255));
    fill(&mut v, round(560.0 - t * 6.0, 46.0, 70.0, 70.0, 35.0), SUN, 1.0, id);
    for (far, c, h) in [(9.0, (112, 206, 170), 230.0), (26.0, (64, 178, 134), 286.0), (52.0, (36, 140, 104), 338.0)] {
        let mut b = PathBuilder::new();
        b.move_to(0.0, 405.0);
        for i in 0..=72 { let x = i as f32 * 10.0; b.line_to(x, h + ((x + t * far) * 0.013).sin() * 26.0 + ((x + t * far) * 0.031).sin() * 9.0) }
        b.line_to(720.0, 405.0); b.close();
        fill(&mut v, b.finish(), c, 1.0, id);
    }
    draw::in_suit(&mut v, Mood { open: 0.3 + 0.3 * (t * 7.0).sin(), eyes: (0.7, 0.0), ..Default::default() }, 300.0, 236.0 - (t * 7.0).sin().abs() * 14.0, 104.0, 5, 3);
    fill(&mut v, round(18.0, 386.0, 684.0, 5.0, 2.5), WHITE, 0.4, id);
    fill(&mut v, round(18.0, 386.0, 684.0 * (0.12 + t * 0.018), 5.0, 2.5), (255, 70, 80), 1.0, id);
    put(px, &v, 80.0, 86.0, 1.0);
}
fn hero() {
    keep::change(|k| (k.look, k.color, k.hat, k.end) = (2, 0, 0, 0));
    let l = Letters::new();
    let (s, job) = (1.25, |now| [Job::shown("Walking home", Want::Mp3, now)]);
    let (nx, ny) = (880.0 - 332.0 * s, 550.0 - 90.0 * s);
    let act = Act::new(0, true, (880.0 - 332.0 * s + 33.0 * s, 550.0 - 92.0 * s + 40.0 * s), 0.0, s).unwrap();
    for f in 0..(9.4 * RATE) as i32 {
        let t = f as f32 / RATE;
        let mut px = Pixmap::new(880, 550).unwrap();
        page(&mut px, t);
        let (ask, click, done) = (1.0, 2.8, 5.6);
        // It takes the place of the note, once that has swallowed the button.
        if t > click + 0.55 {
            let now = if t < done { Now::Loading(((t - click - 0.1) / (done - click - 0.2)).clamp(0.0, 1.0)) } else { Now::Done("a".into()) };
            let a = act.at(t - done);
            let open = t > done + 0.8 && a.is_some();
            if let Some((c, _)) = card(s, &job(now), None, true, (t < done).then_some(t), open) { put(&mut px, &c, 880.0 - 332.0 * s, 550.0 - 92.0 * s, ((t - click - 0.55) * 6.0).min(1.0)) }
            if let Some((p, at)) = a.filter(|_| t > done) { put(&mut px, &p, at.x as f32, at.y as f32, 1.0) }
        }
        if t > ask && t < click + 0.55 {
            let hot = (t > 2.4 && t < click).then_some(Do::Grab(Want::Mp3));
            let bite = (t >= click).then(|| (Do::Grab(Want::Mp3), ((t - click) / 0.5).min(1.0)));
            if let Some((n, _)) = note(&l, s, hot, true, bite) { let p = ((t - ask) * 5.0).min(1.0); put(&mut px, &n, nx, ny + (1.0 - p) * 14.0, p) }
        }
        let (bx, by) = (nx + 152.0 * s, ny + 50.0 * s);
        let (x, y) = if t < 3.4 { (mix(560.0, bx, (t - 1.5) / 0.9), mix(300.0, by, (t - 1.5) / 0.9)) } else { (mix(bx, 560.0, (t - 3.6) / 1.2), mix(by, 420.0, (t - 3.6) / 1.2)) };
        hand(&mut px, x, y, (t - click).abs() < 0.1);
        send(&px);
    }
}
fn looks() {
    let l = Letters::new();
    let all = [(1u8, 0u8, 0u8), (1, 1, 3), (2, 1, 3), (2, 4, 2), (2, 2, 4), (1, 2, 4), (1, 3, 5), (1, 5, 1), (2, 6, 6), (1, 0, 0)];
    let mut m: Option<Panel> = None;
    for (n, (look, color, hat)) in all.into_iter().enumerate() {
        keep::change(|k| (k.look, k.color, k.hat, k.end) = (look, color, hat, (n % 3) as u8));
        let p = m.get_or_insert_with(|| { let mut p = Panel::on(HWND::default(), 1.0); p.start(); p.born = None; p });
        for f in 0..18 {
            let mut px = Pixmap::new(880, 560).unwrap();
            px.fill(if look == 2 { Color::from_rgba8(70, 62, 104, 255) } else { Color::from_rgba8(196, 206, 236, 255) });
            p.step();
            if let Some((a, _)) = p.picture(&l) { put(&mut px, &a, 24.0, (560.0 - panel::high()) / 2.0, 1.0) }
            let t = f as f32 / RATE;
            if let Some((a, _)) = note(&l, 1.25, None, true, None) { put(&mut px, &a, 456.0, 70.0, 1.0) }
            let jobs = [Job::shown("Walking home", Want::Mp4, Now::Loading(0.2 + (n as f32 + t) * 0.07)), Job::shown("A very good song", Want::Mp3, Now::Done("a".into()))];
            if let Some((a, _)) = card(1.25, &jobs, None, true, Some(n as f32 * 0.9 + t), false) { put(&mut px, &a, 456.0, 230.0, 1.0) }
            write(&mut px, "Seven colours, seven outfits, light or dark", 470.0, 426.0, 16.0, false, if look == 2 { WHITE } else { INK }, 0.8, 400.0);
            send(&px);
        }
    }
}
/// Raw pictures, one after the other, to stdout: 880 by 550, or 880 by 560.
pub fn film(name: &str) { if name == "looks" { looks() } else { hero() } }
