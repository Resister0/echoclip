//! cloud.json and links.json are read, changed and saved again from several threads (uploads, links, the background
//! sync, the library). Two at once lost one's change - a lost "share only" mark let the server delete the only copy
//! when its link expired (16 Dec 2026, bug hunt C5). `hold()` is taken right before the read and dropped right after
//! the save, so the changes come one after another. The same thread may take it again (a change that calls another,
//! like forgetting a link while the cloud list changes), and one lock for both files means no order to get wrong.
//! Never hold it across network calls or while waiting for another thread.

use std::sync::{Condvar, Mutex};
use std::thread::ThreadId;

static OWNER: Mutex<(Option<ThreadId>, u32)> = Mutex::new((None, 0));
static FREE: Condvar = Condvar::new();

/// one thread at a time from here to the drop
pub struct Held(());

pub fn hold() -> Held {
    let me = std::thread::current().id();
    let mut o = OWNER.lock().unwrap_or_else(|e| e.into_inner());
    while o.0.is_some_and(|t| t != me) {
        o = FREE.wait(o).unwrap_or_else(|e| e.into_inner());
    }
    o.0 = Some(me);
    o.1 += 1;
    Held(())
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut o = OWNER.lock().unwrap_or_else(|e| e.into_inner());
        o.1 -= 1;
        if o.1 == 0 {
            o.0 = None;
            FREE.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::hold;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    #[test]
    fn parallel_cloud_state_updates_keep_both() {
        // a read-change-write on a shared number, by 8 threads at once: none lost
        let n = Arc::new(AtomicU32::new(0));
        let hs: Vec<_> = (0..8).map(|_| {
            let n = n.clone();
            std::thread::spawn(move || {
                for _ in 0..200 {
                    let _h = hold();
                    let v = n.load(Ordering::SeqCst); // read
                    std::thread::yield_now();
                    let _again = hold(); // the same thread takes it again: no deadlock
                    n.store(v + 1, Ordering::SeqCst); // save
                }
            })
        }).collect();
        hs.into_iter().for_each(|h| h.join().unwrap());
        assert_eq!(n.load(Ordering::SeqCst), 1600);
    }
}
