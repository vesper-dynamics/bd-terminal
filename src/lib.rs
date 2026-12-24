//! Unix terminal leases and single-byte input without read-ahead.
#![deny(missing_docs)]
mod events;
mod options;
mod runtime;
pub use events::{Gesture, Modifiers, Mouse};
#[cfg(feature = "clipboard")]
pub use options::clipboard;
pub use options::{Capabilities, Options, link};
pub use runtime::{Event, Terminal, Virtual};
#[cfg(feature = "graphics")]
mod graphics;
mod input;
mod overlay;
#[cfg(feature = "graphics")]
pub use graphics::{Graphic, cell_pixels};
mod screen;
pub use input::Key;
pub use overlay::Overlay;
pub use screen::{Cursor, Screen};
#[cfg(all(feature = "signals", target_os = "linux"))]
pub mod signals;
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    termios::*,
};
use std::io::{self, Write, stderr, stdin};
use std::sync::atomic::{AtomicBool, Ordering};

// Nested leases would restore the wrong snapshot on an out-of-order drop.
static TAKEN: AtomicBool = AtomicBool::new(false);

struct Owner;

impl Owner {
    fn claim() -> io::Result<Self> {
        TAKEN
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map(|_| Self)
            .map_err(|_| io::ErrorKind::WouldBlock.into())
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        TAKEN.store(false, Ordering::Release);
    }
}

/// Exclusive ownership of stdin modes and stderr display until dropped.
/// Drop before transferring the terminal to a child or external editor.
pub struct Lease {
    display: std::sync::Arc<std::sync::Mutex<overlay::State>>,
    _owner: Owner,
    saved: Termios,
    kitty: bool,
    mouse: bool,
    custom_cursor: bool,
}

/// Detect modern terminals that natively support Kitty keyboard disambiguation
/// and OSC 133 semantic prompt markers without multiplexer interference.
pub fn detect_modern() -> bool {
    if std::env::var_os("NO_COLOR").is_some()
        || std::env::var_os("TMUX").is_some()
        || std::env::var_os("STY").is_some()
    {
        return false;
    }
    if std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
        || std::env::var_os("KITTY_WINDOW_ID").is_some()
    {
        return true;
    }
    matches!(
        std::env::var("TERM_PROGRAM").ok().as_deref(),
        Some("ghostty" | "WezTerm" | "foot" | "kitty")
    )
}

impl Lease {
    /// Acquire raw input, enable bracketed paste and start a fresh prompt.
    /// An existing lease fails immediately, including on another thread.
    pub fn acquire(kitty: bool, mouse: bool) -> io::Result<Self> {
        let lease = Self::raw(kitty, mouse)?;
        lease.begin_prompt()?;
        Ok(lease)
    }

    fn raw(kitty: bool, mouse: bool) -> io::Result<Self> {
        let owner = Owner::claim()?;
        let saved = tcgetattr(stdin())?;
        let mut raw = saved.clone();
        raw.make_raw();
        tcsetattr(stdin(), OptionalActions::Now, &raw)?;
        Ok(Self {
            _owner: owner,
            display: Default::default(),
            saved,
            kitty,
            mouse,
            custom_cursor: false,
        })
    }

    fn begin_prompt(&self) -> io::Result<()> {
        if self.mouse {
            emit("\x1b[?1006h\x1b[?1000h")?;
        }
        if self.kitty {
            emit("\x1b[>1u")?;
        }
        // If the last program left a partial line, force a wrap before a
        // redraw can erase its output. At column zero the padding ends at
        // the right margin and CR cancels delayed wrap without scrolling.
        let padding = " ".repeat(cols().saturating_sub(1));
        emit(&format!(
            "\x1b[?2004h\x1b[?2026h\x1b[7m%\x1b[0m{padding}\r\x1b[K\x1b[?2026l"
        ))?;
        Ok(())
    }
    /// Restore the default cursor on drop if the host changed its shape.
    pub fn track_cursor(&mut self, custom: bool) {
        self.custom_cursor = custom;
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.revoke();
        if self.custom_cursor {
            let _ = emit("\x1b[0 q");
        }
        if self.mouse {
            let _ = emit("\x1b[?1000l\x1b[?1006l");
        }
        if self.kitty {
            let _ = emit("\x1b[<u");
        }
        let _ = emit("\x1b[?2004l\x1b[?25h\x1b[0m");
        let _ = tcsetattr(stdin(), OptionalActions::Now, &self.saved);
    }
}

/// Write trusted terminal controls to stderr and flush the frame.
pub fn emit(s: &str) -> io::Result<()> {
    let mut out = stderr().lock();
    out.write_all(s.as_bytes())?;
    out.flush()
}

/// Current row count, falling back to 24 for unknown sizes.
pub fn rows() -> usize {
    tcgetwinsize(stderr())
        .map(|size| size.ws_row as usize)
        .ok()
        .filter(|&n| n > 0)
        .unwrap_or(24)
}

/// Current column count, falling back to 80 for unknown sizes.
pub fn cols() -> usize {
    tcgetwinsize(stderr())
        .map(|size| size.ws_col as usize)
        .ok()
        .filter(|&n| n > 0)
        .unwrap_or(80)
}

/// Wait up to the given milliseconds for input. Interrupted polls yield false.
pub fn ready(ms: i64) -> io::Result<bool> {
    if ms < 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let input = stdin();
    let mut fds = [PollFd::new(&input, PollFlags::IN)];
    let timeout = Timespec {
        tv_sec: ms / 1000,
        tv_nsec: (ms % 1000) * 1_000_000,
    };
    match poll(&mut fds, Some(&timeout)) {
        Err(rustix::io::Errno::INTR) => Ok(false),
        result => Ok(result? != 0),
    }
}

/// Read exactly one input byte, retrying interruptions and reporting EOF.
pub fn byte() -> io::Result<u8> {
    let mut data = [0];
    loop {
        match rustix::io::read(stdin(), &mut data) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => return Ok(data[0]),
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ownership_is_exclusive_and_released_on_unwind() {
        let failed = std::panic::catch_unwind(|| {
            let _guard = Owner::claim().unwrap();
            assert!(matches!(Owner::claim(), Err(e) if e.kind() == io::ErrorKind::WouldBlock));
            panic!("simulated host failure");
        });
        assert!(failed.is_err());
        assert!(Owner::claim().is_ok());
    }

    #[test]
    fn negative_deadlines_never_block() {
        assert_eq!(ready(-1).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }
}
