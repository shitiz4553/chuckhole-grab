//! Looks for a video. It costs nothing while no browser is in front. A page that is a video, like one on YouTube, is known by its
//! address. In a feed it asks once the mouse has come to rest: which card is this, where does it go, and does it move?
use super::{keep, links};
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const BROWSERS: [&str; 16] = ["chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "vivaldi", "arc", "zen", "librewolf", "waterfox", "chromium", "thorium", "floorp", "comet", "dia"];
/// How long the mouse has to stay about where it is before it looks, and looks again if there was nothing yet.
const REST: [u64; 4] = [500, 1700, 3300, 6500];
/// So long you've been watching before it asks, in ms. Passing by a video that plays by itself isn't watching.
const WATCHED: u64 = 3000;
/// A page can go on under a mouse that lies still, and a hand is never quite still. Then it looks this often.
const AGAIN: u64 = 900;
/// Between two pictures of the same place.
const GAP: u64 = 140;
/// So long it goes on offering a video in a feed after the mouse has left it: enough to get to the corner.
const STAY: u64 = 8;

/// A video, where it is, and the corner of the screen that its browser is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Found { pub url: String, pub at: RECT, pub screen: RECT, pub scale: f32 }
pub enum Tell { Show(Found), Hide }

static WAKE: (Mutex<u32>, Condvar) = (Mutex::new(0), Condvar::new());
/// Something is different: another window is in front, or a setting was changed.
pub fn wake() { *WAKE.0.lock().unwrap() += 1; WAKE.1.notify_all(); }
fn doze(t: Option<Duration>) {
    let g = WAKE.0.lock().unwrap();
    let was = *g;
    match t { Some(t) => drop(WAKE.1.wait_timeout_while(g, t, |n| *n == was)), None => drop(WAKE.1.wait_while(g, |n| *n == was)) }
}
/// What isn't offered for now, and until when: it's being got already.
static ENOUGH: Mutex<Vec<(String, Instant)>> = Mutex::new(vec![]);
pub fn enough(url: &str, long: Duration) { ENOUGH.lock().unwrap().push((url.into(), Instant::now() + long)); wake() }
fn is_enough(url: &str) -> bool { let mut l = ENOUGH.lock().unwrap(); let now = Instant::now(); l.retain(|e| e.1 > now); l.iter().any(|e| e.0 == url) }
/// Where our own note is now, so that going to it doesn't count as leaving the video.
pub static OURS: Mutex<RECT> = Mutex::new(RECT { left: 0, top: 0, right: 0, bottom: 0 });

fn inside(r: &RECT, p: POINT, by: i32) -> bool { p.x >= r.left - by && p.x < r.right + by && p.y >= r.top - by && p.y < r.bottom + by }
fn size(r: &RECT) -> (i32, i32) { (r.right - r.left, r.bottom - r.top) }
fn cut(a: &RECT, b: &RECT) -> RECT { RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) } }
fn near(a: &RECT, b: &RECT) -> bool { [(a.left, b.left), (a.top, b.top), (a.right, b.right), (a.bottom, b.bottom)].iter().all(|(a, b)| (a - b).abs() < 9) }

/// Tests say themselves where the mouse is, and never use the real one: a file with x, y and how much was scrolled.
#[cfg(debug_assertions)]
fn acted() -> Option<(POINT, u32)> { let t = std::fs::read_to_string(std::env::var_os("GRAB_DRIVE")?).ok()?; let v: Vec<i32> = t.split_whitespace().filter_map(|v| v.parse().ok()).collect(); Some((POINT { x: *v.first()?, y: *v.get(1)? }, *v.get(2)? as u32)) }
#[cfg(not(debug_assertions))]
fn acted() -> Option<(POINT, u32)> { None }
pub fn driven() -> bool { cfg!(debug_assertions) && std::env::var_os("GRAB_DRIVE").is_some() }
/// Where the mouse is, and when anything was last done with it or the keyboard.
pub fn hand() -> (POINT, u32) {
    if driven() { return acted().unwrap_or_default() }
    let (mut p, mut i) = (POINT::default(), LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 });
    unsafe { let _ = GetCursorPos(&mut p); let _ = GetLastInputInfo(&mut i); }
    (p, i.dwTime)
}
fn pressed() -> bool { !driven() && [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0) }
fn front(p: POINT) -> HWND { unsafe { if driven() { GetAncestor(WindowFromPoint(p), GA_ROOT) } else { GetForegroundWindow() } } }
fn browser(w: HWND) -> bool {
    unsafe {
        let mut c = [0u16; 40];
        let n = GetClassNameW(w, &mut c) as usize;
        if !["Chrome_WidgetWin_1", "MozillaWindowClass"].contains(&String::from_utf16_lossy(&c[..n]).as_str()) { return false }
        let mut id = 0;
        GetWindowThreadProcessId(w, Some(&mut id));
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return false };
        let (mut b, mut n) = ([0u16; 800], 800);
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        let t = String::from_utf16_lossy(&b[..n as usize]).to_lowercase();
        ok && t.rsplit('\\').next().and_then(|f| f.strip_suffix(".exe")).is_some_and(|f| BROWSERS.contains(&f))
    }
}
/// A film over the whole screen isn't disturbed.
pub fn whole_screen(w: HWND) -> bool {
    unsafe {
        let (mut r, mut i) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        !IsZoomed(w).as_bool() && GetWindowRect(w, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() && cut(&r, &i.rcMonitor) == i.rcMonitor
    }
}

fn title(w: HWND) -> Vec<u16> { let mut b = [0u16; 300]; let n = unsafe { GetWindowTextW(w, &mut b) }.max(0) as usize; b[..n].to_vec() }
/// The part of the screen without the taskbar, where this window is, and how big things are drawn there.
fn corner(w: HWND) -> (RECT, f32) {
    unsafe {
        let m = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut i);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (i.rcWork, x as f32 / 96.0)
    }
}

/// For as long as the app is open, on a thread of its own.
pub fn watch(tell: impl Fn(Tell)) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let mut asks: Option<IUIAutomation> = None;
    let mut known = (HWND::default(), false);
    let (mut last, mut tick) = hand();
    // Since when the mouse is about here, when it last looked, how often since something happened, and when that was.
    let (mut still, mut looked, mut tries, mut busy) = (Instant::now(), Instant::now(), 0, Instant::now());
    // The page in front: its title in the window, its address if that's a video, and when it was asked for that.
    let (mut name, mut page, mut asked) = (vec![], None::<String>, None::<Instant>);
    // What's offered now, and when the mouse was last on it.
    let mut shown: Option<(Found, Instant)> = None;
    // The video you may be watching, and since when.
    let mut maybe: Option<(String, Instant)> = None;
    loop {
        let k = keep::get();
        let rest = keep::resting();
        let (p, t) = hand();
        let on_ours = shown.is_some() && inside(&OURS.lock().unwrap(), p, 12);
        let mut w = front(p);
        // A pretend mouse on our own note still has the browser in front.
        if driven() && on_ours { w = known.0 }
        if w != known.0 { (known, asked, page) = ((w, browser(w) && !super::host::other()), None, None) }
        if k.off || rest.is_some() || !known.1 {
            if shown.take().is_some() { tell(Tell::Hide) }
            // Asleep until another window comes to the front. Tests have no such moment.
            doze(if driven() { Some(Duration::from_millis(100)) } else if k.off || !known.1 { None } else { rest });
            (last, tick) = hand();
            (still, tries, asked) = (Instant::now(), 0, None);
            continue;
        }
        if whole_screen(w) {
            // A film over the whole screen isn't disturbed.
            if shown.take().is_some() { tell(Tell::Hide) }
            doze(Some(Duration::from_millis(500)));
            asked = None;
            continue;
        }
        let allowed = |u: &str| !is_enough(u) && !keep::is_never(u) && !links::site(u).is_some_and(|s| k.not_on.contains(&s));

        // Is the page itself a video? Its address is asked for when its title changes, and now and then.
        let now = title(w);
        let calm = busy.elapsed().as_secs() > 20;
        if now != name || asked.is_none_or(|a| a.elapsed() > Duration::from_millis(if calm { 5000 } else { 1300 })) {
            (name, asked) = (now, Some(Instant::now()));
            // No answer isn't another page: the browser may only be busy.
            if let Some(u) = address(&mut asks, w) { page = links::sure(&u) }
        }
        if let Some(u) = &page {
            if shown.as_ref().is_none_or(|s| s.0.url != *u) || !allowed(u) {
                if maybe.as_ref().is_none_or(|m| m.0 != *u) { maybe = Some((u.clone(), Instant::now())) }
                let watched = maybe.as_ref().is_some_and(|m| m.1.elapsed() >= Duration::from_millis(WATCHED));
                if allowed(u) && watched {
                    let (screen, scale) = corner(w);
                    let f = Found { url: u.clone(), at: RECT::default(), screen, scale };
                    tell(Tell::Show(f.clone()));
                    shown = Some((f, Instant::now()));
                    #[cfg(debug_assertions)]
                    if driven() { keep::log(&format!("page: {u}")) }
                } else if shown.take().is_some() { tell(Tell::Hide) }
            }
            if p != last { (last, busy) = (p, Instant::now()) }
            doze(Some(Duration::from_millis(if calm { 700 } else { 300 })));
            continue;
        }

        // A feed, or any other page.
        if (p.x - last.x).abs().max((p.y - last.y).abs()) > 7 { (last, still, tries, busy) = (p, Instant::now(), 0, Instant::now()) }
        let acted = t != tick;
        if acted { (tick, busy) = (t, Instant::now()) }
        if let Some((f, seen)) = &mut shown {
            if on_ours || inside(&f.at, p, 4) { *seen = Instant::now() }
            if seen.elapsed().as_secs() >= STAY || !allowed(&f.url) { shown = None; tell(Tell::Hide) }
        }
        let due = still.elapsed() >= Duration::from_millis(REST[0]) && (tries < REST.len() && still.elapsed() >= Duration::from_millis(REST[tries]) || looked.elapsed() >= Duration::from_millis(AGAIN) && (acted || shown.is_none() && maybe.as_ref().is_some_and(|m| m.1.elapsed() >= Duration::from_millis(WATCHED - REST[0]))));
        if due && !on_ours && !pressed() {
            tries += 1;
            let mut got = look(&mut asks, w, p);
            for _ in 0..4 { if got.is_some() || !ASLEEP.load(SeqCst) { break } std::thread::sleep(Duration::from_millis(130)); got = look(&mut asks, w, p) }
            let got = got.filter(|g| allowed(&g.0.url));
            if maybe.as_ref().is_some_and(|m| got.as_ref().is_none_or(|g| g.0.url != m.0)) { maybe = None }
            if let Some((f, need)) = got {
                let same = shown.as_ref().is_some_and(|s| s.0.url == f.url);
                // A page that's being scrolled moves too. So it has to be in the same place afterwards.
                let seen = maybe.is_some();
                if same || seen || need == Need::Nothing || moves(w, &f.at, need, || inside(&f.at, hand().0, 0)) && look(&mut asks, w, hand().0).is_some_and(|g| g.0.url == f.url && near(&g.0.at, &f.at)) {
                    let since = maybe.get_or_insert_with(|| (f.url.clone(), Instant::now())).1;
                    if same || since.elapsed() >= Duration::from_millis(WATCHED - REST[0]) {
                        if !same { tell(Tell::Show(f.clone())) }
                        shown = Some((f, Instant::now()));
                    }
                }
            }
            looked = Instant::now();
            #[cfg(debug_assertions)]
            if driven() { keep::log(&format!("looked at {},{}: {:?}", p.x, p.y, shown.as_ref().map(|s| &s.0.url))) }
        }
        let quiet = busy.elapsed().as_secs();
        doze(Some(Duration::from_millis(if quiet < 3 { 90 } else if quiet < 20 { 200 } else { 500 })));
    }
}

/// What has to be seen before it's called a video.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Need { Nothing, Moves, MovesALot }
fn value(e: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> String { unsafe { e.GetCachedPropertyValue(id) }.ok().and_then(|v| BSTR::try_from(&v).ok()).map_or(String::new(), |t| t.to_string()) }

fn ears(asks: &mut Option<IUIAutomation>) -> Option<IUIAutomation> {
    if asks.is_none() {
        let u: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok()?;
        if let Ok(u) = u.cast::<IUIAutomation2>() { unsafe { let _ = u.SetConnectionTimeout(700); let _ = u.SetTransactionTimeout(700); } }
        *asks = Some(u);
    }
    asks.clone()
}
/// The address of the page in this window.
fn address(asks: &mut Option<IUIAutomation>, w: HWND) -> Option<String> {
    unsafe extern "system" fn each(c: HWND, l: LPARAM) -> windows::core::BOOL {
        let mut n = [0u16; 40];
        let k = GetClassNameW(c, &mut n) as usize;
        if String::from_utf16_lossy(&n[..k]) == "Chrome_RenderWidgetHostHWND" && IsWindowVisible(c).as_bool() { *(l.0 as *mut HWND) = c; return false.into() }
        true.into()
    }
    unsafe {
        let u = ears(asks)?;
        let mut inner = HWND::default();
        let _ = EnumChildWindows(Some(w), Some(each), LPARAM(&mut inner as *mut _ as isize));
        let say = |e: &IUIAutomationElement| e.GetCurrentPropertyValue(UIA_ValueValuePropertyId).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|t| t.to_string()).filter(|t| t.contains("://"));
        let walk = u.RawViewWalker().ok()?;
        if !inner.is_invalid() {
            let e = u.ElementFromHandle(inner).ok()?;
            if e.CurrentControlType().ok()? == UIA_DocumentControlTypeId { return say(&e) }
            return say(&walk.GetFirstChildElement(&e).ok()?);
        }
        // Others don't have that window, so it asks for what's in the middle.
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let mut e = u.ElementFromPoint(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }).ok()?;
        let mut got = None;
        for _ in 0..70 {
            if e.CurrentControlType().ok()? == UIA_DocumentControlTypeId { got = say(&e).or(got) }
            let Ok(up) = walk.GetParentElement(&e) else { break };
            e = up;
        }
        got
    }
}
/// "0:57" somewhere in there: how long a video is, as Pinterest writes it on its cards.
fn has_time(t: &str) -> bool { let b = t.as_bytes(); (1..b.len().saturating_sub(2)).any(|i| b[i] == b':' && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit() && b[i + 2].is_ascii_digit() && b.get(i + 3).is_none_or(|c| !c.is_ascii_digit())) }

/// Set if the browser had nothing to say about its page yet. It only starts to once somebody asks.
static ASLEEP: AtomicBool = AtomicBool::new(false);
pub fn look(asks: &mut Option<IUIAutomation>, w: HWND, p: POINT) -> Option<(Found, Need)> {
    ASLEEP.store(false, SeqCst);
    unsafe {
        let u = ears(asks)?;
        let c = u.CreateCacheRequest().ok()?;
        for id in [UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId, UIA_ClassNamePropertyId, UIA_ValueValuePropertyId, UIA_NamePropertyId] { c.AddProperty(id).ok()? }
        let walk = u.RawViewWalker().ok()?;
        // From what's under the mouse up to the page.
        let mut chain = vec![];
        let mut e = u.ElementFromPointBuildCache(p, &c).ok()?;
        let page = loop {
            if e.CachedControlType().ok()? == UIA_DocumentControlTypeId && !value(&e, UIA_ValueValuePropertyId).is_empty() { break e }
            chain.push(e.clone());
            if chain.len() > 60 { return None }
            let Ok(up) = walk.GetParentElementBuildCache(&e, &c) else { ASLEEP.store(true, SeqCst); return None };
            e = up;
        };
        // A video from another site inside a page is a page of its own. The one around it has the address you see.
        let mut url = value(&page, UIA_ValueValuePropertyId);
        let mut area = page.CachedBoundingRectangle().ok()?;
        let mut whole = RECT::default();
        let _ = GetWindowRect(w, &mut whole);
        area = cut(&area, &whole);
        if links::video(&url).is_none() {
            let mut up = page.clone();
            for _ in 0..40 {
                let Ok(x) = walk.GetParentElementBuildCache(&up, &c) else { break };
                if x.CachedControlType().ok() == Some(UIA_DocumentControlTypeId) { let v = value(&x, UIA_ValueValuePropertyId); if v.starts_with("http") { url = v } }
                up = x;
            }
        }
        if links::locked(&url) && !driven() { return None }
        // On YouTube and others like it a video has a page of its own, and lists only play it for a moment when the mouse is there.
        if links::lists(&url) { return None }
        let (screen, scale) = corner(w);
        let (pw, ph) = size(&area);
        let fits = |r: &RECT| { let (w, h) = size(r); w as f32 >= 130.0 * scale && h as f32 >= 90.0 * scale };
        let box_of = |e: &IUIAutomationElement| e.CachedBoundingRectangle().map(|r| cut(&r, &area)).unwrap_or_default();
        let class = |e: &IUIAutomationElement| { let c = value(e, UIA_ClassNamePropertyId).to_lowercase(); c.contains("video") || c.contains("player") };
        let found = |at: RECT, url: String, need: Need| Some((Found { url, at, screen, scale }, need));

        // Its length is written on it: then it's a video, whether it moves or not. Only on the card itself, and not on the ones beside it.
        let kind = |k: UIA_CONTROLTYPE_ID| u.CreatePropertyCondition(UIA_ControlTypePropertyId, &windows::Win32::System::Variant::VARIANT::from(k.0));
        let (link, text) = (kind(UIA_HyperlinkControlTypeId).ok()?, kind(UIA_TextControlTypeId).ok()?);
        let all = |e: &IUIAutomationElement, k: &IUIAutomationCondition, most: i32| { let l = e.FindAllBuildCache(TreeScope_Subtree, k, &c).ok(); (0..l.as_ref().map_or(0, |l| l.Length().unwrap_or(0)).min(most)).filter_map(|i| l.as_ref()?.GetElement(i).ok()).collect::<Vec<_>>() };
        // Words beside a link and over its picture, from the most that is still the same card.
        let over = |e: &IUIAutomationElement, r: &RECT| {
            let ((w, h), mut top) = (size(r), e.clone());
            for _ in 0..5 {
                let Ok(x) = walk.GetParentElementBuildCache(&top, &c) else { break };
                let (a, b) = x.CachedBoundingRectangle().map(|r| size(&r)).unwrap_or_default();
                if a > w * 5 / 4 || b > h * 2 { break }
                top = x;
            }
            all(&top, &text, 40).iter().any(|t| { let b = box_of(t); has_time(&value(t, UIA_NamePropertyId)) && inside(r, POINT { x: (b.left + b.right) / 2, y: (b.top + b.bottom) / 2 }, 0) })
        };
        let timed = |r: &RECT| { let (w, h) = size(r); chain.iter().take(14).any(|e| { let (a, b) = e.CachedBoundingRectangle().map(|r| size(&r)).unwrap_or_default(); a <= w * 5 / 4 && b <= h * 2 && has_time(&value(e, UIA_NamePropertyId)) }) };
        let card = |r: &RECT| if timed(r) { Need::Nothing } else { Need::Moves };
        // A card in a feed that goes to a video of its own.
        for e in chain.iter().take(8).filter(|e| e.CachedControlType().ok() == Some(UIA_HyperlinkControlTypeId)) {
            let to = value(e, UIA_ValueValuePropertyId);
            #[cfg(debug_assertions)]
            let to = if driven() { to.replace("file:///C:/pin/", "https://www.pinterest.com/pin/1000") } else { to };
            if let (Some(v), r) = (links::video(&to), box_of(e)) { if fits(&r) { let n = if over(e, &r) { Need::Nothing } else { card(&r) }; return found(r, v, n) } }
        }
        // Something see-through can lie over a card, and then the browser only says "the page". So it asks which card's link is there.
        let feed = links::feed(&url) && links::video(&url).is_none();
        let below = || {
            let (e, r, v) = all(&page, &link, 1500).into_iter().filter_map(|e| { let r = box_of(&e); if !fits(&r) || !inside(&r, p, 0) { return None } let v = links::video(&value(&e, UIA_ValueValuePropertyId))?; Some((e, r, v)) }).next()?;
            found(r, v, if over(&e, &r) { Need::Nothing } else { Need::Moves })
        };
        if feed && !chain.iter().any(|e| { let r = box_of(e); fits(&r) && inside(&r, p, 0) }) { return below() }
        let e = match (chain.iter().find(|e| { let r = box_of(e); fits(&r) && inside(&r, p, 0) }), links::video(&url)) {
            (Some(e), _) => e,
            (None, Some(url)) => {
                let (w, h) = ((170.0 * scale) as i32, (130.0 * scale) as i32);
                let at = cut(&RECT { left: p.x - w, top: p.y - h, right: p.x + w, bottom: p.y + h }, &area);
                return Some((Found { url, at, screen, scale }, Need::MovesALot));
            }
            _ => return None,
        };
        let (r, own) = (box_of(e), chain.iter().take(6).any(class));
        let (rw, rh) = size(&r);
        let huge = rw as f32 * rh as f32 > 0.93 * pw as f32 * ph as f32;
        if let Some(v) = links::video(&url) { return if huge && !own { None } else { found(r, v, if own { Need::Nothing } else { Need::Moves }) } }
        // In a feed the address is somewhere in the same post. It climbs until there's one, and not for long.
        if feed {
            let from = Instant::now();
            for e in &chain {
                let (_, h) = e.CachedBoundingRectangle().map(|r| size(&r)).unwrap_or_default();
                if h > ph * 5 / 2 || from.elapsed() > Duration::from_millis(90) { break }
                let mut to: Vec<(String, RECT)> = all(e, &link, 80).iter().filter_map(|x| Some((links::video(&value(x, UIA_ValueValuePropertyId))?, box_of(x)))).collect();
                if let Some((v, b)) = to.iter().find(|t| fits(&t.1) && inside(&t.1, p, 0)) { return found(*b, v.clone(), card(b)) }
                to.dedup_by(|a, b| a.0 == b.0);
                if let Some((v, _)) = to.first() { return if to.len() > 3 { below() } else { let n = card(&r); found(r, v.clone(), n) } }
            }
            return below();
        }
        // Any other site: the page itself, if this looks like a video.
        if huge && !own { return None }
        found(r, url, if own { Need::Moves } else { Need::MovesALot })
    }
}

const GRID: i32 = 28;
/// A very small picture of a place on the screen.
fn peek(w: HWND, r: &RECT, own: bool) -> Option<Vec<u8>> {
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: GRID, biHeight: -GRID, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &head, DIB_RGB_COLORS, &mut bits, None, 0);
        let out = bmp.ok().and_then(|bmp| {
            let old = SelectObject(dc, bmp.into());
            SetStretchBltMode(dc, COLORONCOLOR);
            let (rw, rh) = size(r);
            // Not its very edge, where a page draws rings around things.
            let (x, y, rw, rh) = (r.left + rw / 12, r.top + rh / 12, rw * 5 / 6, rh * 5 / 6);
            let ok = if own {
                // The graphics card can put a film on the screen by itself, and then it isn't in a picture of the screen.
                let mut o = RECT::default();
                let _ = GetWindowRect(w, &mut o);
                let (ow, oh) = size(&o);
                let (full, big) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, ow, oh));
                let was = SelectObject(full, big.into());
                let _ = windows::Win32::Storage::Xps::PrintWindow(w, full, windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(2));
                let ok = StretchBlt(dc, 0, 0, GRID, GRID, Some(full), x - o.left, y - o.top, rw, rh, SRCCOPY).as_bool();
                SelectObject(full, was); let _ = DeleteObject(big.into()); let _ = DeleteDC(full);
                ok
            } else { StretchBlt(dc, 0, 0, GRID, GRID, Some(screen), x, y, rw, rh, SRCCOPY).as_bool() };
            let _ = GdiFlush();
            let v = ok.then(|| std::slice::from_raw_parts(bits as *const u8, (GRID * GRID * 4) as usize).chunks_exact(4).map(|c| ((c[0] as u32 + 2 * c[1] as u32 + c[2] as u32) / 4) as u8).collect());
            SelectObject(dc, old); let _ = DeleteObject(bmp.into());
            v
        });
        let _ = DeleteDC(dc); ReleaseDC(None, screen);
        out
    }
}
/// How much of it is different, from 0 to 1.
fn change(a: &[u8], b: &[u8]) -> f32 { a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 5).count() as f32 / a.len().max(1) as f32 }
/// Moves all the time, and not only once, as when a picture gets darker under the mouse.
fn moves(w: HWND, r: &RECT, need: Need, same: impl Fn() -> bool) -> bool {
    let enough = if need == Need::MovesALot { 0.07 } else { 0.015 };
    // First the screen, which is quick, and then the window. Tests are off the screen, so they only have the window.
    // Our own note over it would be in a picture of the screen.
    let o = *OURS.lock().unwrap();
    let c = cut(&o, r);
    for own in if driven() || c.right > c.left && c.bottom > c.top { vec![true] } else { vec![false, true] } {
        let Some(mut a) = peek(w, r, own) else { continue };
        let mut hits = 0;
        for i in 0..4 {
            std::thread::sleep(Duration::from_millis(GAP));
            if !same() { return false }
            let Some(b) = peek(w, r, own) else { break };
            if change(&a, &b) >= enough { hits += 1 }
            if hits == 2 { return true }
            if i == 2 && hits == 0 { break }
            a = b;
        }
    }
    false
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_goes_on_moving_counts() {
        let a = vec![100u8; 784];
        let mut b = a.clone();
        assert_eq!(change(&a, &b), 0.0);
        b[..78].fill(140);
        assert!((change(&a, &b) - 0.1).abs() < 0.01);
        b.fill(104); // a little noise isn't a film
        assert_eq!(change(&a, &b), 0.0);
    }
    #[test]
    fn lengths_are_read() {
        assert!(has_time("0:57") && has_time("Origami 12:03 more") && has_time("0:49/ 0:57"));
        assert!(!has_time("") && !has_time("12") && !has_time("a:b") && !has_time("1:234") && !has_time("ratio 4:3"));
    }
    #[test]
    fn places() {
        let r = |a, b, c, d| RECT { left: a, top: b, right: c, bottom: d };
        assert_eq!(cut(&r(0, 0, 100, 900), &r(10, 50, 500, 500)), r(10, 50, 100, 500));
        assert!(near(&r(0, 0, 10, 10), &r(4, 4, 12, 12)) && !near(&r(0, 0, 10, 10), &r(0, 20, 10, 30)));
        assert!(inside(&r(0, 0, 10, 10), POINT { x: 12, y: 5 }, 3) && !inside(&r(0, 0, 10, 10), POINT { x: 12, y: 5 }, 0));
    }
}
