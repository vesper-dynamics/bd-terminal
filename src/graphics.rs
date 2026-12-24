//! One temporary Kitty graphics placement above native text, under a prompt lease.
use crate::{Overlay, emit, overlay::State};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{fmt::Write, hash::BuildHasher, io};

/// Opaque RGB8 panel with zero-based placement and dimensions in terminal cells.
pub struct Graphic<'a> {
    /// Left column and top row.
    pub origin: (u16, u16),
    /// Width and height of the placement in cells.
    pub cells: (u16, u16),
    /// Width and height of the image in pixels.
    pub pixels: (usize, usize),
    /// Packed RGB8, top row first. No alpha, padding or file references.
    pub rgb: &'a [u8],
}

/// Estimate cell pixels from the tty's window dimensions when available.
pub fn cell_pixels() -> Option<(usize, usize)> {
    let s = rustix::termios::tcgetwinsize(io::stderr()).ok()?;
    let axis = |n: u16, cells: u16| {
        (usize::from(n) + usize::from(cells) / 2).checked_div(usize::from(cells))
    };
    let w = axis(s.ws_xpixel, s.ws_col)?;
    let h = axis(s.ws_ypixel, s.ws_row)?;
    ((3..=64).contains(&w) && (6..=128).contains(&h)).then_some((w, h))
}

pub(super) fn erase(id: u32) -> String {
    format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\")
}

impl Graphic<'_> {
    fn encode(&self, size: (u16, u16), id: u32) -> io::Result<String> {
        let (x, y) = self.origin;
        let (cols, rows) = self.cells;
        let (w, h) = self.pixels;
        if cols == 0
            || rows == 0
            || cols > size.0.saturating_sub(x)
            || rows > size.1.saturating_sub(y)
            || self.rgb.is_empty()
            || self.rgb.len() > 12 * 1024 * 1024
            || w.checked_mul(h).and_then(|n| n.checked_mul(3)) != Some(self.rgb.len())
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // Save the primary cursor, place without advancing it even at the bottom,
        // and finish the entire replacement within one synchronized update.
        let bytes = miniz_oxide::deflate::compress_to_vec_zlib(self.rgb, 1);
        let mut out = format!("\x1b[?2026h\x1b[?25l\x1b7\x1b[{};{}H", y + 1, x + 1);
        out.push_str(&erase(id));
        let mut chunks = bytes.chunks(3072).peekable();
        let mut first = true;
        while let Some(chunk) = chunks.next() {
            out.push_str("\x1b_G");
            if first {
                let _ = write!(
                    out,
                    "a=T,f=24,o=z,i={id},s={w},v={h},c={cols},r={rows},z=1,C=1,"
                );
                first = false;
            }
            let _ = write!(out, "q=2,m={};", u8::from(chunks.peek().is_some()));
            STANDARD.encode_string(chunk, &mut out);
            out.push_str("\x1b\\");
        }
        out.push_str("\x1b8\x1b[?2026l");
        Ok(out)
    }
}

impl Overlay {
    /// Place or replace a single image. Only use with known graphics support.
    /// Returns false on stale geometry. Call close before changing display protocol.
    pub fn present_graphic(&mut self, size: (u16, u16), image: Graphic<'_>) -> io::Result<bool> {
        let mut state = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        let id = match *state {
            State::Closed => return Err(io::ErrorKind::BrokenPipe.into()),
            State::Active => return Err(io::ErrorKind::WouldBlock.into()),
            State::Graphic(id) => id,
            State::Idle => {
                (std::collections::hash_map::RandomState::new().hash_one(()) as u32).max(1)
            }
        };
        let frame = image.encode(size, id)?;
        if (crate::cols(), crate::rows()) != (size.0.into(), size.1.into()) {
            return Ok(false);
        }
        *state = State::Graphic(id);
        if let Err(err) = emit(&frame) {
            // Terminate a partial APC and restore the saved cursor before cleanup.
            let _ = emit("\x1b\\\x1b8");
            let _ = crate::overlay::leave(&mut state, emit);
            return Err(err);
        }
        Ok(true)
    }
}

#[test]
fn placement_is_bounded_quiet_and_reversible() {
    let pixels: Vec<u8> = (0..30000u32)
        .map(|n| (n.wrapping_mul(7919) ^ ((n * n) >> 5)) as u8)
        .collect();
    let image = Graphic {
        origin: (1, 2),
        cells: (10, 5),
        pixels: (100, 100),
        rgb: &pixels,
    };
    assert!(image.encode((10, 7), 7).is_err());
    let frame = image.encode((11, 7), 7).unwrap();
    assert!(frame.contains("C=1,q=2,m=1;"));
    assert!(frame.ends_with("\x1b8\x1b[?2026l"));
    assert!(!frame.contains("\x1b[?1049"));
    let mut data = vec![];
    for chunk in frame.split("\x1b_G").skip(2) {
        let (header, payload) = chunk
            .split_once("\x1b\\")
            .unwrap()
            .0
            .split_once(';')
            .unwrap();
        assert!(header.contains("q=2") && payload.len() <= 4096);
        data.extend(STANDARD.decode(payload).unwrap());
    }
    assert_eq!(
        miniz_oxide::inflate::decompress_to_vec_zlib(&data).unwrap(),
        pixels
    );
    let mut state = State::Graphic(7);
    let mut trace = String::new();
    for _ in 0..2 {
        crate::overlay::leave(&mut state, |s| {
            trace.push_str(s);
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(trace.matches(&erase(7)).count(), 1);
    assert!(trace.contains("\x1b[?25h"));
}
