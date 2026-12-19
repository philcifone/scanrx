//! A lock that outlives a crash. A thread that panics while holding a
//! std `Mutex` poisons it, and every later `lock().unwrap()` panics too:
//! one failed render would stop the scanner's status, the settings or the
//! open files for good, until the server restarts. The data under these
//! locks is always left whole between statements (a value swapped in, a
//! map entry put or taken), so after a panic it is still sound to use:
//! `grab` takes the lock, poisoned or not.

use std::sync::{Mutex, MutexGuard};

pub trait Grab<T> {
    /// The lock, as `lock()`, recovering it if a panic poisoned it.
    fn grab(&self) -> MutexGuard<'_, T>;
}

impl<T> Grab<T> for Mutex<T> {
    fn grab(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poisoned_lock_still_opens() {
        let m = std::sync::Arc::new(Mutex::new(1));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _held = m2.grab();
            panic!("a render fails while holding the lock");
        })
        .join();
        assert!(m.lock().is_err(), "poisoned");
        *m.grab() += 1;
        assert_eq!(*m.grab(), 2);
    }
}
