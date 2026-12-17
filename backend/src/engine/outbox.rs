//! The mails sent wait a moment before they leave, so that they can be taken back.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The longest wait for the mails leaving when the program ends.
const LAST: Duration = Duration::from_secs(90);

#[derive(Default)]
pub struct Outbox { state: Mutex<State>, changed: Condvar }

#[derive(Default)]
struct State {
    last: u64,
    waiting: Vec<u64>,
    leaving: usize,
    /// The program ends: nothing waits any more.
    hurry: bool,
    failed: bool,
}

impl Outbox {
    fn state(&self) -> MutexGuard<'_, State> { self.state.lock().unwrap_or_else(PoisonError::into_inner) }

    /// A mail about to leave: its ticket.
    pub fn enter(&self) -> u64 {
        let mut s = self.state();
        s.last += 1;
        let ticket = s.last;
        s.waiting.push(ticket);
        ticket
    }

    /// Until the mail is to leave; false when it was taken back. Once it has left, or not, `left` says so.
    pub fn wait(&self, ticket: u64, delay: Duration) -> bool {
        let end = Instant::now() + delay;
        let mut s = self.state();
        loop {
            if !s.waiting.contains(&ticket) { return false; }
            let rest = end.saturating_duration_since(Instant::now());
            if s.hurry || rest.is_zero() {
                s.waiting.retain(|t| *t != ticket);
                s.leaving += 1;
                return true;
            }
            s = self.changed.wait_timeout(s, rest).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    pub fn left(&self, well: bool) {
        let mut s = self.state();
        s.leaving -= 1;
        s.failed |= s.hurry && !well;
        self.changed.notify_all();
    }

    /// The mail does not leave; false when it already did.
    pub fn take_back(&self, ticket: u64) -> bool {
        let mut s = self.state();
        let there = s.waiting.contains(&ticket);
        s.waiting.retain(|t| *t != ticket);
        self.changed.notify_all();
        there
    }

    #[cfg(test)]
    pub fn waits(&self) -> bool { !self.state().waiting.is_empty() }

    /// All of them sent now; false when one could not be.
    pub fn flush(&self) -> bool {
        let mut s = self.state();
        s.hurry = true;
        self.changed.notify_all();
        let (s, late) = self.changed.wait_timeout_while(s, LAST, |s| s.leaving > 0 || !s.waiting.is_empty()).unwrap_or_else(PoisonError::into_inner);
        !s.failed && !late.timed_out()
    }
}
