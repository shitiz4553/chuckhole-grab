//! Gets a video from its site, with yt-dlp. That's a free program with a page on GitHub, and this app gets it from there the first
//! time, checks that it's the right file, and keeps it new: sites change, and an old one stops working.
//! It picks what every PC can play, so that nothing has to be packed again: H.264 up to 1080p, with AAC.
use super::{join, keep, links, song};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;

const FROM: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
/// The small engine that YouTube sometimes asks for. Always this one version, so its sum is known.
const ENGINE: (&str, &str) = ("https://github.com/quickjs-ng/quickjs/releases/download/v0.19.0/qjs-windows-x86_64.exe", "b1315b129faab4fd7fa466946289f33446917476e86cbb5ad523124318e6628c");
const HIDDEN: u32 = 0x0800_0000;
pub const STOPPED: &str = "stopped";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Want { Mp4, Mp3, Send }
#[derive(Clone, PartialEq, Debug)]
pub enum Now { Tool(f32), Looking, Loading(f32), Packing(f32), Done(PathBuf), Failed(String) }
type Res<T> = Result<T, String>;

/* ---------- running things ---------- */

/// Ends with everything it started, also if this app is closed or crashes.
struct Leash(HANDLE);
impl Leash {
    fn on(c: &std::process::Child) -> Option<Leash> {
        unsafe {
            let j = CreateJobObjectW(None, None).ok()?;
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PRIORITY_CLASS;
            i.BasicLimitInformation.PriorityClass = 0x4000; // below normal: what you're doing comes first
            let _ = SetInformationJobObject(j, JobObjectExtendedLimitInformation, &i as *const _ as _, std::mem::size_of_val(&i) as u32);
            let _ = AssignProcessToJobObject(j, HANDLE(c.as_raw_handle()));
            Some(Leash(j))
        }
    }
}
impl Drop for Leash { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

/// Runs it to the end without a window. `line` gets what it says while it's running.
pub fn run(c: &mut Command, stop: &AtomicBool, longest: Duration, line: &dyn Fn(&str)) -> Res<(bool, String, String)> {
    let mut k = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(HIDDEN).spawn().map_err(|e| format!("Couldn't start it: {e}"))?;
    let leash = Leash::on(&k);
    let (out, mut err) = (k.stdout.take().unwrap(), k.stderr.take().unwrap());
    let errs = std::thread::spawn(move || { let mut b = vec![]; let _ = err.read_to_end(&mut b); String::from_utf8_lossy(&b).into_owned() });
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || { let mut r = BufReader::new(out); let mut b = vec![]; while r.read_until(b'\n', &mut b).is_ok_and(|n| n > 0) { if tx.send(String::from_utf8_lossy(&b).trim_end().to_string()).is_err() { break } b.clear() } });
    let (from, mut all) = (Instant::now(), String::new());
    loop {
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok(l) => { line(&l); all += &l; all.push('\n') }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
        if stop.load(SeqCst) || from.elapsed() > longest {
            let _ = k.kill();
            drop(leash);
            let _ = k.wait();
            return Err(if stop.load(SeqCst) { STOPPED.into() } else { "It took too long".into() });
        }
    }
    let ok = k.wait().is_ok_and(|s| s.success());
    drop(leash);
    Ok((ok, all, errs.join().unwrap_or_default()))
}
pub fn system(name: &str) -> PathBuf { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join(name) }

/* ---------- the tool ---------- */

fn tool() -> PathBuf { keep::home().join("tool") }
fn program() -> PathBuf { tool().join("yt-dlp.exe") }
pub fn sum(p: &Path) -> Option<String> {
    let (mut f, mut h, mut b) = (std::fs::File::open(p).ok()?, Sha256::new(), vec![0u8; 1 << 16]);
    loop { let n = f.read(&mut b).ok()?; if n == 0 { break } h.update(&b[..n]) }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn load(from: &str, to: &Path, stop: &AtomicBool, big: u64, tick: &dyn Fn(f32)) -> Res<()> {
    let _ = std::fs::remove_file(to);
    let done = AtomicBool::new(false);
    let r = std::thread::scope(|s| {
        let h = s.spawn(|| { let r = run(Command::new(system("curl.exe")).args(["-fsSL", "--proto", "=https", "--retry", "3", "--retry-all-errors", "--connect-timeout", "15", "-A", "Mozilla/5.0", "-o"]).arg(to).arg(from), stop, Duration::from_secs(900), &|_| {}); done.store(true, SeqCst); r });
        while !done.load(SeqCst) { std::thread::sleep(Duration::from_millis(120)); if big > 0 { tick((std::fs::metadata(to).map_or(0, |m| m.len()) as f32 / big as f32).min(0.99)) } }
        h.join().unwrap_or(Err("It stopped".into()))
    })?;
    if r.0 { Ok(()) } else { keep::log(&format!("couldn't get {from}: {}", r.2.trim())); Err("Is the internet working? I couldn't get my tool".into()) }
}
static GETTING: Mutex<()> = Mutex::new(());
/// Gets the newest one, if it isn't here already.
fn renew(stop: &AtomicBool, tick: &dyn Fn(f32)) -> Res<bool> {
    let _one = GETTING.lock().unwrap_or_else(|e| e.into_inner());
    let (h, new) = (keep::home(), keep::home().join("tool.new"));
    let _ = std::fs::remove_dir_all(&new);
    std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    load(&format!("{FROM}SHA2-256SUMS"), &new.join("sums"), stop, 0, tick)?;
    let sums = std::fs::read_to_string(new.join("sums")).unwrap_or_default();
    let want = sums.lines().find_map(|l| l.split_once(' ').filter(|v| v.1.trim_start_matches([' ', '*']) == "yt-dlp_win.zip").map(|v| v.0.to_lowercase())).ok_or("I couldn't check my tool")?;
    let mark = h.join("tool.sum");
    if program().is_file() && std::fs::read_to_string(&mark).is_ok_and(|s| s == want) { let _ = std::fs::write(&mark, &want); let _ = std::fs::remove_dir_all(&new); return Ok(false) }
    let zip = new.join("tool.zip");
    load(&format!("{FROM}yt-dlp_win.zip"), &zip, stop, 24_000_000, tick)?;
    if sum(&zip).as_deref() != Some(&want) { let _ = std::fs::remove_dir_all(&new); return Err("My tool wasn't the file it should be, so I threw it away".into()) }
    let into = new.join("in");
    std::fs::create_dir_all(&into).map_err(|e| e.to_string())?;
    if !run(Command::new(system("tar.exe")).arg("-xf").arg(&zip).arg("-C").arg(&into), stop, Duration::from_secs(120), &|_| {})?.0 || !into.join("yt-dlp.exe").is_file() { return Err("I couldn't unpack my tool".into()) }
    let _ = std::fs::remove_dir_all(tool());
    std::fs::rename(&into, tool()).map_err(|e| format!("I couldn't put my tool in its place: {e}"))?;
    let _ = std::fs::write(&mark, &want);
    let _ = std::fs::remove_dir_all(&new);
    Ok(true)
}
fn engine(stop: &AtomicBool) -> Res<PathBuf> {
    let _one = GETTING.lock().unwrap_or_else(|e| e.into_inner());
    let p = keep::home().join("qjs.exe");
    if p.is_file() && sum(&p).as_deref() == Some(ENGINE.1) { return Ok(p) }
    let part = keep::home().join("qjs.part");
    load(ENGINE.0, &part, stop, 0, &|_| {})?;
    if sum(&part).as_deref() != Some(ENGINE.1) { let _ = std::fs::remove_file(&part); return Err("The engine wasn't the file it should be".into()) }
    std::fs::rename(&part, &p).map_err(|e| e.to_string())?;
    Ok(p)
}
/// Older than a few days? Then it looks for a new one, when nothing else is going on.
fn old() -> bool { std::fs::metadata(keep::home().join("tool.sum")).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_none_or(|d| d.as_secs() > 4 * 86400) }
/// Its settings, whatever else is on this PC: nobody's own ones, and never your cookies.
fn ask() -> Command {
    let mut c = Command::new(program());
    c.args(["--ignore-config", "--no-playlist", "--no-warnings", "--no-plugin-dirs", "--no-mtime", "--socket-timeout", "15", "--retries", "3", "--encoding", "utf-8"]);
    c.arg("--cache-dir").arg(keep::home().join("cache")).arg("--ffmpeg-location").arg(keep::home().join("none"));
    c
}

/* ---------- what there is ---------- */

type Slot = Arc<(Mutex<Option<Res<Value>>>, Condvar)>;
static KNOWN: Mutex<Option<HashMap<String, (Instant, Slot)>>> = Mutex::new(None);
/// Asks a site about a video, once, for whoever wants to know. Going to the monster already starts it, and the click then finds it ready.
fn slot(url: &str) -> Slot {
    let mut k = KNOWN.lock().unwrap();
    let m = k.get_or_insert_with(HashMap::new);
    m.retain(|_, v| v.0.elapsed() < Duration::from_secs(600) && !matches!(v.1 .0.try_lock().as_deref(), Ok(Some(Err(_)))));
    if let Some(s) = m.get(url) { return s.1.clone() }
    let s: Slot = Default::default();
    m.insert(url.into(), (Instant::now(), s.clone()));
    let (u, t) = (url.to_string(), s.clone());
    std::thread::spawn(move || { let r = about(&u); *t.0.lock().unwrap() = Some(r); t.1.notify_all(); });
    s
}
pub fn ready(url: &str) { if program().is_file() && !super::eyes::driven() { slot(url); } }
fn forget(url: &str) { if let Some(m) = KNOWN.lock().unwrap().as_mut() { m.remove(url); } }

fn about(url: &str) -> Res<Value> {
    let stop = AtomicBool::new(false);
    let mut first = String::new();
    for go in if cfg!(debug_assertions) && std::env::var_os("GRAB_ENGINE").is_some() { 1..2 } else { 0..2 } {
        let mut c = ask();
        if go == 1 {
            // Without the engine YouTube gave nothing, this time.
            if !url.contains("youtube.com/") { break }
            c.arg("--js-runtimes").arg(format!("quickjs:{}", engine(&stop)?.display()));
        } else { c.arg("--no-js-runtimes"); }
        let (_, out, err) = run(c.args(["-J", "--", url]), &stop, Duration::from_secs(75), &|_| {})?;
        if let Some(v) = out.lines().find(|l| l.starts_with('{')).and_then(|l| serde_json::from_str::<Value>(l).ok()) {
            if let Some(v) = single(v) { if v["is_live"] == true { return Err("That's live. I can only grab it once it's over".into()) } if pick(&v, false).is_some() || go == 1 { return Ok(v) } }
        }
        if first.is_empty() { first = err }
    }
    keep::log(&format!("{url}: {}", first.trim()));
    Err(plain(&first))
}
/// One video out of an answer. A page with more of them gives its longest.
fn single(v: Value) -> Option<Value> {
    match v["entries"].as_array() {
        Some(l) => l.iter().filter(|e| e["formats"].is_array() || e["url"].is_string()).max_by_key(|e| (e["duration"].as_f64().unwrap_or(0.0) * 10.0) as i64).cloned(),
        None => (v["formats"].is_array() || v["url"].is_string()).then_some(v),
    }
}
/// What went wrong, in words for people.
fn plain(e: &str) -> String {
    let l = e.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| l.contains(w));
    if has(&["drm"]) { "That one is locked, nobody can grab it" }
    else if has(&["not a bot", "429", "too many"]) { "The site thinks I'm a robot. Try again later" }
    else if has(&["private", "log in", "login", "logged-in", "sign in", "cookies", "registered users", "empty media response", "age-restricted", "your age"]) && !has(&["unsupported url", "no video"]) { "Only for people who are signed in, so I can't get it" }
    else if has(&["getaddrinfo", "timed out", "unable to connect", "failed to resolve", "network"]) { "The internet or the site doesn't answer" }
    else if has(&["not available", "unavailable", "removed", "404", "country"]) { "The site doesn't give it away here" }
    else if has(&["unsupported url", "no video", "no formats"]) { "I couldn't find a video there" }
    else { "That didn't work. Sites change, so try again tomorrow" }.into()
}

/// What to load: the picture, or everything in one, and the sound if it's apart.
#[derive(Debug, PartialEq, Clone)]
pub struct Pick { pub main: String, pub sound: Option<String>, pub stream: bool, pub end: String }
pub fn pick(v: &Value, only_sound: bool) -> Option<Pick> {
    let empty = vec![];
    let all = v["formats"].as_array().unwrap_or(&empty);
    let s = |f: &Value, k: &str| f[k].as_str().unwrap_or("").to_string();
    let n = |f: &Value, k: &str| f[k].as_f64().unwrap_or(0.0);
    let usable = |f: &&Value| { let p = s(f, "protocol"); (p.starts_with("http") || p.starts_with("m3u8")) && f["has_drm"] != true && !["mhtml", "none"].contains(&s(f, "ext").as_str()) && !s(f, "format_id").is_empty() };
    let stream = |f: &Value| s(f, "protocol").starts_with("m3u8");
    #[cfg(debug_assertions)]
    let usable = |f: &&Value| usable(f) && (std::env::var_os("GRAB_STREAMS").is_none() || stream(f));
    let (no_pic, no_snd) = (|f: &Value| f["vcodec"] == "none", |f: &Value| f["acodec"] == "none");
    let old_ok = |f: &Value| { let c = s(f, "vcodec"); c.is_empty() || c.starts_with("avc") || c.starts_with("h264") };
    let snd_ok = |f: &Value| { let c = s(f, "acodec"); c.starts_with("mp4a") || c.starts_with("aac") || c.is_empty() && ["m4a", "mp4"].contains(&s(f, "ext").as_str()) };
    // The one people know as 1080p is 1080 at its shorter side, also when it stands.
    let short = |f: &Value| { let (w, h) = (n(f, "width"), n(f, "height")); if w > 0.0 && h > 0.0 { w.min(h) } else { w.max(h) } };
    let named = |f: &Value| match s(f, "format_id").as_str() { "hd" => 720.0, "sd" => 360.0, _ => 0.0 };
    let one = |f: &Value, sound: Option<String>| Pick { main: s(f, "format_id"), sound, stream: stream(f), end: s(f, "ext") };
    let quiet = |f: &&Value| !s(f, "format_id").contains("drc") && !s(f, "format_note").to_lowercase().contains("dubbed");
    let sound = all.iter().filter(usable).filter(|f| no_pic(f) && !no_snd(f) && snd_ok(f)).filter(quiet).max_by_key(|f| (!s(f, "acodec").is_empty(), n(f, "language_preference") as i64, !stream(f), !s(f, "acodec").starts_with("mp4a.40.5"), -(n(f, "audio_channels").max(2.0) as i64), n(f, "abr") as i64));
    if only_sound {
        if let Some(f) = sound { return Some(one(f, None)) }
        // The smallest with sound in it is enough.
        let any = all.iter().filter(usable).filter(|f| !no_pic(f) && !no_snd(f) && old_ok(f)).min_by_key(|f| (stream(f), short(f).max(named(f)) as i64));
        return any.map(|f| one(f, None)).or_else(|| all.iter().filter(usable).filter(|f| !no_snd(f)).last().map(|f| one(f, None))).or_else(|| direct(v));
    }
    let good = |f: &&Value| !no_pic(f) && old_ok(f) && short(f) <= 1080.0 && ["mp4", "mov", "m4v"].contains(&s(f, "ext").as_str());
    let together = all.iter().filter(usable).filter(good).filter(|f| !no_snd(f)).max_by_key(|f| (short(f).max(named(f)) as i64, !stream(f), n(f, "tbr") as i64));
    let apart = all.iter().filter(usable).filter(good).filter(|f| no_snd(f)).max_by_key(|f| (short(f) as i64, !stream(f), n(f, "fps") as i64, n(f, "tbr") as i64));
    match (together, apart, sound) {
        (Some(t), Some(a), Some(s2)) if short(a) > short(t).max(named(t)) => Some(one(a, Some(s(s2, "format_id")))),
        (Some(t), ..) => Some(one(t, None)),
        (None, Some(a), Some(s2)) => Some(one(a, Some(s(s2, "format_id")))),
        (None, Some(a), None) if !all.iter().any(|f| !no_snd(f)) => Some(one(a, None)),
        // Something else that has both in it, rather than nothing.
        _ => all.iter().filter(usable).filter(|f| !no_pic(f) && !no_snd(f)).max_by_key(|f| (s(f, "ext") == "mp4", short(f) <= 1080.0, short(f) as i64)).map(|f| one(f, None)).or_else(|| direct(v)),
    }
}
/// Only an address, and nothing about what's in it.
fn direct(v: &Value) -> Option<Pick> { (!v["formats"].as_array().is_some_and(|f| !f.is_empty()) && v["url"].is_string()).then(|| Pick { main: v["format_id"].as_str().unwrap_or("0").into(), sound: None, stream: v["protocol"].as_str().is_some_and(|p| p.starts_with("m3u8")), end: v["ext"].as_str().unwrap_or("mp4").into() }) }

/* ---------- getting it ---------- */

/// A name for the file: what the video is called, without what Windows doesn't allow in names.
pub fn name(v: &Value) -> String {
    let t = v["title"].as_str().unwrap_or("");
    let t: String = t.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let mut o = String::new();
    for w in t.split_whitespace().filter(|w| !w.starts_with('#') || w.len() < 2) { if o.chars().count() + w.chars().count() > 80 { if o.is_empty() { o = w.chars().take(80).collect() } break } if !o.is_empty() { o.push(' ') } o += w }
    let o = o.trim_matches(['.', ' ']).to_string();
    let base = o.split('.').next().unwrap_or("").to_uppercase();
    if o.is_empty() { "Video".into() } else if ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) { format!("Video {o}") } else { o }
}
/// Puts it in the folder under a name that nothing has yet.
fn settle(from: &Path, name: &str, end: &str) -> Res<PathBuf> {
    let d = keep::downloads();
    let to = (1..1000).map(|i| d.join(if i == 1 { format!("{name}.{end}") } else { format!("{name} ({i}).{end}") })).find(|p| !p.exists()).ok_or("There are too many with that name")?;
    // Another disk can't just take it over.
    std::fs::rename(from, &to).or_else(|_| std::fs::copy(from, &to).map(|_| ())).map_err(|e| if e.raw_os_error() == Some(112) { "The disk is full".to_string() } else { format!("I couldn't save it: {e}") })?;
    Ok(to)
}
struct Room(PathBuf);
impl Drop for Room { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
static NEXT: AtomicU64 = AtomicU64::new(1);
/// What an earlier start left behind when it was cut off.
pub fn sweep() { let _ = std::fs::remove_dir_all(keep::home().join("part")); }

/// The whole way. `tell` hears how far it is, and the title as soon as it's known.
pub fn grab(url: &str, want: Want, stop: &AtomicBool, tell: &dyn Fn(Now, Option<String>)) {
    let r = go(url, want, stop, tell);
    if old() && r.is_ok() { std::thread::spawn(|| { let _ = renew(&AtomicBool::new(false), &|_| {}); }); }
    match r { Ok(p) => tell(Now::Done(p), None), Err(e) => { if e != STOPPED { keep::log(&format!("{url}: {e}")) } tell(Now::Failed(e), None) } }
}
fn go(url: &str, want: Want, stop: &AtomicBool, tell: &dyn Fn(Now, Option<String>)) -> Res<PathBuf> {
    if links::site(url).is_none() || url.contains(['\n', '\r', '"']) { return Err("That isn't an address of a page".into()) }
    if !program().is_file() { tell(Now::Tool(0.0), None); renew(stop, &|f| tell(Now::Tool(f), None))?; }
    let mut said = String::new();
    for go in 0..2 {
        tell(Now::Looking, None);
        let s = slot(url);
        let v = { let mut g = s.0.lock().unwrap(); loop { if let Some(v) = &*g { break v.clone() } if stop.load(SeqCst) { return Err(STOPPED.into()) } g = s.1.wait_timeout(g, Duration::from_millis(100)).unwrap().0 } };
        let r = v.and_then(|v| get(&v, want, stop, tell));
        match r {
            Err(e) if e != STOPPED && go == 0 => {
                // The answer may be too old by now, or the tool itself.
                forget(url);
                said = e;
                if !(said.starts_with("That didn't") || said.starts_with("The site doesn't give") || said.starts_with("I couldn't find")) { return Err(said) }
                if old() { let _ = renew(stop, &|_| {}); }
            }
            r => return r,
        }
    }
    Err(said)
}
fn get(v: &Value, want: Want, stop: &AtomicBool, tell: &dyn Fn(Now, Option<String>)) -> Res<PathBuf> {
    let name = name(v);
    tell(Now::Loading(0.0), Some(name.clone()));
    let p = pick(v, want == Want::Mp3).ok_or("I couldn't find a video there")?;
    let room = Room(keep::home().join("part").join(format!("{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst))));
    let _ = std::fs::remove_dir_all(&room.0);
    std::fs::create_dir_all(&room.0).map_err(|e| e.to_string())?;
    let info = room.0.join("info.json");
    std::fs::write(&info, v.to_string()).map_err(|e| e.to_string())?;
    let ids: Vec<&String> = std::iter::once(&p.main).chain(&p.sound).collect();
    // How much of the whole each of them is.
    let weigh = |id: &str| v["formats"].as_array().and_then(|l| l.iter().find(|f| f["format_id"] == id)).and_then(|f| f["filesize"].as_f64().or(f["filesize_approx"].as_f64()).or(f["tbr"].as_f64())).unwrap_or(1.0).max(1.0);
    let whole: f64 = ids.iter().map(|i| weigh(i)).sum();
    // Picture and sound come at the same time.
    let got: Vec<PathBuf> = (0..ids.len()).map(|i| room.0.join(format!("{i}.{}", if p.stream && i == 0 { "ts" } else if i == 0 { &p.end } else { "m4a" }))).collect();
    let far: Vec<AtomicU64> = ids.iter().map(|_| AtomicU64::new(0)).collect();
    // If one fails the other doesn't have to go on.
    let halt = AtomicBool::new(false);
    std::thread::scope(|s| {
        let all: Vec<_> = ids.iter().enumerate().map(|(i, id)| {
            let (f, far, halt, info) = (&got[i], &far[i], &halt, &info);
            s.spawn(move || {
                let mut c = ask();
                c.args(["--no-js-runtimes", "--newline", "--fixup", "never", "--concurrent-fragments", "4", "--http-chunk-size", "10M", "--progress-template", "download:P %(progress._percent_str)s", "-f", id, "-o"]).arg(f).arg("--load-info-json").arg(info);
                let r = run(&mut c, halt, Duration::from_secs(4 * 3600), &|l| if let Some(n) = l.strip_prefix("P ").and_then(|n| n.trim().trim_end_matches('%').parse::<f64>().ok()) { far.store((n * 1000.0) as u64, SeqCst) });
                let r = r.and_then(|(ok, _, err)| if ok && std::fs::metadata(f).map_or(0, |m| m.len()) > 0 { Ok(()) } else { keep::log(&format!("format {id}: {}", err.trim())); Err(if err.contains("No space left") { "The disk is full".to_string() } else { "That didn't work. Sites change, so try again tomorrow".into() }) });
                if r.is_err() { halt.store(true, SeqCst) }
                r
            })
        }).collect();
        let mut said = 0.0;
        while !all.iter().all(|h| h.is_finished()) {
            std::thread::sleep(Duration::from_millis(100));
            if stop.load(SeqCst) { halt.store(true, SeqCst) }
            let f = ids.iter().zip(&far).map(|(i, f)| weigh(i) / whole * f.load(SeqCst) as f64 / 100_000.0).sum::<f64>() as f32;
            if f - said > 0.004 { said = f; tell(Now::Loading(f.min(1.0)), None) }
        }
        let r: Vec<Res<()>> = all.into_iter().map(|h| h.join().unwrap_or(Err("It stopped".into()))).collect();
        if stop.load(SeqCst) { return Err(STOPPED.to_string()) }
        // The real reason, and not that the other one was told to stop.
        r.iter().filter_map(|r| r.as_ref().err()).find(|e| *e != STOPPED).map_or(Ok(()), |e| Err(e.clone()))
    })?;
    tell(Now::Packing(0.0), None);
    if want == Want::Mp3 {
        let to = room.0.join("out.mp3");
        let mut from = got[0].clone();
        if p.stream { let m = room.0.join("whole.mp4"); if join::mp4(&from, None, &m, stop).is_ok() { from = m } }
        song::mp3(&from, &to, stop, &|f| tell(Now::Packing(f), None))?;
        return settle(&to, &name, "mp3");
    }
    if got.len() == 1 && !p.stream { return settle(&got[0], &name, if ["mp4", "webm", "mkv", "mov", "m4v", "flv", "avi", "3gp"].contains(&p.end.as_str()) { &p.end } else { "mp4" }) }
    let to = room.0.join("out.mp4");
    join::mp4(&got[0], got.get(1).map(PathBuf::as_path), &to, stop).map_err(|e| { keep::log(&e); if stop.load(SeqCst) { STOPPED.to_string() } else { "I couldn't put picture and sound together".into() } })?;
    settle(&to, &name, "mp4")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(t: &str) -> Value { serde_json::from_str(t).unwrap() }
    #[test]
    fn it_picks_what_every_pc_plays() {
        // YouTube: apart, up to 1080, not the newer kinds.
        let y = f(r#"{"formats":[{"format_id":"sb0","ext":"mhtml","protocol":"mhtml"},{"format_id":"140-drc","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a.40.2","abr":129},{"format_id":"139","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a.40.5","abr":48},{"format_id":"140","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a.40.2","abr":129},{"format_id":"258","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a.40.2","abr":387,"audio_channels":6},{"format_id":"773","ext":"m4a","protocol":"https","vcodec":"none","abr":336},{"format_id":"251","ext":"webm","protocol":"https","vcodec":"none","acodec":"opus","abr":130},{"format_id":"18","ext":"mp4","protocol":"https","vcodec":"avc1.42001E","acodec":"mp4a.40.2","width":640,"height":360},{"format_id":"312","ext":"mp4","protocol":"m3u8_native","vcodec":"avc1.64002A","acodec":"none","width":1920,"height":1080,"tbr":9000},{"format_id":"299","ext":"mp4","protocol":"https","vcodec":"avc1.64002A","acodec":"none","width":1920,"height":1080,"tbr":3500},{"format_id":"401","ext":"mp4","protocol":"https","vcodec":"av01.0.13M.08","acodec":"none","width":3840,"height":2160}]}"#);
        assert_eq!(pick(&y, false), Some(Pick { main: "299".into(), sound: Some("140".into()), stream: false, end: "mp4".into() }));
        assert_eq!(pick(&y, true).unwrap().main, "140");
        // Pinterest: standing, and one that's whole already.
        let p = f(r#"{"formats":[{"format_id":"V_HLSV4","ext":"mp4","protocol":"m3u8_native","vcodec":"avc1.64001f","acodec":"mp4a.40.2","width":720,"height":1280},{"format_id":"V_720P","ext":"mp4","protocol":"https","width":1080,"height":1920}]}"#);
        assert_eq!(pick(&p, false).unwrap().main, "V_720P");
        // Facebook: only its "hd" is both playable everywhere and has sound.
        let b = f(r#"{"formats":[{"format_id":"9a","ext":"m4a","protocol":"https","vcodec":"none","acodec":"mp4a.40.5"},{"format_id":"sd","ext":"mp4","protocol":"https"},{"format_id":"hd","ext":"mp4","protocol":"https"},{"format_id":"2v","ext":"mp4","protocol":"https","vcodec":"vp09.00.31.08","acodec":"none","width":720,"height":1280}]}"#);
        assert_eq!(pick(&b, false), Some(Pick { main: "hd".into(), sound: None, stream: false, end: "mp4".into() }));
        assert_eq!(pick(&b, true).unwrap().main, "9a");
        assert_eq!(pick(&f(r#"{"formats":[]}"#), false), None);
        assert_eq!(pick(&f(r#"{"url":"https://a/b.mp4","ext":"mp4","format_id":"0"}"#), false).unwrap().main, "0");
    }
    #[test]
    fn names_are_fine_for_windows() {
        let n = |t: &str| name(&serde_json::json!({ "title": t }));
        assert_eq!(n("What? A \"film\": part 1/2 #shorts #fun"), "What A film part 1 2");
        assert_eq!((n("..."), n("con"), n(""), n("COM1.x")), ("Video".into(), "Video con".into(), "Video".into(), "Video COM1.x".into()));
        assert!(n(&"long ".repeat(80)).chars().count() <= 80 && n(&"é".repeat(300)).chars().count() == 80);
        assert_eq!(n("नमस्ते दुनिया 😍"), "नमस्ते दुनिया 😍");
    }
    #[test]
    fn mistakes_are_said_plainly() {
        assert!(plain("ERROR: [vimeo] 1: The web client only works when logged-in. Use --cookies").contains("signed in"));
        assert!(plain("ERROR: Unsupported URL: https://a.com/login").contains("couldn't find"));
        assert!(plain("Sign in to confirm you're not a bot").contains("robot"));
        assert!(plain("This video is DRM protected").contains("locked"));
        assert!(plain("something else").contains("didn't work"));
    }
    #[test]
    fn the_longest_of_a_page() {
        let v = f(r#"{"_type":"playlist","entries":[{"id":"a","duration":5,"url":"x"},{"id":"b","duration":50,"url":"y"},null]}"#);
        assert_eq!(single(v).unwrap()["id"], "b");
        assert!(single(f("{}")).is_none());
    }
}
