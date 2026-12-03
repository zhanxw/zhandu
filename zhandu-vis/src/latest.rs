//! One replaceable pending request, rather than a FIFO that rejects new input.
use std::sync::{Condvar, Mutex};
pub struct Latest<T> {
    state: Mutex<(Option<T>, bool)>,
    ready: Condvar,
}
impl<T> Latest<T> {
    pub fn new() -> Self {
        Self {
            state: Mutex::new((None, false)),
            ready: Condvar::new(),
        }
    }
    pub fn replace(&self, value: T) {
        let mut s = self.state.lock().unwrap();
        if !s.1 {
            s.0 = Some(value);
            self.ready.notify_one();
        }
    }
    pub fn recv(&self) -> Option<T> {
        let mut s = self.state.lock().unwrap();
        loop {
            if s.1 {
                return None;
            }
            if let Some(v) = s.0.take() {
                return Some(v);
            }
            s = self.ready.wait(s).unwrap();
        }
    }
    pub fn try_recv(&self) -> Option<T> {
        self.state.lock().unwrap().0.take()
    }
    pub fn close(&self) {
        let mut s = self.state.lock().unwrap();
        s.0 = None;
        s.1 = true;
        self.ready.notify_all();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newest_request_replaces_pending_work() {
        let q = Latest::new();
        q.replace(1);
        assert_eq!(q.recv(), Some(1));
        for n in 2..10000 {
            q.replace(n);
        }
        assert_eq!(q.recv(), Some(9999));
        q.replace(10000);
        q.close();
        assert_eq!(q.recv(), None);
    }
}
