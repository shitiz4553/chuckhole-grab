//! What happens when a video is done: it comes down on a parachute, into the monster's mouth, or there's confetti.
//! A small window of its own that's only there meanwhile.
use super::draw::{self, *};
use std::time::Instant;
use tiny_skia::*;
use windows::Win32::Foundation::POINT;

const FALL: f32 = 1.8;
const GULP: f32 = 0.34;
const PARTY: f32 = 1.5;
/// The parachute's picture, and where in it the box hangs.
const WIDE: f32 = 150.0;
const HIGH: f32 = 196.0;
const BOX: (f32, f32) = (75.0, 160.0);

enum What { Drop { chute: Pixmap, crate_: Pixmap }, Party }
pub struct Act { what: What, from: Instant, to: (f32, f32), top: f32, s: f32 }

fn chute(s: f32) -> Option<Pixmap> {
    let mut px = Pixmap::new((WIDE * s).ceil() as u32, (HIGH * s).ceil() as u32)?;
    let t = Transform::from_scale(s, s);
    let main = draw::coat().0;
    for x in [14.0, 54.5, 95.5, 136.0] {
        let mut b = PathBuilder::new();
        b.move_to(x, 62.0); b.line_to(75.0 + (x - 75.0) * 0.25, 142.0);
        fill(&mut px, b.finish().and_then(|p| p.stroke(&Stroke { width: 1.6, ..Default::default() }, 2.0)), (140, 130, 160), 1.0, t);
    }
    // Five strips that meet at the top, and hang down a little between the lines.
    let edge = |i: usize| 12.0 + 25.2 * i as f32;
    for i in 0..5 {
        let (a, b) = (edge(i), edge(i + 1));
        let bend = |x: f32| 75.0 + (x - 75.0) * 1.02;
        let mut p = PathBuilder::new();
        p.move_to(75.0, 4.0);
        p.quad_to(bend(a), 6.0, a, 62.0);
        p.quad_to((a + b) / 2.0, 52.0, b, 62.0);
        p.quad_to(bend(b), 6.0, 75.0, 4.0);
        p.close();
        fill(&mut px, p.finish(), if i % 2 == 0 { main } else { WHITE }, 1.0, t);
    }
    Some(px)
}
fn parcel(s: f32, tune: bool) -> Option<Pixmap> {
    let mut px = Pixmap::new((48.0 * s).ceil() as u32, (48.0 * s).ceil() as u32)?;
    let t = Transform::from_scale(s, s);
    fill(&mut px, round(4.0, 6.0, 40.0, 40.0, 10.0), (206, 146, 12), 1.0, t);
    fill(&mut px, round(4.0, 3.0, 40.0, 40.0, 10.0), SUN, 1.0, t);
    sign(&mut px, if tune { Sign::Tune } else { Sign::Play }, 12.0 * s, 11.0 * s, 24.0 * s, INK);
    Some(px)
}
fn smooth() -> PixmapPaint { PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() } }

impl Act {
    /// `to` is the mouth it ends in, and `top` the upper edge of that screen.
    pub fn new(end: u8, tune: bool, to: (f32, f32), top: f32, s: f32) -> Option<Act> {
        let what = match end { 0 => What::Drop { chute: chute(s)?, crate_: parcel(s, tune)? }, 1 => What::Party, _ => return None };
        Some(Act { what, from: Instant::now(), to, top, s })
    }
    pub fn open(&self) -> bool { matches!(self.what, What::Drop { .. }) && self.from.elapsed().as_secs_f32() > FALL * 0.45 }
    pub fn frame(&self) -> Option<(Pixmap, POINT)> { self.at(self.from.elapsed().as_secs_f32()) }
    /// Its picture and where that goes, so long after it began. Nothing once it's over.
    pub fn at(&self, now: f32) -> Option<(Pixmap, POINT)> {
        let s = self.s;
        match &self.what {
            What::Drop { chute, crate_ } => {
                if now > FALL + GULP { return None }
                let (p, g) = ((now / FALL).min(1.0), ((now - FALL) / GULP).clamp(0.0, 1.0));
                // Quick at first, then slowly, and it swings less and less.
                let calm = 1.0 - p;
                let swing = (now * 3.3).sin() * (0.05 + 0.2 * calm) * (1.0 - g) * calm.min(0.2) * 5.0;
                let begin = self.top - (HIGH - BOX.1) * s;
                let y = begin + (self.to.1 - begin) * (1.0 - calm.powf(1.7));
                let x = self.to.0 + (now * 3.3 - 0.5).sin() * 34.0 * s * calm;
                let (w, h) = ((WIDE + 40.0) * s, (HIGH + 20.0) * s);
                let mut px = Pixmap::new(w.ceil() as u32, h.ceil() as u32)?;
                let (cx, cy) = ((BOX.0 + 20.0) * s, BOX.1 * s);
                let turn = Transform::from_rotate_at(swing.to_degrees(), cx, 40.0 * s);
                let paint = PixmapPaint { opacity: 1.0 - g, ..smooth() };
                // Once the box is in its mouth the parachute sinks down and fades.
                px.draw_pixmap(0, 0, chute.as_ref(), &paint, Transform::from_translate(20.0 * s, g * 44.0 * s).post_concat(turn), None);
                let k = 1.0 - g * 0.9;
                px.draw_pixmap(0, 0, crate_.as_ref(), &smooth(), Transform::from_translate(-24.0 * s, -24.0 * s).post_scale(k, k).post_translate(cx, cy).post_concat(turn), None);
                Some((px, POINT { x: (x - cx) as i32, y: (y - cy) as i32 }))
            }
            What::Party => {
                if now > PARTY { return None }
                let (w, h) = (330.0 * s, 230.0 * s);
                let mut px = Pixmap::new(w.ceil() as u32, h.ceil() as u32)?;
                let (cx, cy) = (60.0 * s, 206.0 * s);
                let fade = ((PARTY - now) / 0.45).min(1.0);
                for i in 0..46u32 {
                    let r = |k: u32| ((i.wrapping_mul(2654435761).wrapping_add(k.wrapping_mul(40503)) ^ (i * 7919 + k * 104729)) % 1000) as f32 / 1000.0;
                    let (vx, vy) = ((r(1) * 260.0 - 40.0) * s, -(230.0 + r(2) * 250.0) * s);
                    let (x, y) = (cx + vx * now * (1.0 - now * 0.18), cy + vy * now + 300.0 * s * now * now);
                    let turn = Transform::from_rotate((r(3) * 720.0 - 360.0) * now).post_translate(x, y);
                    let c = [draw::coat().0, PINK, SUN, BLUE, MINT][(i % 5) as usize];
                    let (a, b) = (8.0 * s, 5.0 * s * (0.35 + 0.65 * (now * 9.0 + i as f32).sin().abs()));
                    fill(&mut px, round(-a / 2.0, -b / 2.0, a, b, 1.5 * s), c, fade, turn);
                }
                Some((px, POINT { x: (self.to.0 - cx) as i32, y: (self.to.1 - cy) as i32 }))
            }
        }
    }
}
#[cfg(debug_assertions)]
#[allow(dead_code)]
pub fn sheet(px: &mut Pixmap) {
    for (i, t) in [0.3f32, 0.9, 1.5, 1.95].iter().enumerate() { if let Some((p, _)) = Act::new(0, i % 2 == 1, (0.0, 600.0), 0.0, 1.0).and_then(|a| a.at(*t)) { px.draw_pixmap(i as i32 * 195, 0, p.as_ref(), &Default::default(), Transform::identity(), None) } }
    for (i, t) in [0.25f32, 0.7, 1.2].iter().enumerate() { if let Some((p, _)) = Act::new(1, false, (0.0, 0.0), 0.0, 1.0).and_then(|a| a.at(*t)) { px.draw_pixmap(i as i32 * 335, 220, p.as_ref(), &Default::default(), Transform::identity(), None) } }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_box_ends_in_the_mouth() {
        for s in [1.0f32, 1.5] {
            let a = Act::new(0, true, (1700.0, 900.0), 0.0, s).unwrap();
            let (_, first) = a.at(0.0).unwrap();
            assert!((first.y as f32) < -100.0 * s, "it starts above the screen: {first:?}");
            let (px, last) = a.at(FALL).unwrap();
            assert!((last.x as f32 + 95.0 * s - 1700.0).abs() < 3.0 && (last.y as f32 + 160.0 * s - 900.0).abs() < 3.0, "{last:?}");
            assert!(px.width() < 400 && a.at(FALL + GULP + 0.01).is_none());
        }
        assert!(Act::new(2, false, (0.0, 0.0), 0.0, 1.0).is_none());
    }
}
