//! Mini Git: a small Git written by hand to learn how Git works inside.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod commands;
pub mod config;
pub mod diff;
pub mod error;
pub mod index;
pub mod objects;
pub mod refs;
pub mod repo;

pub use error::{Error, Result};

use std::io::Write;

/// Where a command writes its output. Only main.rs knows these are the terminal.
pub struct Output<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    pub color: bool,
}

impl Output<'_> {
    /// Wraps `text` in an ANSI color code, but only when color is on.
    pub fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
}

pub const GREEN: &str = "32";
pub const RED: &str = "31";
pub const CYAN: &str = "36";
pub const YELLOW: &str = "33";
pub const BOLD: &str = "1";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_only_when_color_is_on() {
        let (mut o, mut e) = (Vec::new(), Vec::new());
        let mut out = Output {
            out: &mut o,
            err: &mut e,
            color: true,
        };
        assert_eq!(out.paint(RED, "x"), "\x1b[31mx\x1b[0m");
        out.color = false;
        assert_eq!(out.paint(RED, "x"), "x");
    }
}
