//! Exclusive alternate screen, independent of the inline prompt protocol.
use crate::{Key, Lease, cols, emit, input::Decoder, rows};
use std::{
    fmt::Write,
    io::{self, IsTerminal},
};

/// Hardware cursor shape. The application supplies zero-based cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    /// Steady block.
    Block = 2,
    /// Steady underline.
    Underline = 4,
    /// Steady bar.
    Bar = 6,
}
/// Owns the input modes, cursor and alternate display until dropped.
pub struct Screen {
    _lease: Lease,
    options: crate::Options,
    decoder: Decoder,
    size: (usize, usize),
    previous: Vec<String>,
    caret: Option<Option<(usize, usize, Cursor)>>,
}

impl Screen {
    /// Require interactive input and stderr. No output is written to stdout.
    pub fn enter() -> io::Result<Self> {
        Self::with_options(crate::Options::default())
    }

    /// Enable only requested terminal protocols, restoring them on drop.
    pub fn with_options(options: crate::Options) -> io::Result<Self> {
        if !io::stdin().is_terminal()
            || !io::stderr().is_terminal()
            || std::env::var_os("TERM").is_some_and(|v| v == "dumb")
        {
            return Err(io::Error::other(
                "interactive terminal required on stdin and stderr",
            ));
        }
        let screen = Self {
            _lease: Lease::raw(options.kitty, false)?,
            options,
            decoder: Decoder::default(),
            size: (0, 0),
            previous: Vec::new(),
            caret: Some(None),
        };
        emit("\x1b[?1049h\x1b[?25l\x1b[?2004h")?;
        if options.mouse {
            emit("\x1b[?1006h\x1b[?1002h")?;
        }
        if options.focus {
            emit("\x1b[?1004h")?;
        }
        if options.kitty {
            emit("\x1b[>1u")?;
        }
        Ok(screen)
    }

    pub(crate) fn changed_size(&self, size: (usize, usize)) -> bool {
        self.size != size
    }

    /// Current display size in columns and rows.
    pub fn size(&self) -> (usize, usize) {
        (cols(), rows())
    }

    /// Wait for an application key or yield to timers and resize handling.
    pub fn read(&mut self, timeout_ms: u16) -> io::Result<Option<Key>> {
        self.decoder.read(timeout_ms)
    }

    /// Present trusted, pre-clipped, SGR-only rows. Repaint changed rows
    /// together and clear old cells on shrink or geometry changes.
    pub fn draw(&mut self, lines: Vec<String>) -> io::Result<()> {
        self.present_rows(&lines)
    }

    /// Present a borrowed complete image. Only changed rows are copied on success.
    /// Invalidate the shadow after a partial write so a retry repaints the screen.
    pub fn present_rows(&mut self, lines: &[String]) -> io::Result<()> {
        let size = self.size();
        let lines = &lines[..lines.len().min(size.1)];
        let reset = size != self.size;
        let frame = diff(&self.previous, lines, reset)?;
        if frame.is_empty() {
            return Ok(());
        }
        if let Err(e) = emit(&frame) {
            self.invalidate();
            let _ = emit("\x1b[?2026l");
            return Err(e);
        }
        self.size = size;
        self.caret = self.caret.filter(Option::is_none);
        self.previous.resize_with(lines.len(), String::new);
        for (old, new) in self.previous.iter_mut().zip(lines) {
            if old != new {
                old.clone_from(new)
            }
        }
        Ok(())
    }

    /// Force a complete repaint on the next presentation after external output.
    pub fn invalidate(&mut self) {
        self.previous.clear();
        self.caret = None;
        self.size = (0, 0);
    }

    /// Set the cursor after painting. None hides it. Invalid positions do not emit controls.
    pub fn cursor(&mut self, position: Option<(usize, usize, Cursor)>) -> io::Result<()> {
        if self.caret == Some(position) && self.size() == self.size {
            return Ok(());
        }
        self.caret = None;
        self.set_cursor(position)?;
        self.caret = Some(position);
        Ok(())
    }
    fn set_cursor(&mut self, position: Option<(usize, usize, Cursor)>) -> io::Result<()> {
        let Some((x, y, shape)) = position else {
            return emit("\x1b[?25l");
        };
        let (w, h) = self.size();
        if x >= w || y >= h {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self._lease.track_cursor(true);
        emit(&format!(
            "\x1b[{};{}H\x1b[{} q\x1b[?25h",
            y + 1,
            x + 1,
            shape as u8
        ))
    }
}

pub(crate) fn diff(old: &[String], lines: &[String], reset: bool) -> io::Result<String> {
    let mut out = String::new();
    if reset {
        out.push_str("\x1b[2J");
    }
    let old = if reset { &[][..] } else { old };
    for y in 0..lines.len().max(old.len()) {
        if old.get(y) == lines.get(y) {
            continue;
        }
        let text = if let Some(row) = lines.get(y) {
            validate(std::slice::from_ref(row))?;
            row.as_str()
        } else {
            ""
        };
        let _ = write!(out, "\x1b[{};1H\x1b[0m\x1b[2K{text}", y + 1);
    }
    if out.is_empty() {
        return Ok(out);
    }
    Ok(format!("\x1b[?2026h{out}\x1b[0m\x1b[?2026l"))
}

impl Drop for Screen {
    fn drop(&mut self) {
        if self.options.mouse {
            let _ = emit("\x1b[?1002l\x1b[?1006l");
        }
        if self.options.focus {
            let _ = emit("\x1b[?1004l");
        }
        let _ = emit("\x1b[?2026l\x1b[0m\x1b[?1049l");
    }
}

// A frame may change rendition, never position the cursor or send OSC.
pub(crate) fn validate(lines: &[String]) -> io::Result<()> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "only text and SGR allowed in a row",
        )
    };
    for line in lines {
        let mut rest = line.as_str();
        while let Some(i) = rest.find(char::is_control) {
            let seq = rest[i..].strip_prefix("\x1b[").ok_or_else(invalid)?;
            let (style, tail) = seq.split_once('m').ok_or_else(invalid)?;
            if !style.bytes().all(|c| c.is_ascii_digit() || c == b';') {
                return Err(invalid());
            }
            rest = tail;
        }
    }
    Ok(())
}

#[test]
fn no_idle_output_and_no_partial_invalid_frames() {
    let a = ["one".into(), "two".into()];
    assert!(diff(&a, &a, false).unwrap().is_empty());
    let out = diff(&a, &a[..1], false).unwrap();
    assert!(out.contains("[2;1H") && !out.contains("one"));
    assert!(diff(&a, &["safe".into(), "\x1b[2J".into()], false).is_err());
    assert!(diff(&a, &a, true).unwrap().contains("one"));
}
