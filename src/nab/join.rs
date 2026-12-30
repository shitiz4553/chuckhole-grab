//! Puts a picture and its sound into one MP4. Nothing is packed again, only moved, so it's quick and as good as it was.
//! It reads the two kinds that sites give in pieces: MP4s, whole or in fragments, and MPEG streams (.ts) with H.264 and AAC.
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

type Res<T> = Result<T, String>;
/// One picture, or one bit of sound: where it is, and for how long.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Bit { at: u64, size: u32, long: u32, late: i32, key: bool }
#[derive(Default)]
struct Track { picture: bool, scale: u32, kind: Vec<u8>, w: u32, h: u32, skip: i64, start: i64, bits: Vec<Bit> }

fn u16b(b: &[u8], i: usize) -> Option<u32> { Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32) }
fn u32b(b: &[u8], i: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)) }
fn u64b(b: &[u8], i: usize) -> Option<u64> { Some(u64::from_be_bytes(b.get(i..i + 8)?.try_into().ok()?)) }

/* ---------- reading an MP4 ---------- */

/// The boxes in there: what they're called, and what's in them.
fn boxes(b: &[u8]) -> Vec<(&[u8], &[u8])> {
    let (mut l, mut i) = (vec![], 0);
    while let (Some(n), Some(k)) = (u32b(b, i), b.get(i + 4..i + 8)) {
        let (head, n) = if n == 1 { (16, u64b(b, i + 8).unwrap_or(0) as usize) } else if n == 0 { (8, b.len() - i) } else { (8, n as usize) };
        if n < head { break }
        let Some(d) = i.checked_add(n).and_then(|e| b.get(i + head..e)) else { break };
        l.push((k, d));
        i += n;
    }
    l
}
fn one<'a>(b: &'a [u8], way: &[&[u8]]) -> Option<&'a [u8]> { let mut b = b; for w in way { b = boxes(b).into_iter().find(|x| x.0 == *w)?.1 } Some(b) }

fn mp4_in(f: &mut File) -> Res<Vec<Track>> {
    let whole = f.metadata().map_err(|e| e.to_string())?.len();
    let (mut at, mut tracks, mut ids, mut usual) = (0u64, Vec::<Track>::new(), vec![], vec![]);
    let mut head = [0u8; 16];
    while at + 8 <= whole {
        f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
        let n = f.read(&mut head).map_err(|e| e.to_string())?;
        let mut size = u32b(&head[..n], 0).unwrap_or(0) as u64;
        let mut skip = 8;
        if size == 1 { (size, skip) = (u64b(&head[..n], 8).unwrap_or(0), 16) } else if size == 0 { size = whole - at }
        if size < skip || at + size > whole { break }
        let kind: [u8; 4] = head[4..8].try_into().unwrap();
        if [*b"moov", *b"moof"].contains(&kind) {
            if size > 200 << 20 { return Err("a list that's far too long".into()) }
            let mut b = vec![0u8; (size - skip) as usize];
            f.seek(SeekFrom::Start(at + skip)).and_then(|_| f.read_exact(&mut b)).map_err(|e| e.to_string())?;
            if &kind == b"moov" { if tracks.is_empty() { (tracks, ids, usual) = moov(&b).ok_or("I can't read that MP4")? } } else { moof(&b, at, &mut tracks, &ids, &usual).ok_or("I can't read a piece of that MP4")? }
        }
        at += size;
    }
    tracks.retain(|t| !t.bits.is_empty());
    Ok(tracks)
}
/// What each bit is, if a piece doesn't say: how long, how big, and its flags.
type Usual = (u32, u32, u32);
fn moov(b: &[u8]) -> Option<(Vec<Track>, Vec<u32>, Vec<Usual>)> {
    let (mut l, mut ids, mut usual) = (vec![], vec![], vec![]);
    let whole = one(b, &[b"mvhd"]).and_then(|m| u32b(m, if m[0] == 1 { 20 } else { 12 })).unwrap_or(1000).max(1);
    for (_, t) in boxes(b).into_iter().filter(|x| x.0 == b"trak") {
        let (tk, md, st) = (one(t, &[b"tkhd"])?, one(t, &[b"mdia", b"mdhd"])?, one(t, &[b"mdia", b"minf", b"stbl"])?);
        let who = one(t, &[b"mdia", b"hdlr"])?.get(8..12)?;
        if who != b"vide" && who != b"soun" { continue }
        let (id, scale) = if tk.first()? == &1 { (u32b(tk, 20)?, 0) } else { (u32b(tk, 12)?, 0) };
        let _: u32 = scale;
        let scale = u32b(md, if md.first()? == &1 { 20 } else { 12 })?;
        let n = tk.len();
        let mut k = Track { picture: who == b"vide", scale, kind: one(st, &[b"stsd"])?.to_vec(), w: u32b(tk, n.checked_sub(8)?)? >> 16, h: u32b(tk, n - 4)? >> 16, ..Default::default() };
        // Where it starts inside of what's there, and how long nothing comes before.
        if let Some(e) = one(t, &[b"edts", b"elst"]) {
            let (v, step) = (e.first()? == &1, if e.first()? == &1 { 20 } else { 12 });
            for i in 0..u32b(e, 4)? as usize {
                let o = 8 + i * step;
                let (long, from) = if v { (u64b(e, o)?, u64b(e, o + 8)? as i64) } else { (u32b(e, o)? as u64, u32b(e, o + 4)? as i32 as i64) };
                if from < 0 { k.start += (long * scale as u64 / whole as u64) as i64 } else { k.skip = from; break }
            }
        }
        table(st, &mut k);
        let x = boxes(one(b, &[b"mvex"]).unwrap_or(&[])).into_iter().filter(|x| x.0 == b"trex").find(|x| u32b(x.1, 4) == Some(id)).map_or((0, 0, 0), |x| (u32b(x.1, 12).unwrap_or(0), u32b(x.1, 16).unwrap_or(0), u32b(x.1, 20).unwrap_or(0)));
        l.push(k); ids.push(id); usual.push(x);
    }
    Some((l, ids, usual))
}
/// The lists of an MP4 that's in one piece.
fn table(st: &[u8], k: &mut Track) -> Option<()> {
    let runs = |n: &[u8]| -> Vec<(u32, u32)> { one(st, &[n]).map_or(vec![], |b| (0..u32b(b, 4).unwrap_or(0) as usize).map_while(|i| Some((u32b(b, 8 + i * 8)?, u32b(b, 12 + i * 8)?))).collect()) };
    let sz = one(st, &[b"stsz"])?;
    let (same, n) = (u32b(sz, 4)?, u32b(sz, 8)? as usize);
    if n == 0 { return None }
    let places: Vec<u64> = match one(st, &[b"stco"]) { Some(b) => (0..u32b(b, 4)? as usize).map_while(|i| u32b(b, 8 + i * 4).map(|v| v as u64)).collect(), None => { let b = one(st, &[b"co64"])?; (0..u32b(b, 4)? as usize).map_while(|i| u64b(b, 8 + i * 8)).collect() } };
    let sc = one(st, &[b"stsc"])?;
    let per: Vec<(u32, u32)> = (0..u32b(sc, 4)? as usize).map_while(|i| Some((u32b(sc, 8 + i * 12)?, u32b(sc, 12 + i * 12)?))).collect();
    let keys: Option<std::collections::HashSet<u32>> = one(st, &[b"stss"]).map(|b| (0..u32b(b, 4).unwrap_or(0) as usize).map_while(|i| u32b(b, 8 + i * 4)).collect());
    let (mut long, mut late) = (runs(b"stts").into_iter().flat_map(|r| std::iter::repeat_n(r.1, r.0 as usize)), runs(b"ctts").into_iter().flat_map(|r| std::iter::repeat_n(r.1 as i32, r.0 as usize)));
    let (mut i, mut p) = (0, 0);
    for (c, at) in places.into_iter().enumerate() {
        while per.get(p + 1).is_some_and(|x| x.0 as usize <= c + 1) { p += 1 }
        let mut at = at;
        for _ in 0..per.get(p)?.1 {
            if i >= n { return Some(()) }
            let size = if same > 0 { same } else { u32b(sz, 12 + i * 4)? };
            i += 1;
            k.bits.push(Bit { at, size, long: long.next().unwrap_or(0), late: late.next().unwrap_or(0), key: keys.as_ref().is_none_or(|k| k.contains(&(i as u32))) });
            at += size as u64;
        }
    }
    Some(())
}
fn moof(b: &[u8], from: u64, tracks: &mut [Track], ids: &[u32], usual: &[Usual]) -> Option<()> {
    let mut end = from;
    for (_, t) in boxes(b).into_iter().filter(|x| x.0 == b"traf") {
        let h = one(t, &[b"tfhd"])?;
        let (fl, id) = (u32b(h, 0)? & 0xFF_FFFF, u32b(h, 4)?);
        let Some(n) = ids.iter().position(|i| *i == id) else { continue };
        let (k, mut us, mut o) = (&mut tracks[n], usual[n], 8);
        let mut base = if fl & 0x20000 != 0 { from } else { end };
        if fl & 1 != 0 { base = u64b(h, o)?; o += 8 }
        if fl & 2 != 0 { o += 4 }
        for (bit, v) in [(8, &mut us.0), (0x10, &mut us.1), (0x20, &mut us.2)] { if fl & bit != 0 { *v = u32b(h, o)?; o += 4 } }
        // Not every video starts at nothing.
        if k.bits.is_empty() { if let Some(d) = one(t, &[b"tfdt"]) { k.start += if d.first()? == &1 { u64b(d, 4)? as i64 } else { u32b(d, 4)? as i64 } } }
        let mut at = base;
        for (_, r) in boxes(t).into_iter().filter(|x| x.0 == b"trun") {
            let (fl, n) = (u32b(r, 0)?, u32b(r, 4)?);
            let mut o = 8;
            if fl & 1 != 0 { at = (base as i64 + u32b(r, o)? as i32 as i64) as u64; o += 4 }
            let first = if fl & 4 != 0 { o += 4; Some(u32b(r, o - 4)?) } else { None };
            for i in 0..n {
                let mut next = |on: u32, or: u32| if fl & on != 0 { o += 4; u32b(r, o - 4) } else { Some(or) };
                let (long, size, flags, late) = (next(0x100, us.0)?, next(0x200, us.1)?, next(0x400, us.2)?, next(0x800, 0)? as i32);
                let flags = if i == 0 { first.unwrap_or(flags) } else { flags };
                k.bits.push(Bit { at, size, long, late, key: flags & 0x10000 == 0 });
                at += size as u64;
            }
        }
        end = at;
    }
    Some(())
}

/* ---------- reading a stream ---------- */

/// Unpacks it into a file beside it, `raw`, and says what's where in there.
fn ts_in(f: &mut File, raw: &mut File, stop: &AtomicBool) -> Res<Vec<Track>> {
    let mut r = BufReader::with_capacity(1 << 20, f);
    let mut out = BufWriter::with_capacity(1 << 20, raw);
    let mut p = [0u8; 188];
    let (mut table, mut pids, mut at) = (None, [None::<u32>; 2], 0u64);
    // What has come of the picture and the sound that isn't whole yet.
    let mut have: [Vec<u8>; 2] = Default::default();
    let mut v = Pictures::default();
    let mut a = Sounds::default();
    let mut n = 0u32;
    loop {
        // Pieces stuck together can have something else between them, so it looks for the next one.
        match r.read_exact(&mut p[..1]) { Err(_) => break, Ok(()) if p[0] != 0x47 => { n += 1; if n > 1 << 20 { return Err("that isn't a stream".into()) } continue } _ => {} }
        if r.read_exact(&mut p[1..]).is_err() { break }
        if at & 0xFFF_FFFF == 0 && stop.load(SeqCst) { return Err("stopped".into()) }
        let (start, pid) = (p[1] & 0x40 != 0, (p[1] as u32 & 0x1F) << 8 | p[2] as u32);
        let skip = if p[3] & 0x20 != 0 { 5 + p[4] as usize } else { 4 };
        if p[3] & 0x10 == 0 || skip >= 188 { continue }
        let d = &p[skip..];
        if pid == 0 && start { let o = 1 + d[0] as usize; table = d.get(o + 8..).and_then(|e| e.chunks(4).find(|c| c.len() == 4 && (c[0] > 0 || c[1] > 0)).map(|c| (c[2] as u32 & 0x1F) << 8 | c[3] as u32)); continue }
        if Some(pid) == table && start {
            let o = 1 + d[0] as usize;
            let (Some(l), Some(i)) = (u16b(d, o + 1), u16b(d, o + 10)) else { continue };
            let (mut i, end) = (o + 12 + (i & 0xFFF) as usize, o + 3 + (l & 0xFFF) as usize);
            let mut new = [None; 2];
            while i + 9 <= end.min(d.len()) + 4 {
                let (Some(k), Some(id), Some(n)) = (d.get(i), u16b(d, i + 1), u16b(d, i + 3)) else { break };
                match k { 0x1B if new[0].is_none() => new[0] = Some(id & 0x1FFF), 0x0F if new[1].is_none() => new[1] = Some(id & 0x1FFF), _ => {} }
                i += 5 + (n & 0xFFF) as usize;
            }
            if new != [None; 2] { pids = new }
            continue;
        }
        let Some(w) = pids.iter().position(|x| *x == Some(pid)) else { continue };
        if start {
            let whole = std::mem::take(&mut have[w]);
            if w == 0 { v.take(&whole, &mut out, &mut at)? } else { a.take(&whole, &mut out, &mut at)? }
        }
        if start || !have[w].is_empty() { have[w].extend(d) }
    }
    v.take(&have[0], &mut out, &mut at)?;
    a.take(&have[1], &mut out, &mut at)?;
    out.flush().map_err(|e| e.to_string())?;
    let first = [v.first, a.first].into_iter().flatten().min().unwrap_or(0);
    Ok([v.done(first), a.done(first)].into_iter().flatten().collect())
}
/// When it's shown and when it's read, in 90000ths of a second, and what's in it.
fn pes(b: &[u8]) -> Option<(Option<i64>, Option<i64>, &[u8])> {
    if b.get(..3)? != [0, 0, 1] { return None }
    let t = |i: usize| -> Option<i64> { let c = b.get(i..i + 5)?; Some((c[0] as i64 >> 1 & 7) << 30 | (c[1] as i64) << 22 | (c[2] as i64 >> 1) << 15 | (c[3] as i64) << 7 | c[4] as i64 >> 1) };
    let fl = *b.get(7)?;
    let show = if fl & 0x80 != 0 { t(9) } else { None };
    Some((show, if fl & 0x40 != 0 { t(14) } else { show }, b.get(9 + *b.get(8)? as usize..)?))
}
/// The units in there, between their start marks.
fn units(b: &[u8]) -> Vec<&[u8]> {
    let mut marks = vec![];
    let mut i = 0;
    while i + 3 <= b.len() { if b[i + 2] > 1 { i += 3 } else if b[i..i + 3] == [0, 0, 1] { marks.push(i); i += 3 } else { i += 1 } }
    (0..marks.len()).map(|n| { let u = &b[marks[n] + 3..marks.get(n + 1).copied().unwrap_or(b.len())]; let end = u.iter().rposition(|v| *v != 0).map_or(0, |e| e + 1); &u[..end] }).filter(|u| !u.is_empty()).collect()
}
#[derive(Default)]
struct Pictures { first: Option<i64>, sps: Vec<u8>, pps: Vec<u8>, bits: Vec<(Bit, i64, i64)> }
impl Pictures {
    fn take(&mut self, b: &[u8], out: &mut impl Write, at: &mut u64) -> Res<()> {
        let Some((show, read, d)) = pes(b) else { return Ok(()) };
        let (mut size, mut key) = (0, false);
        for u in units(d) {
            match u[0] & 31 { 9 | 12 => continue, 7 if self.sps.is_empty() => self.sps = u.into(), 8 if self.pps.is_empty() => self.pps = u.into(), 5 => key = true, _ => {} }
            out.write_all(&(u.len() as u32).to_be_bytes()).and_then(|_| out.write_all(u)).map_err(|e| e.to_string())?;
            size += u.len() as u32 + 4;
        }
        if size == 0 { return Ok(()) }
        // It can only begin with a picture that needs no other.
        if !self.bits.is_empty() || key {
            let last = self.bits.last().map_or((0, 0), |l| (l.1, l.2));
            let (show, read) = (show.unwrap_or(last.0 + 3000), read.unwrap_or(last.1 + 3000));
            self.first.get_or_insert(show);
            self.bits.push((Bit { at: *at, size, key, ..Default::default() }, show, read));
        }
        *at += size as u64;
        Ok(())
    }
    fn done(self, zero: i64) -> Option<Track> {
        let (w, h) = sps(&self.sps)?;
        if self.pps.is_empty() || self.sps.len() < 4 { return None }
        let mut usual = 3000;
        let n = self.bits.len();
        let mut bits: Vec<Bit> = vec![];
        for i in 0..n {
            let (mut b, show, read) = self.bits[i];
            // Where two streams were stuck together the clock jumps.
            if let Some(d) = self.bits.get(i + 1).map(|x| x.2 - read).filter(|d| (1..90000 * 5).contains(d)) { usual = d }
            (b.long, b.late) = (usual as u32, (show - read).clamp(-900_000, 900_000) as i32);
            bits.push(b);
        }
        let skip = shown_first(&bits);
        let mut c = vec![1, self.sps[1], self.sps[2], self.sps[3], 0xFF, 0xE1];
        c.extend((self.sps.len() as u16).to_be_bytes()); c.extend(&self.sps); c.push(1); c.extend((self.pps.len() as u16).to_be_bytes()); c.extend(&self.pps);
        let mut e = vec![0u8; 6]; e.extend([0, 1]); e.extend([0; 16]); e.extend((w as u16).to_be_bytes()); e.extend((h as u16).to_be_bytes()); e.extend([0, 0x48, 0, 0, 0, 0x48, 0, 0, 0, 0, 0, 0, 0, 1]); e.extend([0; 32]); e.extend([0, 0x18, 0xFF, 0xFF]); e.extend(bx(b"avcC", &c));
        Some(Track { picture: true, scale: 90000, kind: [&[0, 0, 0, 0, 0, 0, 0, 1][..], &bx(b"avc1", &e)].concat(), w, h, skip, start: self.first? - zero, bits })
    }
}
/// When the first picture is shown, counted from when the first is read.
fn shown_first(b: &[Bit]) -> i64 { let mut t = 0; b.iter().take(40).map(|b| { let s = t + b.late as i64; t += b.long as i64; s }).min().unwrap_or(0) }
/// When the last picture is over. They aren't read in the order they're shown.
fn shown_last(b: &[Bit]) -> i64 { let (mut t, mut end) = (0i64, 0); for b in b { end = end.max(t + b.late as i64 + b.long as i64); t += b.long as i64 } end }
#[derive(Default)]
struct Sounds { first: Option<i64>, kind: Option<[u8; 2]>, rate: u32, many: u8, rest: Vec<u8>, bits: Vec<Bit> }
impl Sounds {
    fn take(&mut self, b: &[u8], out: &mut impl Write, at: &mut u64) -> Res<()> {
        let Some((show, _, d)) = pes(b) else { return Ok(()) };
        self.rest.extend(d);
        if self.first.is_none() { self.first = show }
        let mut b = &self.rest[..];
        while b.len() > 7 {
            if b[0] != 0xFF || b[1] & 0xF6 != 0xF0 { b = &b[1..]; continue }
            let (head, long) = (if b[1] & 1 == 1 { 7 } else { 9 }, (b[3] as usize & 3) << 11 | (b[4] as usize) << 3 | b[5] as usize >> 5);
            if long <= head { b = &b[1..]; continue }
            if long > b.len() { break }
            if self.kind.is_none() {
                let (o, r, c) = ((b[2] >> 6) + 1, b[2] >> 2 & 15, (b[2] & 1) << 2 | b[3] >> 6);
                (self.kind, self.many) = (Some([o << 3 | r >> 1, r << 7 | c << 3]), c);
                self.rate = *[96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350].get(r as usize).ok_or("a sound I don't know")?;
            }
            out.write_all(&b[head..long]).map_err(|e| e.to_string())?;
            self.bits.push(Bit { at: *at, size: (long - head) as u32, long: 1024, late: 0, key: true });
            *at += (long - head) as u64;
            b = &b[long..];
        }
        self.rest = b.to_vec();
        Ok(())
    }
    fn done(self, zero: i64) -> Option<Track> {
        let k = self.kind?;
        let mut d = vec![0, 0, 0, 0, 3, 25, 0, 1, 0, 4, 17, 0x40, 0x15, 0, 0, 0]; d.extend([0; 8]); d.extend([5, 2, k[0], k[1], 6, 1, 2]);
        let mut e = vec![0u8; 6]; e.extend([0, 1]); e.extend([0; 8]); e.extend([0, self.many.max(1), 0, 16, 0, 0, 0, 0]); e.extend((self.rate.min(65535) << 16).to_be_bytes()); e.extend(bx(b"esds", &d));
        Some(Track { scale: self.rate, kind: [&[0, 0, 0, 0, 0, 0, 0, 1][..], &bx(b"mp4a", &e)].concat(), start: (self.first.unwrap_or(zero) - zero) * self.rate as i64 / 90000, bits: self.bits, ..Default::default() })
    }
}
/// How wide and high the picture is. That's written in a tight way, bit by bit.
fn sps(b: &[u8]) -> Option<(u32, u32)> {
    // Without the bytes that are only there so that nothing looks like a start mark.
    let mut d: Vec<u8> = vec![];
    for (i, v) in b.iter().enumerate() { if !(*v == 3 && i > 1 && b[i - 1] == 0 && b[i - 2] == 0) { d.push(*v) } }
    let at = std::cell::Cell::new(32usize);
    let bit = || -> Option<u32> { let i = at.get(); at.set(i + 1); Some((d.get(i / 8)? >> (7 - i % 8) & 1) as u32) };
    let bits = |n: u32| -> Option<u32> { let mut v = 0; for _ in 0..n { v = v << 1 | bit()? } Some(v) };
    let ue = || -> Option<u32> { let mut n = 0; while bit()? == 0 { n += 1; if n > 31 { return None } } Some((1u32 << n) - 1 + bits(n)?) };
    let se = || ue().map(|v| if v & 1 == 1 { v.div_ceil(2) as i32 } else { -((v / 2) as i32) });
    ue()?;
    let mut chroma = 1;
    if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134].contains(d.get(1)?) {
        chroma = ue()?;
        if chroma == 3 { bit()?; }
        ue()?; ue()?; bit()?;
        if bit()? == 1 { for i in 0..if chroma == 3 { 12 } else { 8 } { if bit()? == 1 { let (mut last, mut next) = (8i32, 8i32); for _ in 0..if i < 6 { 16 } else { 64 } { if next != 0 { next = (last + se()? + 256) % 256 } if next != 0 { last = next } } } } }
    }
    ue()?;
    match ue()? { 0 => { ue()?; } 1 => { bit()?; se()?; se()?; for _ in 0..ue()?.min(255) { se()?; } } _ => {} }
    ue()?; bit()?;
    let (w, h, frame) = (ue()? + 1, ue()? + 1, bit()?);
    if frame == 0 { bit()?; }
    bit()?;
    let (cx, cy) = (if chroma == 1 || chroma == 2 { 2 } else { 1 }, if chroma == 1 { 2 } else { 1 } * (2 - frame));
    let c = if bit()? == 1 { [ue()?, ue()?, ue()?, ue()?] } else { [0; 4] };
    Some(((w * 16).checked_sub((c[0] + c[1]) * cx)?, (h * 16 * (2 - frame)).checked_sub((c[2] + c[3]) * cy)?)).filter(|s| s.0 > 0 && s.1 > 0 && s.0 < 20000 && s.1 < 20000)
}

/* ---------- writing ---------- */

fn bx(k: &[u8; 4], d: &[u8]) -> Vec<u8> { let mut v = ((d.len() + 8) as u32).to_be_bytes().to_vec(); v.extend(k); v.extend(d); v }
fn full(k: &[u8; 4], ver: u8, fl: u32, d: &[u8]) -> Vec<u8> { let mut v = (fl | (ver as u32) << 24).to_be_bytes().to_vec(); v.extend(d); bx(k, &v) }
fn b32(v: &[u32]) -> Vec<u8> { v.iter().flat_map(|v| v.to_be_bytes()).collect() }
/// The same ones after each other, counted.
fn runs(l: impl Iterator<Item = u32>) -> Vec<u8> { let mut r: Vec<(u32, u32)> = vec![]; for v in l { match r.last_mut() { Some(x) if x.1 == v => x.0 += 1, _ => r.push((1, v)) } } let mut o = b32(&[r.len() as u32]); r.iter().for_each(|x| o.extend(b32(&[x.0, x.1]))); o }
const MATRIX: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];

/// `chunks`: where each lies, counted from the start of what's in the file, and how many bits are in it.
fn trak(id: u32, t: &Track, chunks: &[(u64, u32)], from: u64) -> (Vec<u8>, u32) {
    let long: u64 = t.bits.iter().map(|b| b.long as u64).sum();
    let ms = |v: u64| (v * 1000 / t.scale.max(1) as u64) as u32;
    let (wait, seen) = (ms(t.start.max(0) as u64), ms(shown_last(&t.bits).max(long as i64 * !t.picture as i64).saturating_sub(t.skip).max(0) as u64) + 1);
    let mut tk = b32(&[0, 0, id, 0, wait + seen, 0, 0, 0, if t.picture { 0 } else { 0x100_0000 }]);
    tk.extend(b32(&MATRIX)); tk.extend(b32(&[t.w << 16, t.h << 16]));
    let mut el = vec![];
    if wait > 0 { el.extend(b32(&[wait, u32::MAX, 0x10000])) }
    el.extend(b32(&[seen, t.skip.max(0) as u32, 0x10000]));
    let el = [b32(&[el.len() as u32 / 12]), el].concat();
    let md = [b32(&[0, 0, t.scale]), long.min(u32::MAX as u64).to_be_bytes()[4..].to_vec(), vec![0x55, 0xC4, 0, 0]].concat();
    let hd = [b32(&[0]), if t.picture { b"vide".to_vec() } else { b"soun".to_vec() }, vec![0; 12], b"Chuckhole\0".to_vec()].concat();
    let mut st = bx(b"stsd", &t.kind);
    st.extend(full(b"stts", 0, 0, &runs(t.bits.iter().map(|b| b.long))));
    if t.bits.iter().any(|b| b.late != 0) { st.extend(full(b"ctts", 1, 0, &runs(t.bits.iter().map(|b| b.late as u32)))) }
    if t.bits.iter().any(|b| !b.key) { let k: Vec<u32> = t.bits.iter().zip(1..).filter(|b| b.0.key).map(|b| b.1).collect(); st.extend(full(b"stss", 0, 0, &[b32(&[k.len() as u32]), b32(&k)].concat())) }
    let mut sc: Vec<u32> = vec![];
    for (i, c) in chunks.iter().enumerate() { if i == 0 || chunks[i - 1].1 != c.1 { sc.extend([i as u32 + 1, c.1, 1]) } }
    st.extend(full(b"stsc", 0, 0, &[b32(&[sc.len() as u32 / 3]), b32(&sc)].concat()));
    st.extend(full(b"stsz", 0, 0, &[b32(&[0, t.bits.len() as u32]), t.bits.iter().flat_map(|b| b.size.to_be_bytes()).collect()].concat()));
    st.extend(full(b"co64", 0, 0, &[b32(&[chunks.len() as u32]), chunks.iter().flat_map(|c| (c.0 + from).to_be_bytes()).collect()].concat()));
    let head = if t.picture { full(b"vmhd", 0, 1, &[0; 8]) } else { full(b"smhd", 0, 0, &[0; 4]) };
    let di = bx(b"dinf", &full(b"dref", 0, 0, &[b32(&[1]), full(b"url ", 0, 1, &[])].concat()));
    let mi = bx(b"minf", &[head, di, bx(b"stbl", &st)].concat());
    let mdia = bx(b"mdia", &[full(b"mdhd", 0, 0, &md), full(b"hdlr", 0, 0, &hd), mi].concat());
    (bx(b"trak", &[full(b"tkhd", 0, 3, &tk), bx(b"edts", &full(b"elst", 0, 0, &el)), mdia].concat()), wait + seen)
}

fn read(p: &Path, stop: &AtomicBool) -> Res<(File, Vec<Track>)> {
    let mut f = File::open(p).map_err(|e| e.to_string())?;
    let mut b = [0u8; 12];
    let n = f.read(&mut b).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    // By what's in it, and not by its name: sites call both of them .mp4.
    if n == 12 && [b"ftyp", b"styp", b"moov", b"sidx", b"free"].iter().any(|k| &b[4..8] == *k) { let t = mp4_in(&mut f)?; return Ok((f, t)) }
    let raw = p.with_extension("raw");
    let mut o = File::options().create(true).truncate(true).read(true).write(true).open(raw).map_err(|e| e.to_string())?;
    let t = ts_in(&mut f, &mut o, stop)?;
    Ok((o, t))
}
/// The picture of the first and the sound of the second, or both of the first if there's no second.
pub fn mp4(picture: &Path, sound: Option<&Path>, to: &Path, stop: &AtomicBool) -> Res<()> {
    let (f, all) = read(picture, stop)?;
    let (mut files, mut tracks) = (vec![f], vec![]);
    let (mut pics, mut snds): (Vec<_>, Vec<_>) = all.into_iter().partition(|t| t.picture);
    if !pics.is_empty() { tracks.push((0, pics.swap_remove(0))) }
    if let Some(s) = sound {
        let (f, all) = read(s, stop)?;
        files.push(f);
        tracks.push((1, all.into_iter().find(|t| !t.picture).ok_or("no sound in it")?));
    } else if !snds.is_empty() { tracks.push((0, snds.swap_remove(0))) }
    if tracks.is_empty() || sound.is_some() && tracks.len() < 2 { return Err("nothing in it that I know".into()) }
    // Live ones that were cut out of the middle: what's before the first of them is left out for both.
    let first = tracks.iter().map(|t| t.1.start * 1000 / t.1.scale.max(1) as i64).min().unwrap_or(0);
    for (_, t) in &mut tracks { t.start = (t.start - first * t.scale as i64 / 1000).max(0) }

    // Half a second of the one, then of the other, so that a player finds both without going back and forth.
    let mut plan: Vec<(usize, usize, usize)> = vec![];
    let mut chunks: Vec<Vec<(u64, u32)>> = vec![vec![]; tracks.len()];
    let (mut next, mut time, mut at) = (vec![0usize; tracks.len()], vec![0u64; tracks.len()], 0u64);
    while let Some(i) = (0..tracks.len()).filter(|i| next[*i] < tracks[*i].1.bits.len()).min_by_key(|i| time[*i] * 1000 / tracks[*i].1.scale.max(1) as u64) {
        let (t, from) = (&tracks[i].1, next[i]);
        let (mut n, mut size, until) = (from, 0u64, time[i] + t.scale as u64 / 2);
        while n < t.bits.len() && (n == from || time[i] < until) { size += t.bits[n].size as u64; time[i] += t.bits[n].long as u64; n += 1 }
        chunks[i].push((at, (n - from) as u32));
        plan.push((i, from, n));
        (next[i], at) = (n, at + size);
    }
    let ftyp = bx(b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41");
    let list = |from: u64| {
        let all: Vec<(Vec<u8>, u32)> = tracks.iter().enumerate().map(|(i, t)| trak(i as u32 + 1, &t.1, &chunks[i], from)).collect();
        let mut mv = b32(&[0, 0, 1000, all.iter().map(|t| t.1).max().unwrap_or(0), 0x10000]);
        mv.extend([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]); mv.extend(b32(&MATRIX)); mv.extend([0; 24]); mv.extend(b32(&[tracks.len() as u32 + 1]));
        bx(b"moov", &[full(b"mvhd", 0, 0, &mv), all.into_iter().flat_map(|t| t.0).collect()].concat())
    };
    // The list comes first, and how long it is doesn't depend on what's written in it.
    let from = (ftyp.len() + list(0).len() + 16) as u64;
    let mut o = BufWriter::with_capacity(1 << 20, File::create(to).map_err(|e| e.to_string())?);
    let bad = |e: std::io::Error| if e.raw_os_error() == Some(112) { "The disk is full".to_string() } else { e.to_string() };
    o.write_all(&ftyp).and_then(|_| o.write_all(&list(from))).and_then(|_| o.write_all(&[0, 0, 0, 1, b'm', b'd', b'a', b't'])).and_then(|_| o.write_all(&(at + 16).to_be_bytes())).map_err(bad)?;
    let mut b = vec![];
    for (i, a, z) in plan {
        if stop.load(SeqCst) { return Err("stopped".into()) }
        let (f, t) = (&mut files[tracks[i].0], &tracks[i].1);
        // Neighbours are read at once.
        let mut n = a;
        while n < z {
            let (start, mut size, mut m) = (t.bits[n].at, 0u64, n);
            while m < z && t.bits[m].at == start + size { size += t.bits[m].size as u64; m += 1 }
            b.resize(size as usize, 0);
            f.seek(SeekFrom::Start(start)).and_then(|_| f.read_exact(&mut b)).and_then(|_| o.write_all(&b)).map_err(bad)?;
            n = m.max(n + 1);
        }
    }
    o.flush().map_err(bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn units_are_found() {
        assert_eq!(units(&[0, 0, 0, 1, 9, 16, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x65, 7]), vec![&[9u8, 16][..], &[0x67, 1, 2], &[0x65, 7]]);
        assert!(units(&[]).is_empty() && units(&[0, 0, 1]).is_empty() && units(&[5; 9]).is_empty());
    }
    #[test]
    fn rubbish_does_no_harm() {
        let d = std::env::temp_dir().join(format!("grab-join-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut v = 9u32;
        let mut noise = |n: usize| -> Vec<u8> { (0..n).map(|_| { v = v.wrapping_mul(1664525).wrapping_add(1013904223); (v >> 24) as u8 }).collect() };
        for i in 0..60 {
            let mut b = noise(4000);
            match i % 4 { 0 => b[4..8].copy_from_slice(b"ftyp"), 1 => { b = [bx(b"ftyp", &[0; 8]), bx(b"moov", &b)].concat() } 2 => b.iter_mut().step_by(188).for_each(|x| *x = 0x47), _ => b = [bx(b"ftyp", &[0; 8]), bx(b"moov", &[bx(b"mvhd", &b[..60]), bx(b"trak", &[bx(b"tkhd", &b[..84]), bx(b"mdia", &b[84..900])].concat())].concat())].concat() }
            std::fs::write(d.join("x"), b).unwrap();
            assert!(mp4(&d.join("x"), None, &d.join("y"), &AtomicBool::new(false)).is_err());
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn the_same_are_counted() { assert_eq!(runs([5, 5, 5, 7].into_iter()), b32(&[2, 3, 5, 1, 7])); }
}
