//! Deterministic input without taking a terminal lease.
use bd_terminal::{Event, Key, Terminal, Virtual};

fn main() -> std::io::Result<()> {
    let mut terminal = Virtual::new(40, 12);
    terminal.push(Event::Input(Key::Paste("q".into())));
    if let Event::Input(Key::Paste(text)) = terminal.next(0)? {
        terminal.present(vec![text])?;
    }
    assert_eq!(terminal.frame(), &["q"]);
    assert_eq!(terminal.next(10)?, Event::Tick);
    Ok(())
}
