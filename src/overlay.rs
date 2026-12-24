//! A temporary display under a prompt lease. No input decoder or mode lease.
use crate::{Lease, emit, screen::diff};
use std::{
    io,
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(crate) enum State {
    #[default]
    Idle,
    Active,
    #[cfg(feature = "graphics")]
    Graphic(u32),
    Closed,
}
type Shared = Arc<Mutex<State>>;
pub(super) fn leave(
    state: &mut State,
    write: impl FnOnce(&str) -> io::Result<()>,
) -> io::Result<()> {
    #[cfg(feature = "graphics")]
    if let State::Graphic(id) = *state {
        write(&format!(
            "\x1b[?2026h{}\x1b[?25h\x1b[?2026l",
            crate::graphics::erase(id)
        ))?;
        *state = State::Idle;
        return Ok(());
    }
    if matches!(state, State::Active) {
        write("\x1b[?2026l\x1b[0m\x1b[?1049l\x1b[?25h")?;
        *state = State::Idle;
    }
    Ok(())
}
impl Lease {
    /// Claim one reusable display handle. Dropping the lease revokes it.
    pub fn overlay(&mut self) -> io::Result<Overlay> {
        if Arc::strong_count(&self.display) != 1 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(Overlay {
            shared: self.display.clone(),
            size: (0, 0),
            rows: vec![],
        })
    }
    pub(crate) fn revoke(&mut self) {
        let mut s = self.display.lock().unwrap_or_else(|e| e.into_inner());
        let _ = leave(&mut s, emit);
        *s = State::Closed;
    }
}
/// Nested pages share one handle. Text uses DEC 1049. Graphics require native support.
pub struct Overlay {
    pub(super) shared: Shared,
    size: (usize, usize),
    rows: Vec<String>,
}
impl Overlay {
    /// Present trusted, pre-clipped SGR rows. Return false on a resize race.
    pub fn present(&mut self, size: (usize, usize), rows: &[String]) -> io::Result<bool> {
        self.paint(size, (crate::cols(), crate::rows()), rows, emit)
    }
    fn paint(
        &mut self,
        size: (usize, usize),
        actual: (usize, usize),
        rows: &[String],
        mut write: impl FnMut(&str) -> io::Result<()>,
    ) -> io::Result<bool> {
        let mut state = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*state, State::Closed) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        #[cfg(feature = "graphics")]
        if matches!(*state, State::Graphic(_)) {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        if size != actual {
            self.size = (0, 0);
            return Ok(false);
        }
        let rows = &rows[..rows.len().min(size.1)];
        let reset = self.size != size;
        let frame = diff(&self.rows, rows, reset)?;
        if frame.is_empty() {
            return Ok(true);
        }
        self.size = (0, 0);
        if matches!(*state, State::Idle) {
            *state = State::Active;
            if let Err(e) = write("\x1b[?2026h\x1b[?1049h\x1b[?25l") {
                let _ = leave(&mut state, write);
                return Err(e);
            }
        }
        if let Err(e) = write(&frame) {
            let _ = leave(&mut state, write);
            return Err(e);
        }
        self.rows.resize_with(rows.len(), String::new);
        for (a, b) in self.rows.iter_mut().zip(rows) {
            if a != b {
                a.clone_from(b)
            }
        }
        self.size = size;
        Ok(true)
    }
    /// Force a complete repaint after external writes.
    pub fn invalidate(&mut self) {
        self.size = (0, 0)
    }
    /// Restore the primary display once. The handle remains reusable.
    pub fn close(&mut self) -> io::Result<()> {
        self.invalidate();
        self.rows.clear();
        leave(
            &mut self.shared.lock().unwrap_or_else(|e| e.into_inner()),
            emit,
        )
    }
}
impl Drop for Overlay {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[test]
fn retry_after_partial_frame_reenters_and_repaints() {
    let mut overlay = Overlay {
        shared: Shared::default(),
        size: (0, 0),
        rows: vec![],
    };
    let size = (4, 1);
    let rows = ["full".to_string()];
    let mut trace = String::new();
    let failed = overlay.paint(size, size, &rows, |s| {
        trace.push_str(s);
        if s.contains("full") {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    });
    assert!(failed.is_err());
    assert!(trace.contains("\x1b[?1049l"));
    trace.clear();
    let mut sink = |s: &str| {
        trace.push_str(s);
        Ok(())
    };
    assert!(overlay.paint(size, size, &rows, &mut sink).unwrap());
    assert!(overlay.paint(size, size, &rows, &mut sink).unwrap());
    assert!(!overlay.paint(size, (2, 1), &rows, &mut sink).unwrap());
    assert!(overlay.paint(size, size, &rows, &mut sink).unwrap());
    leave(&mut overlay.shared.lock().unwrap(), sink).unwrap();
    assert_eq!(trace.matches("full").count(), 2);
    assert_eq!(trace.matches("?1049h").count(), 1);
    assert_eq!(trace.matches("?1049l").count(), 1);
    assert!(!trace.contains('\n'));
    assert!(!trace.contains("[3J"));
}
