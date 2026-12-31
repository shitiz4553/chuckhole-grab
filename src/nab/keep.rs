//! What's remembered between two starts: a small text file in a folder of its own.
use super::{draw, eyes, host};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, GUID};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

/// Each of the small numbers is a place in the list its row in panel.rs has.
#[derive(Clone, Debug, PartialEq)]
pub struct Keep {
    pub off: bool,
    pub not_on: Vec<String>,
    /// Where videos go. Nothing is your Downloads.
    pub folder: String,
    /// As Windows is, light, or dark.
    pub look: u8,
    pub color: u8,
    pub hat: u8,
    /// It asks in the middle of the screen, in the corner, or only sits there.
    pub place: u8,
    /// Which corner that is, the one it was last dragged to: 1 is for the left side and 2 for the top, so 0 is at the bottom right.
    pub corner: u8,
    pub wait: u8,
    pub eat: bool,
    /// When a video is done: an airdrop, confetti, or nothing.
    pub end: u8,
    /// Gets new versions of itself. In Chuckhole that's Chuckhole's own business.
    pub updates: bool,
}
impl Default for Keep { fn default() -> Self { Keep { off: false, not_on: vec![], folder: String::new(), look: 0, color: 0, hat: 0, place: 1, corner: 0, wait: 1, eat: true, end: 0, updates: true } } }
/// How long it waits for you, in ms.
pub const WAITS: [u32; 3] = [2000, 4000, 8000];
static KEEP: Mutex<Option<Keep>> = Mutex::new(None);
static REST: Mutex<Option<Instant>> = Mutex::new(None);

pub fn home() -> PathBuf { let d = host::home(); let _ = std::fs::create_dir_all(&d); d }
fn read(t: &str) -> Keep {
    let mut k = Keep::default();
    for (n, v) in t.lines().filter_map(|l| l.split_once('=')) {
        let small = |most: usize, now: u8| v.parse::<u8>().ok().filter(|v| (*v as usize) < most).unwrap_or(now);
        match n {
            "off" => k.off = v == "1",
            "not" if !v.is_empty() => k.not_on.push(v.into()),
            "folder" => k.folder = v.into(),
            "look" => k.look = small(3, k.look),
            "color" => k.color = small(draw::COATS.len(), k.color),
            "hat" => k.hat = small(draw::HATS, k.hat),
            // Up to 0.4.0 it was called "place", and "middle" was written there for everybody, chosen or not. So that one doesn't count.
            "place" if v != "0" => k.place = small(3, k.place),
            "asks" => k.place = small(3, k.place),
            "corner" => k.corner = small(4, k.corner),
            "wait" => k.wait = small(WAITS.len(), k.wait),
            "eat" => k.eat = v == "1",
            "end" => k.end = small(3, k.end),
            "updates" => k.updates = v == "1",
            _ => {}
        }
    }
    k
}
fn write(k: &Keep) -> String {
    let mut t = format!("off={}\nfolder={}\nlook={}\ncolor={}\nhat={}\nasks={}\ncorner={}\nwait={}\neat={}\nend={}\nupdates={}\n", k.off as u8, k.folder, k.look, k.color, k.hat, k.place, k.corner, k.wait, k.eat as u8, k.end, k.updates as u8);
    for s in &k.not_on { t += &format!("not={s}\n") }
    t
}
pub fn get() -> Keep {
    let mut g = KEEP.lock().unwrap();
    if g.is_none() { let k = read(&std::fs::read_to_string(home().join("settings.txt")).unwrap_or_default()); draw::dress(k.color, k.hat); *g = Some(k) }
    g.clone().unwrap()
}
pub fn change(f: impl FnOnce(&mut Keep)) {
    let mut k = get();
    f(&mut k);
    let _ = std::fs::write(home().join("settings.txt"), write(&k));
    draw::dress(k.color, k.hat);
    *KEEP.lock().unwrap() = Some(k);
    eyes::wake();
}
/// The videos you've closed for good. It keeps a fingerprint of each address, and not the address itself.
static NEVER: Mutex<Option<Vec<String>>> = Mutex::new(None);
/// So many are remembered. After that the oldest ones go.
const MOST: usize = 4000;
fn print(url: &str) -> String { Sha256::digest(url.as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect() }
fn closed<R>(f: impl FnOnce(&mut Vec<String>) -> R) -> R {
    let mut g = NEVER.lock().unwrap();
    f(g.get_or_insert_with(|| std::fs::read_to_string(home().join("closed.txt")).unwrap_or_default().lines().map(str::to_string).collect()))
}
fn add(l: &mut Vec<String>, url: &str) {
    let p = print(url);
    if !l.contains(&p) { l.push(p) }
    if l.len() > MOST { l.drain(..l.len() - MOST); }
}
pub fn never(url: &str) {
    closed(|l| { add(l, url); let _ = std::fs::write(home().join("closed.txt"), l.join("\n")); });
    eyes::wake();
}
pub fn is_never(url: &str) -> bool { closed(|l| !l.is_empty() && l.contains(&print(url))) }
/// For an hour, or not any more.
pub fn rest(on: bool) { *REST.lock().unwrap() = on.then(|| Instant::now() + Duration::from_secs(3600)); eyes::wake(); }
pub fn resting() -> Option<Duration> { REST.lock().unwrap().and_then(|t| t.checked_duration_since(Instant::now())) }

fn number(key: windows::core::PCWSTR, name: windows::core::PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) }.ok().ok()?;
    Some(v)
}
pub fn dark() -> bool { match get().look { 1 => false, 2 => true, _ => number(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme")) == Some(0) } }
/// Whether things may move at all: some people have switched that off for the whole of Windows.
pub fn lively() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut on = windows::core::BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}

fn known(id: &GUID) -> Option<PathBuf> { unsafe { let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok().map(PathBuf::from); CoTaskMemFree(Some(p.0 as _)); s } }
/// Your own folder, unless it's gone, like one on a stick that isn't in.
fn chosen(folder: &str) -> Option<PathBuf> { (!folder.is_empty()).then(|| PathBuf::from(folder)).filter(|p| p.is_dir()) }
pub fn downloads() -> PathBuf {
    if let Some(d) = chosen(&get().folder) { return d }
    // Tests never put anything in your own folder.
    if let Some(d) = std::env::var_os("GRAB_TO") { return d.into() }
    known(&FOLDERID_Downloads).unwrap_or_else(home)
}
pub fn log(t: &str) {
    use std::io::Write;
    let f = home().join("log.txt");
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 300_000) { let _ = std::fs::remove_file(&f); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(f, "{t}"); }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_reads_what_it_wrote() {
        let k = Keep { off: true, not_on: vec!["a.com".into(), "b.org".into()], folder: "D:\\My = films".into(), look: 2, color: 3, hat: 2, place: 0, corner: 3, wait: 2, eat: false, end: 2, updates: false };
        assert_eq!(read(&write(&k)), k);
        assert_eq!(read("rubbish\nx=1\nlook=9\nhat=200\ncolor=-1"), Keep::default());
        // One from 0.3.0 had only these two.
        assert_eq!(read("off=0\nnot=a.com\n"), Keep { not_on: vec!["a.com".into()], ..Keep::default() });
    }
    #[test]
    fn it_asks_in_the_corner_unless_you_say_so() {
        assert_eq!(Keep::default().place, 1);
        // "Middle" from before was never chosen by most. The other two were.
        assert_eq!(read("place=0\n").place, 1);
        assert_eq!(read("place=2\n").place, 2);
        // Chosen now, it stays.
        assert_eq!(read("asks=0\n").place, 0);
        assert_eq!(read("corner=4\n").corner, 0);
    }
    #[test]
    fn closed_videos_are_remembered_without_their_address() {
        let mut l = vec![];
        add(&mut l, "https://a.com/1"); add(&mut l, "https://a.com/1"); add(&mut l, "https://a.com/2");
        assert_eq!(l, [print("https://a.com/1"), print("https://a.com/2")]);
        assert!(l.iter().all(|p| p.len() == 16 && p.bytes().all(|b| b.is_ascii_hexdigit())));
        for i in 0..MOST { add(&mut l, &i.to_string()) }
        assert!(l.len() == MOST && !l.contains(&print("https://a.com/1")) && l.contains(&print("0")));
    }
    #[test]
    fn a_folder_that_is_gone_is_not_used() {
        assert_eq!(chosen(""), None);
        assert_eq!(chosen("Q:\\not\\there"), None);
        let t = std::env::temp_dir();
        assert_eq!(chosen(t.to_str().unwrap()), Some(t.clone()));
    }
}
