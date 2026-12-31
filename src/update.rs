//! Keeps itself new. It asks GitHub which version is the newest, gets its installer from the same place, checks that it's the right
//! file, and runs it once nobody would notice. Nothing about you or your PC is sent.
//! Only for a copy that was installed: one you've built yourself stays as it is.
use crate::nab::{fetch, keep, ui};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Where the versions are. Only update-try.sh builds one that looks somewhere else, and doesn't wait so long.
const SITE: &str = match option_env!("GRAB_SITE") { Some(s) => s, None => "https://github.com/shitiz4553/chuckhole-grab" };
const TRYING: bool = option_env!("GRAB_SITE").is_some();
const FILE: &str = "Chuckhole-Grab-Setup.exe";
/// All in seconds: how long after it has started it looks, how often after that, and when again if that didn't work.
const FIRST: u64 = if TRYING { 3 } else { 120 };
const DAY: u64 = 86400;
const HOUR: u64 = 3600;
/// Between two looks at the clock. A PC that sleeps doesn't count the time, so it can't only wait.
const TICK: u64 = if TRYING { 1 } else { 300 };

type Res<T> = Result<T, String>;
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
fn doze(secs: u64) { std::thread::sleep(Duration::from_secs(secs)) }

/// "0.10.2" as three numbers, and nothing else.
fn numbers(v: &str) -> Option<[u32; 3]> { let n = v.split('.').map(|p| p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit()))).collect::<Option<Vec<u32>>>()?; n.try_into().ok() }
fn newer(a: &str, b: &str) -> bool { matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b) }
/// The version in the address that GitHub sends you on to.
fn version(to: &str) -> Option<String> { to.trim().rsplit_once("/releases/tag/v").map(|v| v.1.to_string()).filter(|v| numbers(v).is_some()) }
/// The sum in a file that sha256sum has written.
fn wanted(t: &str) -> Option<String> { t.split_whitespace().next().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_lowercase) }
/// Whether this version was tried less than a day ago. If it can't be installed, the app isn't closed for it again and again.
fn tried(note: &str, v: &str, now: u64) -> bool { note.trim().split_once(' ').is_some_and(|(a, t)| a == v && t.parse::<u64>().is_ok_and(|t| now.saturating_sub(t) < DAY)) }

fn folder() -> PathBuf { keep::home().join("update") }
fn mark() -> PathBuf { keep::home().join("update.txt") }
/// Where the installer puts it.
fn installed() -> bool {
    let home = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs\\ChuckholeGrab\\ChuckholeGrab.exe");
    std::env::current_exe().is_ok_and(|e| e.as_os_str().eq_ignore_ascii_case(home.as_os_str()))
}
fn curl(url: &str, more: &[&str], to: &Path, longest: u64) -> Res<String> {
    let mut c = Command::new(fetch::system("curl.exe"));
    c.args(["-fsS", "--proto", if TRYING { "=http" } else { "=https" }, "--connect-timeout", "15", "--max-filesize", "50000000"]).args(more).arg("-o").arg(to).arg(url);
    let (ok, out, err) = fetch::run(&mut c, &AtomicBool::new(false), Duration::from_secs(longest), &|_| {})?;
    if ok { Ok(out) } else { Err(format!("couldn't get {url}: {}", err.trim())) }
}
/// Gets the installer of a newer version, if there's one, and says which version that is.
fn get() -> Res<Option<(String, PathBuf)>> {
    let to = curl(&format!("{SITE}/releases/latest"), &["-w", "%{redirect_url}"], Path::new("NUL"), 60)?;
    let v = version(&to).ok_or_else(|| format!("no version in {to:?}"))?;
    if !newer(&v, env!("CARGO_PKG_VERSION")) || tried(&std::fs::read_to_string(mark()).unwrap_or_default(), &v, now()) { return Ok(None) }
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    let (exe, sums) = (folder().join(FILE), folder().join("sum.txt"));
    let from = format!("{SITE}/releases/download/v{v}/{FILE}");
    curl(&format!("{from}.sha256"), &["-L"], &sums, 60)?;
    let want = wanted(&std::fs::read_to_string(&sums).unwrap_or_default()).ok_or("no sum to check it with")?;
    curl(&from, &["-L"], &exe, 900)?;
    if fetch::sum(&exe).as_ref() != Some(&want) { let _ = std::fs::remove_dir_all(folder()); return Err(format!("{v} wasn't the file it should be, so I threw it away")) }
    Ok(Some((v, exe)))
}
/// Waits for a good moment, for a day at most. The installer then closes this copy, and starts the new one.
fn install(v: &str, exe: &Path) -> Res<()> {
    let from = now();
    while !ui::idle() { doze(if TRYING { 1 } else { 15 }); if now().saturating_sub(from) > DAY { return Ok(()) } }
    if !keep::get().updates { return Ok(()) }
    std::fs::write(mark(), format!("{v} {}", now())).map_err(|e| e.to_string())?;
    keep::log(&format!("{} becomes {v}", env!("CARGO_PKG_VERSION")));
    Command::new(exe).args(["/S", "/R"]).spawn().map(|_| ()).map_err(|e| e.to_string())
}
pub fn watch() {
    if !installed() { return }
    std::thread::spawn(|| {
        doze(FIRST);
        // What the last update has left.
        let _ = std::fs::remove_dir_all(folder());
        let mut due = 0;
        loop {
            if now() >= due && keep::get().updates {
                let r = get().and_then(|g| g.map_or(Ok(()), |(v, exe)| install(&v, &exe)));
                due = now() + if r.is_ok() { DAY } else { HOUR };
                if let Err(e) = r { keep::log(&format!("update: {e}")) }
            }
            doze(TICK);
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_higher_number_is_newer() {
        assert!(newer("0.6.1", "0.6.0") && newer("0.10.0", "0.9.9") && newer("1.0.0", "0.99.99"));
        for (a, b) in [("0.6.0", "0.6.0"), ("0.5.9", "0.6.0"), ("0.7", "0.6.0"), ("0.7.0-beta", "0.6.0"), ("+1.0.0", "0.6.0"), ("", "0.6.0"), ("1.0.0.0", "0.6.0")] { assert!(!newer(a, b), "{a}") }
    }
    #[test]
    fn the_version_is_in_the_address() {
        assert_eq!(version("https://github.com/shitiz4553/chuckhole-grab/releases/tag/v0.6.0\n").as_deref(), Some("0.6.0"));
        for a in ["", "https://github.com/login", "https://github.com/a/b/releases", "https://github.com/a/b/releases/tag/v1.0.0/../x", "https://github.com/a/b/releases/tag/v&calc"] { assert_eq!(version(a), None, "{a}") }
    }
    #[test]
    fn sums_are_read() {
        let s = "AB".repeat(32);
        assert_eq!(wanted(&format!("{s} *Chuckhole-Grab-Setup.exe\n")), Some(s.to_lowercase()));
        for a in ["", "Not Found", "abc *x.exe"] { assert_eq!(wanted(a), None, "{a}") }
    }
    #[test]
    fn one_that_does_not_work_waits_a_day() {
        assert!(tried("0.7.0 1000", "0.7.0", 1000 + DAY - 1));
        assert!(!tried("0.7.0 1000", "0.7.0", 1000 + DAY) && !tried("0.7.0 1000", "0.7.1", 1001) && !tried("", "0.7.0", 5) && !tried("rubbish", "0.7.0", 5));
    }
}
