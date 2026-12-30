//! Makes an MP3, with what comes with Windows.
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use windows::core::{Result, HSTRING};
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile};
use windows::Media::Transcoding::MediaTranscoder;
use windows::Storage::{CreationCollisionOption, StorageFile, StorageFolder};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows_future::AsyncStatus;

pub fn mp3(from: &Path, to: &Path, stop: &AtomicBool, tick: &dyn Fn(f32)) -> std::result::Result<(), String> {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let go = || -> Result<std::result::Result<(), String>> {
        let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.get()?;
        let was = MediaEncodingProfile::CreateFromFileAsync(&f)?.get()?;
        if was.Audio().and_then(|a| a.SampleRate()).unwrap_or(0) == 0 { return Ok(Err("There's no sound in it".into())) }
        let dir = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(to.parent().unwrap_or(to)))?.get()?;
        let out = dir.CreateFileAsync(&HSTRING::from(to.file_name().unwrap_or_default()), CreationCollisionOption::ReplaceExisting)?.get()?;
        let ready = MediaTranscoder::new()?.PrepareFileTranscodeAsync(&f, &out, &MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High)?)?.get()?;
        if !ready.CanTranscode()? { return Ok(Err("Windows doesn't know that kind of sound".into())) }
        let op = ready.TranscodeAsync()?;
        let pct = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let p = pct.clone();
        op.SetProgress(&windows_future::AsyncActionProgressHandler::new(move |_, v: windows::core::Ref<f64>| { p.store(*v as u32, SeqCst); Ok(()) }))?;
        while op.Status()? == AsyncStatus::Started {
            if stop.load(SeqCst) { op.Cancel()?; return Ok(Err("stopped".into())) }
            std::thread::sleep(Duration::from_millis(60));
            tick(pct.load(SeqCst) as f32 / 100.0);
        }
        op.GetResults()?;
        Ok(Ok(()))
    };
    go().unwrap_or_else(|e| Err(format!("Couldn't make the MP3: {}", e.message())))
}
