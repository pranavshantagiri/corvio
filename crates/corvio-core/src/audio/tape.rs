//! Takes in the microphone on a thread of its own, so that a recording goes
//! on while the window is minimised and gets no frames.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub struct Tape {
    stop: Arc<AtomicBool>,
    new: Arc<Mutex<Vec<f32>>>,
    thread: Option<JoinHandle<rtrb::Consumer<f32>>>,
}

impl Tape {
    /// `keep` gets every sample too, on the tape's thread.
    pub fn start(
        mut rx: rtrb::Consumer<f32>,
        mut keep: impl FnMut(&[f32]) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let new = Arc::new(Mutex::new(Vec::new()));
        let (end, all) = (stop.clone(), new.clone());
        let thread = std::thread::spawn(move || loop {
            // Asked first, so that what came before the stop is taken in.
            let last = end.load(Ordering::Acquire);
            let n = rx.slots();
            if let Ok(chunk) = rx.read_chunk(n) {
                let (a, b) = chunk.as_slices();
                {
                    let mut all = all.lock().unwrap();
                    all.extend_from_slice(a);
                    all.extend_from_slice(b);
                }
                keep(a);
                keep(b);
                chunk.commit_all();
            }
            if last {
                return rx;
            }
            std::thread::sleep(Duration::from_millis(15));
        });
        Self {
            stop,
            new,
            thread: Some(thread),
        }
    }

    /// Move what has come since the last time into `out`.
    pub fn take(&self, out: &mut Vec<f32>) {
        out.append(&mut self.new.lock().unwrap());
    }

    /// End it, and move the rest into `out`. Gives the microphone back.
    pub fn end(mut self, out: &mut Vec<f32>) -> Option<rtrb::Consumer<f32>> {
        self.stop.store(true, Ordering::Release);
        let rx = self.thread.take().and_then(|t| t.join().ok());
        self.take(out);
        rx
    }
}

impl Drop for Tape {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_missed_or_doubled() {
        // The ring holds a tenth of it all.
        let (mut tx, rx) = rtrb::RingBuffer::new(2000);
        let kept = Arc::new(Mutex::new(Vec::new()));
        let k = kept.clone();
        let tape = Tape::start(rx, move |x| k.lock().unwrap().extend_from_slice(x));
        let mut out = Vec::new();
        for i in 0..20_000 {
            while tx.push(i as f32).is_err() {
                std::thread::sleep(Duration::from_millis(1));
            }
            if i == 9000 {
                tape.take(&mut out);
            }
        }
        assert!(tape.end(&mut out).is_some());
        assert!(out.iter().enumerate().all(|(i, x)| *x == i as f32));
        assert_eq!((out.len(), &out), (20_000, &*kept.lock().unwrap()));
    }
}
