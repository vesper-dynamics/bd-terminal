//! A common frame and event interface for real and deterministic terminals.
use crate::{Key, Screen};
use std::{collections::VecDeque, io, time::Duration};

/// One event per dispatch. Timers never manufacture keystrokes.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// Decoded key, focus, mouse or paste.
    Input(Key),
    /// New columns and rows.
    Resize(usize, usize),
    /// Timeout expired or poll was interrupted.
    Tick,
    /// The process continued after a suspension and owns the terminal again.
    /// Reported by [`runner::run`](crate::runner::run), never by a terminal.
    Resume,
}

/// The application owns state and decides when to redraw.
pub trait Terminal {
    /// Geometry in cells.
    fn size(&self) -> (usize, usize);
    /// Wait at most the requested time, plus escape disambiguation.
    fn read(&mut self, timeout: Duration) -> io::Result<Event>;
    /// Present a pre-clipped, SGR-only frame.
    fn present(&mut self, rows: &[String]) -> io::Result<()>;
}

impl Terminal for Screen {
    fn size(&self) -> (usize, usize) {
        Screen::size(self)
    }
    fn read(&mut self, timeout: Duration) -> io::Result<Event> {
        let before = self.size();
        if let Some(k) = self.decoder.read(timeout)? {
            return Ok(Event::Input(k));
        }
        let (w, h) = self.size();
        if before != (w, h) || self.changed_size((w, h)) {
            return Ok(Event::Resize(w, h));
        }
        Ok(Event::Tick)
    }
    fn present(&mut self, rows: &[String]) -> io::Result<()> {
        Screen::present(self, rows)
    }
}

/// Headless event queue and latest frame. No real clock or process I/O.
#[derive(Default)]
pub struct Virtual {
    size: (usize, usize),
    events: VecDeque<Event>,
    frame: Vec<String>,
    elapsed: Duration,
}

impl Virtual {
    /// Create a terminal at a known size.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            size: (width, height),
            ..Default::default()
        }
    }
    /// Queue a synthetic event.
    pub fn push(&mut self, event: Event) {
        self.events.push_back(event);
    }
    /// Latest submitted rows.
    pub fn frame(&self) -> &[String] {
        &self.frame
    }
    /// Synthetic time advanced on idle ticks.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }
}

impl Terminal for Virtual {
    fn size(&self) -> (usize, usize) {
        self.size
    }
    fn read(&mut self, timeout: Duration) -> io::Result<Event> {
        let event = self.events.pop_front().unwrap_or(Event::Tick);
        match event {
            Event::Resize(w, h) => self.size = (w, h),
            Event::Tick => self.elapsed = self.elapsed.saturating_add(timeout),
            _ => {}
        }
        Ok(event)
    }
    fn present(&mut self, rows: &[String]) -> io::Result<()> {
        crate::screen::validate(rows)?;
        self.frame = rows[..rows.len().min(self.size.1)].to_vec();
        Ok(())
    }
}

#[test]
fn virtual_time_resize_and_frame_isolation() {
    let wait = Duration::from_millis(12);
    let mut term = Virtual::new(80, 24);
    term.push(Event::Resize(10, 1));
    assert_eq!(term.read(wait).unwrap(), Event::Resize(10, 1));
    term.present(&["\x1b[1mOK".into(), "extra".into()]).unwrap();
    assert!(term.present(&["\x1b[2J".into()]).is_err());
    assert_eq!(term.frame(), ["\x1b[1mOK"]);
    assert_eq!(term.read(wait).unwrap(), Event::Tick);
    assert_eq!(term.elapsed(), wait);
}
