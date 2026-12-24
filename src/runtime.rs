//! A common frame and event interface for real and deterministic terminals.
use crate::{Key, Screen};
use std::{collections::VecDeque, io};

/// One event per dispatch. Timers never manufacture keystrokes.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// Decoded key, focus, mouse or paste.
    Input(Key),
    /// New columns and rows.
    Resize(usize, usize),
    /// Timeout expired or poll was interrupted.
    Tick,
}

/// The application owns state and decides when to redraw.
pub trait Terminal {
    /// Geometry in cells.
    fn size(&self) -> (usize, usize);
    /// Wait at most the requested milliseconds, plus escape disambiguation.
    fn next(&mut self, timeout_ms: u16) -> io::Result<Event>;
    /// Present a pre-clipped, SGR-only frame.
    fn present(&mut self, rows: Vec<String>) -> io::Result<()>;
}

impl Terminal for Screen {
    fn size(&self) -> (usize, usize) {
        Screen::size(self)
    }
    fn next(&mut self, timeout_ms: u16) -> io::Result<Event> {
        let before = self.size();
        if let Some(k) = self.read(timeout_ms)? {
            return Ok(Event::Input(k));
        }
        let (w, h) = self.size();
        if before != (w, h) || self.changed_size((w, h)) {
            return Ok(Event::Resize(w, h));
        }
        Ok(Event::Tick)
    }
    fn present(&mut self, rows: Vec<String>) -> io::Result<()> {
        self.draw(rows)
    }
}

impl Screen {
    /// Await input cooperatively using a host-supplied async timer. There is
    /// no background reader to outlive cancellation or a terminal handoff.
    pub async fn poll_async<F: Future<Output = ()>>(&mut self, wait: F) -> io::Result<Event> {
        let event = self.next(0)?;
        if event != Event::Tick {
            return Ok(event);
        }
        wait.await;
        self.next(0)
    }
}

/// Headless event queue and latest frame. No real clock or process I/O.
#[derive(Default)]
pub struct Virtual {
    size: (usize, usize),
    events: VecDeque<Event>,
    frame: Vec<String>,
    elapsed: u64,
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
    /// Synthetic milliseconds advanced on idle ticks.
    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed
    }
}

impl Terminal for Virtual {
    fn size(&self) -> (usize, usize) {
        self.size
    }
    fn next(&mut self, timeout_ms: u16) -> io::Result<Event> {
        let event = self.events.pop_front().unwrap_or(Event::Tick);
        match event {
            Event::Resize(w, h) => self.size = (w, h),
            Event::Tick => self.elapsed = self.elapsed.saturating_add(timeout_ms.into()),
            _ => {}
        }
        Ok(event)
    }
    fn present(&mut self, mut rows: Vec<String>) -> io::Result<()> {
        crate::screen::validate(&rows)?;
        rows.truncate(self.size.1);
        self.frame = rows;
        Ok(())
    }
}

#[test]
fn virtual_time_resize_and_frame_isolation() {
    let mut term = Virtual::new(80, 24);
    term.push(Event::Resize(10, 1));
    assert_eq!(term.next(12).unwrap(), Event::Resize(10, 1));
    term.present(vec!["\x1b[1mOK".into(), "extra".into()])
        .unwrap();
    assert!(term.present(vec!["\x1b[2J".into()]).is_err());
    assert_eq!(term.frame(), ["\x1b[1mOK"]);
    assert_eq!(term.next(12).unwrap(), Event::Tick);
    assert_eq!(term.elapsed_ms(), 12);
}
