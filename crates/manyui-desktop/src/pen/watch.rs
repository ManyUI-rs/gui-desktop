// SPDX-FileCopyrightText: 2026 Sébastien Celles
// SPDX-License-Identifier: MIT

//! The pen's reader thread, without Wayland: it blocks on the socket,
//! reads it and ends when asked or on the first error, which it keeps for
//! the window. Waking the event loop is the waker's job ([`waker`]): the
//! queue the thread's reads fill calls it.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Wake, Waker};
use std::thread::{self, JoinHandle};

/// What the reader thread blocks on: the window's Wayland socket, or a
/// test's fake.
pub(crate) trait Socket: Send + 'static {
    /// Block until the socket was read and what it held was sorted into
    /// its queues. `Ok(false)` once the thread is asked to stop.
    ///
    /// # Errors
    ///
    /// The socket cannot be read: the thread ends.
    fn read(&mut self) -> io::Result<bool>;
}

/// A [`Waker`] that calls `wake`, from whichever thread wakes it.
pub(crate) fn waker(wake: Box<dyn Fn() + Send + Sync>) -> Waker {
    Waker::from(Arc::new(Call(wake)))
}

struct Call(Box<dyn Fn() + Send + Sync>);

impl Wake for Call {
    fn wake(self: Arc<Self>) {
        (self.0)();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        (self.0)();
    }
}

/// The reader thread.
pub(crate) struct Watch {
    thread: Option<JoinHandle<()>>,
    failure: Arc<Mutex<Option<io::Error>>>,
}

impl Watch {
    /// Start reading `socket` on a thread of its own. On an error the
    /// thread keeps it, wakes `waker` so that the window takes it
    /// ([`Self::failure`]) and ends: it never retries.
    ///
    /// # Errors
    ///
    /// The thread cannot be started.
    pub fn spawn(mut socket: impl Socket, waker: Waker) -> io::Result<Self> {
        let failure = Arc::new(Mutex::new(None));
        let kept = Arc::clone(&failure);
        let thread = thread::Builder::new()
            .name("manyui-pen".into())
            .spawn(move || loop {
                match socket.read() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(error) => {
                        *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
                        waker.wake_by_ref();
                        break;
                    }
                }
            })?;
        Ok(Self {
            thread: Some(thread),
            failure,
        })
    }

    /// The error the thread ended on, given once.
    pub fn failure(&self) -> Option<io::Error> {
        self.failure
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Wait for the thread to end, once its socket was asked to stop.
    pub fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            // A panic in the thread is not the window's: pen input ends.
            let _ = thread.join();
        }
    }
}
