//! Offers to save the video in your browser as an MP4 or an MP3. This folder is the same in Chuckhole and in Chuckhole Grab,
//! the small program of its own. Only host.rs is different: what the program around it does for it.
pub mod draw;
pub mod eyes;
pub mod fetch;
#[cfg(debug_assertions)]
#[allow(dead_code)] // only Chuckhole Grab makes them
pub mod film;
pub mod host;
pub mod join;
pub mod keep;
pub mod links;
pub mod panel;
pub mod play;
pub mod song;
pub mod ui;
