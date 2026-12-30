//! What's remembered between two starts: a small text file in a folder of its own.
use super::{draw, eyes, host};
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
    pub wait: u8,
    pub eat: bool,
    /// When a video is done: an airdrop, confetti, or nothing.
    pub end: u8,
}
impl Default for Keep { fn default() -> Self { Keep { off: false, not_on: vec![], folder: String::new(), look: 0, color: 0, hat: 0, place: 0, wait: 1, eat: true, end: 0 } } }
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
            "place" => k.place = small(3, k.place),
            "wait" => k.wait = small(WAITS.len(), k.wait),
            "eat" => k.eat = v == "1",
            "end" => k.end = small(3, k.end),
            _ => {}
        }
    }
    k
}
fn write(k: &Keep) -> String {
    let mut t = format!("off={}\nfolder={}\nlook={}\ncolor={}\nhat={}\nplace={}\nwait={}\neat={}\nend={}\n", k.off as u8, k.folder, k.look, k.color, k.hat, k.place, k.wait, k.eat as u8, k.end);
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
        let k = Keep { off: true, not_on: vec!["a.com".into(), "b.org".into()], folder: "D:\\My = films".into(), look: 2, color: 3, hat: 2, place: 1, wait: 2, eat: false, end: 2 };
        assert_eq!(read(&write(&k)), k);
        assert_eq!(read("rubbish\nx=1\nlook=9\nhat=200\ncolor=-1"), Keep::default());
        // One from 0.3.0 had only these two.
        assert_eq!(read("off=0\nnot=a.com\n"), Keep { not_on: vec!["a.com".into()], ..Keep::default() });
    }
    #[test]
    fn a_folder_that_is_gone_is_not_used() {
        assert_eq!(chosen(""), None);
        assert_eq!(chosen("Q:\\not\\there"), None);
        let t = std::env::temp_dir();
        assert_eq!(chosen(t.to_str().unwrap()), Some(t.clone()));
    }
}
