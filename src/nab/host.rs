//! The program around it: here that's Chuckhole Grab, which is nothing else.
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

pub const NAME: &str = "Chuckhole Grab";
/// It has an icon by the clock, starts with Windows by itself, and can be closed.
pub const ALONE: bool = true;
pub const CLASS: PCWSTR = w!("ChuckholeGrab");
pub const ONLY: PCWSTR = w!("ChuckholeGrabOnly");
pub static FONT: &[u8] = include_bytes!("../../fonts/lilita.ttf");

pub fn home() -> PathBuf { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("ChuckholeGrab") }
/// Somebody else on this PC does the same already, or nothing may be on the screen now.
pub fn other() -> bool { false }
/// It has been switched on or off here, in case somebody else keeps that too.
pub fn switched(_on: bool) {}

fn text(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let (mut b, mut n) = ([0u16; 600], 1200u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}
/// Chuckhole, if it's on this PC: it can send to friends.
fn chuckhole() -> Option<PathBuf> {
    let at = text(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Chuckhole"), w!("InstallLocation")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs\\Chuckhole"));
    Some(at.join("Chuckhole.exe")).filter(|p| p.is_file())
}
pub fn sends() -> bool { chuckhole().is_some() }
pub fn send(p: &Path) { if let Some(c) = chuckhole() { let _ = std::process::Command::new(c).arg("--send").arg(p).spawn(); } }

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const IN_RUN: PCWSTR = w!("ChuckholeGrab");
pub fn starts() -> bool { text(RUN, IN_RUN).is_some() }
pub fn set_starts(on: bool) {
    unsafe {
        if !on { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, IN_RUN); return }
        let Ok(exe) = std::env::current_exe() else { return };
        let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, IN_RUN, REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32);
    }
}
