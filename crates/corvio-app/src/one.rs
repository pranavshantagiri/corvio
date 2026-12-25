//! One Corvio for each folder of data. Starting a second brings the first
//! forward, hands it the song to open, and ends.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

type Handle = *mut std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(security: Handle, manual: i32, set: i32, name: *const u16) -> Handle;
    fn GetLastError() -> u32;
    fn SetEvent(event: Handle) -> i32;
    fn WaitForSingleObject(event: Handle, ms: u32) -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
}

/// Windows ends the event when the program that holds it does, so nothing is
/// left behind after a crash.
pub struct Bell {
    event: Handle,
    note: PathBuf,
}

// A handle to an event may be used from any thread.
unsafe impl Send for Bell {}

/// The bell to listen to, or none when a Corvio that uses `data` is open; it
/// was then told to come forward and to open `song`.
pub fn first(data: &Path, song: Option<&Path>) -> Option<Bell> {
    // The same folder may be written in several ways.
    let _ = std::fs::create_dir_all(data);
    let whole = data.canonicalize().unwrap_or_else(|_| data.to_path_buf());
    let whole = whole.to_string_lossy().to_lowercase();
    let mut id = 0xcbf2_9ce4_8422_2325_u64;
    for b in whole.bytes() {
        id = (id ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let name: Vec<u16> = format!("Local\\Corvio-{id:016x}\0")
        .encode_utf16()
        .collect();
    // The name ends with a zero and outlives the call.
    let (event, there) = unsafe {
        let e = CreateEventW(std::ptr::null_mut(), 0, 0, name.as_ptr());
        (e, GetLastError() == 183)
    };
    let note = data.join("open.txt");
    if there && !event.is_null() {
        if let Some(song) = song {
            let song = std::path::absolute(song).unwrap_or_else(|_| song.to_path_buf());
            let _ = std::fs::write(&note, song.to_string_lossy().as_bytes());
        }
        const ANY: u32 = u32::MAX;
        // Without the first call Windows only lets the taskbar blink.
        unsafe {
            AllowSetForegroundWindow(ANY);
            SetEvent(event);
        }
        return None;
    }
    // A song left by a copy that nobody heard is not wanted any more.
    let _ = std::fs::remove_file(&note);
    Some(Bell { event, note })
}

impl Bell {
    /// Hear of every further start, with the song to open if there is one.
    /// The thread sleeps in between.
    pub fn listen(self, wake: impl Fn() + Send + 'static) -> Receiver<Option<PathBuf>> {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            // The whole of it, as the handle alone may not change threads.
            let bell = self;
            const FOREVER: u32 = u32::MAX;
            while !bell.event.is_null() && unsafe { WaitForSingleObject(bell.event, FOREVER) } == 0
            {
                let song = std::fs::read_to_string(&bell.note).ok();
                let _ = std::fs::remove_file(&bell.note);
                if tx.send(song.map(PathBuf::from)).is_err() {
                    break;
                }
                wake();
            }
        });
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_second_start_reaches_the_first() {
        let dir = std::env::temp_dir().join(format!("corvio-one-{}", std::process::id()));
        let other = dir.join("other");
        let bell = first(&dir, None).expect("nobody else uses this folder");
        // Before the first one listens: it must not be lost.
        assert!(first(&dir, Some(Path::new("C:/a song.mp3"))).is_none());
        let rx = bell.listen(|| {});
        let wait = Duration::from_secs(20);
        let song = rx.recv_timeout(wait).unwrap();
        assert_eq!(song, Some(PathBuf::from("C:\\a song.mp3")));
        assert!(first(&dir, None).is_none());
        assert_eq!(rx.recv_timeout(wait).unwrap(), None);
        assert!(first(&other, None).is_some(), "another folder is free");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
