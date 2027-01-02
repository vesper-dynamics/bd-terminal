//! A full-screen counter on the shared loop: any key counts, q exits.
use bd_terminal::{
    Event, Key, Options,
    runner::{Flow, Interactive, run},
};
use std::io;

#[derive(Default)]
struct Counter {
    keys: usize,
    rows: Vec<String>,
}

impl Interactive for Counter {
    fn render(&mut self, _: (usize, usize)) -> io::Result<&[String]> {
        self.rows = vec![format!("{} keys - q exits", self.keys)];
        Ok(&self.rows)
    }

    fn handle(&mut self, event: Event, _: (usize, usize)) -> io::Result<Flow> {
        Ok(match event {
            Event::Input(Key::Char('q') | Key::Ctrl(3)) => Flow::Exit,
            Event::Input(Key::Ctrl(26)) => Flow::Suspend,
            Event::Input(_) => {
                self.keys += 1;
                Flow::Redraw
            }
            _ => Flow::Idle,
        })
    }
}

fn main() -> io::Result<std::process::ExitCode> {
    Ok(run(&mut Counter::default(), Options::default())?
        .code()
        .into())
}
