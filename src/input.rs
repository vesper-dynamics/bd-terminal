//! A bounded application keyboard decoder. Paste payloads never become keys.
use crate::{read_byte, ready};
use std::{io, time::Duration};

/// Common application keys, with unrecognized sequences kept out of shortcuts.
#[derive(Debug, PartialEq, Eq)]
pub enum Key {
    /// Function keys F1 through F12.
    Function(u8),
    /// Forward delete.
    Delete,
    /// Focus gained or lost.
    Focus(bool),
    /// Mouse action in cell coordinates.
    Mouse(crate::Mouse),
    /// Key with explicit Shift, Alt or Control bits.
    Modified(Box<Key>, crate::Modifiers),
    /// One printable scalar.
    Char(char),
    /// ASCII control code, e.g. 3 for Ctrl+C.
    Ctrl(u8),
    /// Accept.
    Enter,
    /// Leave the current mode.
    Esc,
    /// Delete the preceding grapheme.
    Backspace,
    /// Focus traversal.
    Tab,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// First row.
    Home,
    /// Last row.
    End,
    /// Previous page.
    PageUp,
    /// Next page.
    PageDown,
    /// Complete UTF-8 bracketed paste, at most 4096 bytes.
    Paste(String),
    /// Malformed input, oversize paste or an unsupported escape sequence.
    Rejected,
}

const END: &[u8] = b"\x1b[201~";
const MAX: usize = 4096;

#[derive(Default)]
pub(super) struct Decoder {
    buf: Vec<u8>,
    paste: bool,
    matched: usize,
    over: bool,
    // Unsupported OSC/DCS/SOS/PM/APC strings use constant space until ST.
    control_string: Option<ControlString>,
}

#[derive(Clone, Copy)]
struct ControlString {
    osc: bool,
    escape: bool,
}

impl Decoder {
    pub(super) fn read(&mut self, timeout: Duration) -> io::Result<Option<Key>> {
        // Cap work per turn even if another process is continuously writing.
        for i in 0..512 {
            let wait = if !self.paste && self.buf == b"\x1b" {
                Duration::from_millis(32)
            } else if i == 0 {
                timeout
            } else {
                Duration::ZERO
            };
            if !ready(wait)? {
                if !self.paste && self.buf == b"\x1b" {
                    self.buf.clear();
                    return Ok(Some(Key::Esc));
                }
                break;
            }
            if let Some(key) = self.push(read_byte()?) {
                return Ok(Some(key));
            }
        }
        Ok(None)
    }

    fn push(&mut self, b: u8) -> Option<Key> {
        if self.paste {
            if self.buf.len() < MAX + END.len() {
                self.buf.push(b);
            } else {
                self.over = true;
            }
            self.matched = if b == END[self.matched] {
                self.matched + 1
            } else {
                usize::from(b == END[0])
            };
            if self.matched < END.len() {
                return None;
            }
            let mut paste = std::mem::take(self);
            if paste.over {
                return Some(Key::Rejected);
            }
            paste.buf.truncate(paste.buf.len() - END.len());
            return Some(String::from_utf8(paste.buf).map_or(Key::Rejected, Key::Paste));
        }
        if let Some(control) = &mut self.control_string {
            if (control.osc && b == 7) || (control.escape && b == b'\\') {
                self.control_string = None;
                return Some(Key::Rejected);
            }
            control.escape = b == 27;
            return None;
        }
        // Reject entire terminal-response control strings, not merely their
        // introducer. Payload bytes (including Enter and shortcuts) have no
        // application authority. OSC may terminate on BEL as well as ESC \.
        // The per-read work cap still applies and no content is retained.
        if self.buf == b"\x1b" && matches!(b, b']' | b'P' | b'X' | b'^' | b'_') {
            self.buf.clear();
            self.control_string = Some(ControlString {
                osc: b == b']',
                escape: false,
            });
            return None;
        }
        if self.buf.is_empty() && b.is_ascii() && b != 27 {
            return Some(match b {
                8 | 127 => Key::Backspace,
                9 => Key::Tab,
                10 | 13 => Key::Enter,
                0..=31 => Key::Ctrl(b),
                _ => Key::Char(b as char),
            });
        }
        if self.buf.len() < 32 {
            self.buf.push(b);
        } else {
            self.over = true;
        }
        if self.buf[0] == 27 {
            if self.buf.len() == 1
                || (matches!(self.buf[1], b'[' | b'O')
                    && (self.buf.len() == 2 || (0x20..0x40).contains(&b)))
            {
                return None;
            }
            if self.over {
                *self = Self::default();
                return Some(Key::Rejected);
            }
            let key = match self.buf.as_slice() {
                b"\x1b[200~" => {
                    self.paste = true;
                    self.buf.clear();
                    return None;
                }
                [27, b'O', code @ b'P'..=b'S'] => Key::Function(*code - b'P' + 1),
                b"\x1b[A" | b"\x1bOA" => Key::Up,
                b"\x1b[B" | b"\x1bOB" => Key::Down,
                b"\x1b[C" | b"\x1bOC" => Key::Right,
                b"\x1b[D" | b"\x1bOD" => Key::Left,
                b"\x1b[H" | b"\x1bOH" | b"\x1b[1~" | b"\x1b[7~" => Key::Home,
                b"\x1b[F" | b"\x1bOF" | b"\x1b[4~" | b"\x1b[8~" => Key::End,
                b"\x1b[5~" => Key::PageUp,
                b"\x1b[6~" => Key::PageDown,
                _ => crate::events::extended(&self.buf).unwrap_or(Key::Rejected),
            };
            *self = Self::default();
            return Some(key);
        }
        let key = match std::str::from_utf8(&self.buf) {
            Ok(s) => s
                .chars()
                .next()
                .filter(|c| !c.is_control())
                .map_or(Key::Rejected, Key::Char),
            Err(e) if e.error_len().is_none() => return None,
            Err(_) => Key::Rejected,
        };
        self.buf.clear();
        Some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decode(input: &str) -> Vec<Key> {
        let mut decoder = Decoder::default();
        input.bytes().filter_map(|b| decoder.push(b)).collect()
    }
    #[test]
    fn navigation_and_utf8_are_atomic() {
        assert_eq!(
            decode("猫\x1b[A\x1b[6~\x1b[33;2u"),
            [
                Key::Char('猫'),
                Key::Up,
                Key::PageDown,
                Key::Modified(
                    Box::new(Key::Char('!')),
                    crate::Modifiers {
                        shift: true,
                        ..Default::default()
                    }
                )
            ]
        );
    }
    #[test]
    fn control_string_payloads_never_become_application_keys() {
        for intro in [']', 'P', 'X', '^', '_'] {
            assert_eq!(
                decode(&format!(
                    "\x1b{intro}q\r\x1b[A;{}\x1b\\t",
                    "x".repeat(MAX * 2)
                )),
                [Key::Rejected, Key::Char('t')]
            );
        }
        assert_eq!(
            decode("\x1b]52;c;fixture\x07q"),
            [Key::Rejected, Key::Char('q')]
        );
        assert!(decode("\x1bPpartial\r\x07q").is_empty());
        assert_eq!(
            decode("\x1b[200~\x1b]mock\x07\x1b[201~"),
            [Key::Paste("\x1b]mock\x07".into())]
        );
    }

    #[test]
    fn drain_oversize_paste_without_leaking_shortcuts() {
        assert_eq!(decode("\x1b[99;88u"), [Key::Rejected]);
        assert_eq!(
            decode(&format!("\x1b[200~{}q\r\x1b[201~t", "x".repeat(MAX))),
            [Key::Rejected, Key::Char('t')]
        );
        assert_eq!(
            decode("\x1b[200~q\r\x1b[A\x1b[201~"),
            [Key::Paste("q\r\x1b[A".into())]
        );
    }
}

#[test]
fn function_keys_and_modified_motion() {
    let mut d = Decoder::default();
    let events: Vec<_> = b"\x1bOP\x1b[24~\x1b[5;2~"
        .iter()
        .filter_map(|&b| d.push(b))
        .collect();
    assert_eq!(
        events,
        [
            Key::Function(1),
            Key::Function(12),
            Key::Modified(
                Box::new(Key::PageUp),
                crate::Modifiers {
                    shift: true,
                    ..Default::default()
                }
            )
        ]
    );
}

impl Key {
    /// Convert a single decoded key to a canonical shortcut name and modifiers.
    /// This never converts paste, pointer, focus, or rejected input into a key.
    /// Legacy terminals cannot distinguish every modifier combination (e.g.
    /// Ctrl+I versus Tab); callers must not promise unavailable bindings.
    pub fn shortcut_parts(&self) -> Option<(String, crate::Modifiers)> {
        let (key, mut mods) = match self {
            Self::Modified(k, mods) => (k.as_ref(), *mods),
            other => (other, crate::Modifiers::default()),
        };
        let name = match key {
            Self::Char(' ') => "space".into(),
            Self::Char(c) if !c.is_control() && !c.is_whitespace() => c.to_string().to_lowercase(),
            Self::Ctrl(c @ 1..=26) => {
                mods.ctrl = true;
                char::from(b'a' + c - 1).to_string()
            }
            Self::Function(n @ 1..=12) => format!("f{n}"),
            Self::Enter => "enter".into(),
            Self::Esc => "escape".into(),
            Self::Backspace => "backspace".into(),
            Self::Delete => "delete".into(),
            Self::Tab => "tab".into(),
            Self::Up => "up".into(),
            Self::Down => "down".into(),
            Self::Left => "left".into(),
            Self::Right => "right".into(),
            Self::Home => "home".into(),
            Self::End => "end".into(),
            Self::PageUp => "pageup".into(),
            Self::PageDown => "pagedown".into(),
            _ => return None,
        };
        Some((name, mods))
    }
}

#[test]
fn shortcut_adapter_never_reinterprets_paste() {
    let mut decoder = Decoder::default();
    let events: Vec<_> = "猫\x01\x1b[Z\x1b[200~q\r\x1b[201~"
        .bytes()
        .filter_map(|b| decoder.push(b))
        .collect();
    assert_eq!(events[0].shortcut_parts().map(|p| p.0), Some("猫".into()));
    assert_eq!(
        events[1].shortcut_parts(),
        Some((
            "a".into(),
            crate::Modifiers {
                ctrl: true,
                ..Default::default()
            }
        ))
    );
    assert_eq!(
        events[2].shortcut_parts(),
        Some((
            "tab".into(),
            crate::Modifiers {
                shift: true,
                ..Default::default()
            }
        ))
    );
    assert_eq!(events[3].shortcut_parts(), None);
    assert_eq!(Key::Rejected.shortcut_parts(), None);
    assert_eq!(Key::Focus(true).shortcut_parts(), None);
}
