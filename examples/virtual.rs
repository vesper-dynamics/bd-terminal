//! Deterministic input without taking a terminal lease.
use bd_terminal::{Event, Key, Terminal, Virtual};
use std::time::Duration;

fn main() -> std::io::Result<()> {
    let mut terminal = Virtual::new(40, 12);
    terminal.push(Event::Input(Key::Paste("q".into())));
    if let Event::Input(Key::Paste(text)) = terminal.read(Duration::ZERO)? {
        terminal.present(&[text])?;
    }
    assert_eq!(terminal.frame(), &["q"]);
    assert_eq!(terminal.read(Duration::from_millis(10))?, Event::Tick);
    Ok(())
}
