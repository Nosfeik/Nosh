//! Waits for several things at once.

use std::os::fd::RawFd;
use std::time::Duration;

/// Which of them have something to read. One that is -1 never does.
pub fn poll<const N: usize>(fds: [RawFd; N], wait: Option<Duration>) -> [bool; N] {
    let mut list = fds.map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    // Rounded up: waking a moment early would only be to wait again.
    let wait = wait.map_or(-1, |w| w.as_micros().div_ceil(1000).min(60_000) as i32);
    // SAFETY: a list of valid entries, as long as said.
    let ready = unsafe { libc::poll(list.as_mut_ptr(), N as libc::nfds_t, wait) };
    list.map(|entry| ready > 0 && entry.revents != 0)
}
