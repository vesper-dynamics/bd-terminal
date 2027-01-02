//! One foreground event loop: signals, redraws, suspension and terminal handoff.
//!
//! The application keeps its state, drawing and decisions. The runner owns the
//! terminal and releases it on exit, termination, suspension and handoff.
use crate::{
    Event, Options, Screen, Terminal,
    signals::{Signal, Signals},
};
use std::{io, time::Duration};

/// What the runner does after the application handles an event or a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Nothing visible changed.
    Idle,
    /// Render before waiting for the next event.
    Redraw,
    /// Restore the terminal and stop the process until it is continued.
    Suspend,
    /// Release the terminal and signals, then call [`Interactive::handoff`].
    Handoff,
    /// Restore the terminal and return [`Exit::Finished`].
    Exit,
}

/// Why the loop ended. The terminal is already restored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// The application asked to exit.
    Finished,
    /// A termination signal arrived.
    Terminated(Signal),
}

impl Exit {
    /// Conventional process status: zero, or 128 plus the signal number.
    pub fn code(self) -> u8 {
        match self {
            Self::Finished => 0,
            Self::Terminated(signal) => 128 + signal as u8,
        }
    }
}

/// A full-screen application driven by [`run`].
pub trait Interactive {
    /// Draw the current state as clipped, SGR-only rows. Called for the first
    /// frame, after [`Flow::Redraw`], a resize, a resume or a handoff.
    fn render(&mut self, size: (usize, usize)) -> io::Result<&[String]>;

    /// Handle decoded input, a new size or a resume. [`Event::Tick`] is never
    /// delivered. A resize or resume always redraws.
    fn handle(&mut self, event: Event, size: (usize, usize)) -> io::Result<Flow>;

    /// Advance timers once per turn, before rendering. Sustained input cannot
    /// postpone this call.
    fn update(&mut self) -> io::Result<Flow> {
        Ok(Flow::Idle)
    }

    /// Longest wait for input before the next turn. This also bounds how soon
    /// signals and resizes are noticed.
    fn wait(&self) -> Duration {
        Duration::from_millis(80)
    }

    /// Run a child process or another terminal owner. The terminal is restored
    /// and signals have their previous disposition until this returns.
    fn handoff(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Own the terminal until the application exits or a signal terminates it.
/// Only use on the sole thread of a program. Every error restores the terminal.
pub fn run(app: &mut impl Interactive, options: Options) -> io::Result<Exit> {
    drive(app, &mut Foreground::open(options)?)
}

/// Terminal ownership as seen by the loop, separate so tests need no device.
trait Host {
    type Terminal: Terminal;
    fn terminal(&mut self) -> io::Result<&mut Self::Terminal>;
    fn signal(&mut self) -> io::Result<Option<Signal>>;
    fn suspend(&mut self) -> io::Result<()>;
    fn handoff(&mut self, work: impl FnOnce() -> io::Result<()>) -> io::Result<()>;
}

// Field order matters: the screen is restored before the signal mask.
struct Foreground {
    screen: Option<Screen>,
    signals: Option<Signals>,
    options: Options,
}

impl Foreground {
    fn open(options: Options) -> io::Result<Self> {
        let signals = Some(Signals::open()?);
        Ok(Self {
            screen: Some(Screen::open(options)?),
            signals,
            options,
        })
    }
}

fn released() -> io::Error {
    io::Error::other("the terminal has been released")
}

impl Host for Foreground {
    type Terminal = Screen;

    fn terminal(&mut self) -> io::Result<&mut Screen> {
        self.screen.as_mut().ok_or_else(released)
    }

    fn signal(&mut self) -> io::Result<Option<Signal>> {
        self.signals.as_ref().ok_or_else(released)?.poll()
    }

    fn suspend(&mut self) -> io::Result<()> {
        self.screen = None;
        self.signals.as_ref().ok_or_else(released)?.suspend()?;
        self.screen = Some(Screen::open(self.options)?);
        Ok(())
    }

    fn handoff(&mut self, work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        self.screen = None;
        self.signals = None;
        work()?;
        *self = Self::open(self.options)?;
        Ok(())
    }
}

fn drive(app: &mut impl Interactive, host: &mut impl Host) -> io::Result<Exit> {
    let mut drawn = None;
    loop {
        let mut flow = app.update()?;
        let size = host.terminal()?.size();
        if drawn.is_some_and(|previous| previous != size) {
            drawn = None;
            flow = merge(flow, app.handle(Event::Resize(size.0, size.1), size)?);
        }
        if !matches!(flow, Flow::Idle | Flow::Redraw) {
            if apply(flow, app, host, &mut drawn)? {
                return Ok(Exit::Finished);
            }
            continue;
        }
        if flow == Flow::Redraw || drawn.is_none() {
            host.terminal()?.present(app.render(size)?)?;
            drawn = Some(size);
        }

        let flow = match host.signal()? {
            Some(Signal::SIGTSTP) => Flow::Suspend,
            Some(signal) => return Ok(Exit::Terminated(signal)),
            None => match host.terminal()?.read(app.wait())? {
                // The next turn compares geometry and reports a change once.
                Event::Tick | Event::Resize(..) => Flow::Idle,
                event => app.handle(event, size)?,
            },
        };
        if apply(flow, app, host, &mut drawn)? {
            return Ok(Exit::Finished);
        }
    }
}

/// A request to leave or release the screen outranks a redraw.
fn merge(first: Flow, second: Flow) -> Flow {
    match (first, second) {
        (Flow::Idle, flow) | (flow, Flow::Idle) | (Flow::Redraw, flow) => flow,
        (flow, _) => flow,
    }
}

/// Carry out a request. Returns true once the application is finished.
fn apply(
    flow: Flow,
    app: &mut impl Interactive,
    host: &mut impl Host,
    drawn: &mut Option<(usize, usize)>,
) -> io::Result<bool> {
    match flow {
        Flow::Idle => {}
        Flow::Redraw => *drawn = None,
        Flow::Exit => return Ok(true),
        Flow::Suspend => {
            host.suspend()?;
            *drawn = None;
            let size = host.terminal()?.size();
            return match app.handle(Event::Resume, size)? {
                Flow::Exit => Ok(true),
                _ => Ok(false),
            };
        }
        Flow::Handoff => {
            host.handoff(|| app.handoff())?;
            *drawn = None;
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Key, Virtual};
    use std::collections::VecDeque;

    struct Script {
        terminal: Virtual,
        signals: VecDeque<Option<Signal>>,
        log: Vec<&'static str>,
    }

    impl Host for Script {
        type Terminal = Virtual;
        fn terminal(&mut self) -> io::Result<&mut Virtual> {
            Ok(&mut self.terminal)
        }
        fn signal(&mut self) -> io::Result<Option<Signal>> {
            Ok(self.signals.pop_front().flatten())
        }
        fn suspend(&mut self) -> io::Result<()> {
            self.log.push("suspend");
            Ok(())
        }
        fn handoff(&mut self, work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
            self.log.push("release");
            work()?;
            self.log.push("reopen");
            Ok(())
        }
    }

    #[derive(Default)]
    struct App {
        rows: Vec<String>,
        frames: usize,
        turns: usize,
        handoffs: usize,
        events: Vec<Event>,
    }

    impl Interactive for App {
        fn render(&mut self, size: (usize, usize)) -> io::Result<&[String]> {
            self.frames += 1;
            self.rows = vec![format!("{} {}x{}", self.frames, size.0, size.1)];
            Ok(&self.rows)
        }
        fn update(&mut self) -> io::Result<Flow> {
            self.turns += 1;
            Ok(Flow::Idle)
        }
        fn handle(&mut self, event: Event, _: (usize, usize)) -> io::Result<Flow> {
            let flow = match &event {
                Event::Input(Key::Char('d')) => Flow::Redraw,
                Event::Input(Key::Char('h')) => Flow::Handoff,
                Event::Input(Key::Char('q')) => Flow::Exit,
                _ => Flow::Idle,
            };
            self.events.push(event);
            Ok(flow)
        }
        fn handoff(&mut self) -> io::Result<()> {
            self.handoffs += 1;
            Ok(())
        }
    }

    fn script(events: Vec<Event>, signals: Vec<Option<Signal>>) -> Script {
        let mut terminal = Virtual::new(20, 4);
        for event in events {
            terminal.push(event);
        }
        Script {
            terminal,
            signals: signals.into(),
            log: vec![],
        }
    }

    #[test]
    fn idle_turns_update_without_redrawing() {
        let key = |c| Event::Input(Key::Char(c));
        let mut host = script(
            vec![Event::Tick, key('x'), key('d'), Event::Tick, key('q')],
            vec![],
        );
        let mut app = App::default();
        assert_eq!(drive(&mut app, &mut host).unwrap(), Exit::Finished);
        assert_eq!((app.frames, app.turns), (2, 5));
        assert!(!app.events.contains(&Event::Tick));
    }

    #[test]
    fn a_resize_is_reported_once_and_always_redraws() {
        let mut host = script(
            vec![
                Event::Resize(30, 5),
                Event::Tick,
                Event::Input(Key::Char('q')),
            ],
            vec![],
        );
        let mut app = App::default();
        drive(&mut app, &mut host).unwrap();
        assert_eq!(app.events[0], Event::Resize(30, 5));
        assert_eq!(app.events.len(), 2);
        assert_eq!(host.terminal.frame(), ["2 30x5"]);
    }

    #[test]
    fn suspension_and_handoff_release_then_repaint() {
        let mut host = script(
            vec![Event::Input(Key::Char('h')), Event::Input(Key::Char('q'))],
            vec![Some(Signal::SIGTSTP)],
        );
        let mut app = App::default();
        drive(&mut app, &mut host).unwrap();
        assert_eq!(host.log, ["suspend", "release", "reopen"]);
        assert_eq!(app.events[0], Event::Resume);
        assert_eq!((app.frames, app.handoffs), (3, 1));
    }

    #[test]
    fn termination_outranks_queued_input() {
        let mut host = script(
            vec![Event::Input(Key::Char('d'))],
            vec![Some(Signal::SIGTERM)],
        );
        let mut app = App::default();
        let exit = drive(&mut app, &mut host).unwrap();
        assert_eq!(exit, Exit::Terminated(Signal::SIGTERM));
        assert_eq!(exit.code(), 143);
        assert!(app.events.is_empty());
    }
}
