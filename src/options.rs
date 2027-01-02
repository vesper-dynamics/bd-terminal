//! Conservative host hints. Never probe the input stream or change modes on discovery.

/// Protocols requested explicitly at screen entry.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// SGR mouse clicks, dragging and wheel motion.
    pub mouse: bool,
    /// Receive focus changes.
    pub focus: bool,
    /// Request Kitty disambiguation on a supporting terminal.
    pub kitty: bool,
}

/// Display hints. Hosts can override these for remote displays.
#[derive(Debug, Clone, Copy)]
pub struct Capabilities {
    /// Zero, 16, 256 or 16,777,216 nominal colors.
    pub colors: u32,
    /// A UTF-8 locale is active.
    pub unicode: bool,
    /// A multiplexer may intercept terminal sequences.
    pub multiplexed: bool,
}

impl Capabilities {
    /// Consult only conventional terminal and locale variables.
    pub fn detect() -> Self {
        use std::env::{var, var_os};
        let term = var("TERM").unwrap_or_default();
        let color = var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .find_map(|k| var(k).ok().filter(|s| !s.is_empty()))
            .unwrap_or_default()
            .to_lowercase();
        let colors = if var_os("NO_COLOR").is_some() || term == "dumb" {
            0
        } else if matches!(color.as_str(), "truecolor" | "24bit") || term.ends_with("-direct") {
            1 << 24
        } else if term.contains("256color") {
            256
        } else {
            16
        };
        Self {
            colors,
            unicode: locale.contains("utf-8") || locale.contains("utf8"),
            multiplexed: var_os("TMUX").is_some()
                || var_os("STY").is_some()
                || term.starts_with("screen")
                || term.starts_with("tmux"),
        }
    }
}

impl Capabilities {
    /// Whether this terminal natively supports Kitty keyboard disambiguation
    /// and OSC 133 prompt markers, without a multiplexer in between.
    pub fn has_prompt_protocols() -> bool {
        use std::env::{var, var_os};
        if ["NO_COLOR", "TMUX", "STY"]
            .iter()
            .any(|name| var_os(name).is_some())
        {
            return false;
        }
        ["GHOSTTY_RESOURCES_DIR", "KITTY_WINDOW_ID"]
            .iter()
            .any(|name| var_os(name).is_some())
            || matches!(
                var("TERM_PROGRAM").ok().as_deref(),
                Some("ghostty" | "WezTerm" | "foot" | "kitty")
            )
    }
}

/// Build a control-free HTTPS link label inside OSC 8. Show the destination
/// to users before opening links from untrusted sources.
pub fn link(url: &str, label: &str) -> Option<String> {
    let unsafe_text =
        |c: char| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}');
    if url.len() > 2048
        || label.len() > 4096
        || !url.starts_with("https://")
        || url.len() == 8
        || url.chars().any(|c| unsafe_text(c) || c.is_whitespace())
        || label.chars().any(unsafe_text)
    {
        return None;
    }
    Some(format!("\x1b]8;;{url}\x1b\\{label}\x1b]8;;\x1b\\"))
}

/// Build an OSC 52 write only for a user-authorized copy action. This never
/// emits the sequence, reads the clipboard or enables automatic copying.
#[cfg(feature = "clipboard")]
pub fn clipboard(text: &str) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    (text.len() <= 65536).then(|| format!("\x1b]52;c;{}\x1b\\", STANDARD.encode(text)))
}

#[test]
fn osc_sequences_are_bounded() {
    assert!(link("https://example.org", "ok").is_some());
    assert!(link("https://example.org\x1b\\", "bad").is_none());
    assert!(link("https://example.org", "bad\u{202e}").is_none());
    assert!(link("https://example.org", &"x".repeat(4097)).is_none());
    assert!(link("file:///tmp", "local").is_none());
    #[cfg(feature = "clipboard")]
    assert_eq!(clipboard("ok").as_deref(), Some("\x1b]52;c;b2s=\x1b\\"));
}
