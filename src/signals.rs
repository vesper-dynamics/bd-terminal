//! Optional Linux signal handling for single-threaded foreground applications.
//! Install before raw mode. Drop the screen before stopping or terminating.
pub use nix::sys::signal::Signal;
use nix::sys::{
    signal::{SigSet, SigmaskHow, raise},
    signalfd::{SfdFlags, SignalFd},
};
use std::{io, marker::PhantomData, rc::Rc};

/// The caller's thread owns its signal mask and must also restore it.
pub struct Signals {
    fd: SignalFd,
    old: SigSet,
    _thread: PhantomData<Rc<()>>,
}

impl Signals {
    /// Route ordinary termination and suspend requests to the event loop.
    /// Only use on the sole thread of a program with no child processes.
    pub fn install() -> io::Result<Self> {
        let mut set = SigSet::empty();
        for signal in [
            Signal::SIGINT,
            Signal::SIGTERM,
            Signal::SIGHUP,
            Signal::SIGQUIT,
            Signal::SIGTSTP,
        ] {
            set.add(signal);
        }
        let fd = SignalFd::with_flags(&set, SfdFlags::SFD_NONBLOCK | SfdFlags::SFD_CLOEXEC)?;
        let old = set.thread_swap_mask(SigmaskHow::SIG_BLOCK)?;
        Ok(Self {
            fd,
            old,
            _thread: PhantomData,
        })
    }

    /// Poll without blocking. Stop requests are distinct from termination.
    pub fn poll(&self) -> io::Result<Option<Signal>> {
        Ok(self
            .fd
            .read_signal()?
            .map(|event| Signal::try_from(event.ssi_signo as i32))
            .transpose()?)
    }

    /// Suspend after restoring the terminal. Returns upon continuation.
    pub fn suspend(&self) -> io::Result<()> {
        Ok(raise(Signal::SIGSTOP)?)
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        let _ = self.old.thread_set_mask();
    }
}
