//! Chuckhole Grab: a little monster that sits on the video you're looking at, and gets it for you as an MP4 or an MP3.
#![windows_subsystem = "windows"]
mod nab;
mod update;
use nab::ui;
#[cfg(debug_assertions)]
use nab::{fetch, join};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("--quit") => ui::quit(),
        #[cfg(debug_assertions)]
        Some("--film") => nab::film::film(&a[1]),
        #[cfg(debug_assertions)]
        Some("--sheet") => ui::sheet(&a[1]),
        // Gets one without any window: --get mp4 https://…
        #[cfg(debug_assertions)]
        Some("--get") => {
            let from = std::time::Instant::now();
            let log = std::cell::RefCell::new(String::new());
            let last = std::cell::RefCell::new(String::new());
            fetch::grab(&a[2], if a[1] == "mp3" { fetch::Want::Mp3 } else { fetch::Want::Mp4 }, &Default::default(), &|n, _| { let k = format!("{n:?}"); let short = k.split('(').next().unwrap().to_string(); if *last.borrow() != short { *log.borrow_mut() += &format!("{:6.1} s {k}\n", from.elapsed().as_secs_f32()); *last.borrow_mut() = short } });
            let _ = std::fs::write(&a[3], log.into_inner());
        }
        #[cfg(debug_assertions)]
        Some("--join") => { let r = join::mp4(a[1].as_ref(), (a[2] != "-").then(|| a[2].as_ref()), a[3].as_ref(), &Default::default()); let _ = std::fs::write(format!("{}.txt", a[3]), format!("{r:?}")); }
        #[cfg(debug_assertions)]
        Some("--icon") => ui::icon(&a[1]),
        _ => { update::watch(); ui::run() }
    }
}
