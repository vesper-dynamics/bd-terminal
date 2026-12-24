//! Decode complete SGR pointer, focus and modified keyboard reports.
use crate::Key;

/// Keyboard modifier bits shared by mouse and keyboard events.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift held.
    pub shift: bool,
    /// Alt held.
    pub alt: bool,
    /// Control held.
    pub ctrl: bool,
}

impl Modifiers {
    fn bits(v: u16) -> Self {
        Self {
            shift: v & 1 != 0,
            alt: v & 2 != 0,
            ctrl: v & 4 != 0,
        }
    }
}

/// Pointer action. Buttons start at zero for the primary button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Button pressed.
    Down(u8),
    /// Button released.
    Up(u8),
    /// Motion while held.
    Drag(u8),
    /// Signed vertical scroll, negative for up.
    Scroll(i8),
}

/// Zero-based terminal coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    /// Column.
    pub x: u16,
    /// Row.
    pub y: u16,
    /// Reported motion.
    pub gesture: Gesture,
    /// Modifiers held.
    pub modifiers: Modifiers,
}

fn number(s: &str) -> Option<u16> {
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub(super) fn extended(raw: &[u8]) -> Option<Key> {
    let seq = std::str::from_utf8(raw).ok()?.strip_prefix("\x1b[")?;
    match seq {
        "I" => return Some(Key::Focus(true)),
        "O" => return Some(Key::Focus(false)),
        "Z" => return Some(Key::Modified(Box::new(Key::Tab), Modifiers::bits(1))),
        "3~" => return Some(Key::Delete),
        _ => {}
    }
    let end = seq.chars().last()?;
    let fields = seq.strip_suffix(end)?;
    if let Some(body) = fields.strip_prefix('<') {
        let mut it = body.split(';');
        let bits = number(it.next()?)?;
        let x = number(it.next()?)?.checked_sub(1)?;
        let y = number(it.next()?)?.checked_sub(1)?;
        if it.next().is_some() || bits > 127 {
            return None;
        }
        let button = (bits & 3) as u8;
        let gesture = match (end, bits & 96, button) {
            ('M', 64, 0) => Gesture::Scroll(-1),
            ('M', 64, 1) => Gesture::Scroll(1),
            ('M', 32, 0..=2) => Gesture::Drag(button),
            ('M', 0, 0..=2) => Gesture::Down(button),
            ('m', 0, 0..=2) => Gesture::Up(button),
            _ => return None,
        };
        return Some(Key::Mouse(Mouse {
            x,
            y,
            gesture,
            modifiers: Modifiers::bits(bits >> 2),
        }));
    }
    let (code, mods) = fields.split_once(';').unwrap_or((fields, "1"));
    let mods = number(mods)?.checked_sub(1)?;
    if mods > 7 {
        return None;
    }
    let key = match (code, end) {
        ("1", 'P'..='S') => Key::Function(end as u8 - b'P' + 1),
        (
            "11" | "12" | "13" | "14" | "15" | "17" | "18" | "19" | "20" | "21" | "23" | "24",
            '~',
        ) => {
            let i = [
                "11", "12", "13", "14", "15", "17", "18", "19", "20", "21", "23", "24",
            ]
            .iter()
            .position(|v| *v == code)?;
            Key::Function(i as u8 + 1)
        }
        ("1", 'A') => Key::Up,
        ("1", 'B') => Key::Down,
        ("1", 'C') => Key::Right,
        ("1", 'D') => Key::Left,
        ("1", 'H') => Key::Home,
        ("1", 'F') => Key::End,
        ("3", '~') => Key::Delete,
        ("5", '~') => Key::PageUp,
        ("6", '~') => Key::PageDown,
        ("27", 'u') => Key::Esc,
        ("13", 'u') => Key::Enter,
        ("9", 'u') => Key::Tab,
        ("127", 'u') => Key::Backspace,
        (_, 'u') => {
            let c = char::from_u32(code.parse().ok()?)?;
            if c.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&c) {
                return None;
            }
            if mods == 4 && c.is_ascii_alphabetic() {
                return Some(Key::Ctrl(c.to_ascii_lowercase() as u8 - b'a' + 1));
            }
            Key::Char(c)
        }
        _ => return None,
    };
    Some(if mods == 0 {
        key
    } else {
        Key::Modified(Box::new(key), Modifiers::bits(mods))
    })
}

#[test]
fn input_coordinates_and_modifiers() {
    assert!(matches!(
        extended(b"\x1b[<64;1;2M"),
        Some(Key::Mouse(Mouse {
            x: 0,
            y: 1,
            gesture: Gesture::Scroll(-1),
            ..
        }))
    ));
    assert_eq!(extended(b"\x1b[<0;0;1M"), None);
    assert_eq!(extended(b"\x1b[99;5u"), Some(Key::Ctrl(3)));
    assert_eq!(
        extended(b"\x1b[1;5D"),
        Some(Key::Modified(Box::new(Key::Left), Modifiers::bits(4)))
    );
}
