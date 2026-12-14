//! Turns the engine's colored output into styled lines.

use crate::theme;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

fn basic(n: u16, bright: bool) -> Color {
    match (n, bright) {
        (0, false) => theme::faint(),
        (0, true) => theme::dim(),
        (1, _) => theme::red(),
        (2, _) => theme::green(),
        (3, _) => theme::amber(),
        (4, _) => theme::rgb(96, 150, 255),
        (5, _) => theme::rgb(214, 130, 255),
        (6, _) => theme::cyan(),
        _ => theme::text(),
    }
}

/// The text of a line with escape sequences removed.
pub fn strip(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for d in chars.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            out.push(c);
        }
    }
    out
}

pub fn parse(s: &str) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut style = Style::default().fg(theme::text());
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if c == '\t' {
                cur.push_str("    ");
            } else if !c.is_control() {
                cur.push(c);
            }
            continue;
        }
        if chars.peek() != Some(&'[') {
            continue;
        }
        chars.next();
        let mut params = String::new();
        let mut fin = ' ';
        for d in chars.by_ref() {
            if ('@'..='~').contains(&d) {
                fin = d;
                break;
            }
            params.push(d);
        }
        if fin != 'm' {
            continue;
        }
        if !cur.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut cur), style));
        }
        let nums: Vec<u16> = params.split(';').map(|p| p.parse().unwrap_or(0)).collect();
        let mut i = 0;
        while i < nums.len() {
            match nums[i] {
                0 => style = Style::default().fg(theme::text()),
                1 => style = style.add_modifier(Modifier::BOLD),
                2 => style = style.fg(theme::dim()),
                3 => style = style.add_modifier(Modifier::ITALIC),
                22 => style = style.remove_modifier(Modifier::BOLD),
                n @ 30..=37 => style = style.fg(basic(n - 30, false)),
                n @ 90..=97 => style = style.fg(basic(n - 90, true)),
                39 => style = style.fg(theme::text()),
                n @ 40..=47 => style = style.bg(basic(n - 40, false)),
                49 => style = style.bg(Color::Reset),
                38 | 48 => {
                    let fg = nums[i] == 38;
                    let col = if nums.get(i + 1) == Some(&5) && i + 2 < nums.len() {
                        i += 2;
                        Some(Color::Indexed(nums[i] as u8))
                    } else if nums.get(i + 1) == Some(&2) && i + 4 < nums.len() {
                        i += 4;
                        Some(theme::rgb(nums[i - 2] as u8, nums[i - 1] as u8, nums[i] as u8))
                    } else {
                        None
                    };
                    if let Some(col) = col {
                        style = if fg { style.fg(col) } else { style.bg(col) };
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    if !cur.is_empty() {
        spans.push(Span::styled(cur, style));
    }
    Line::from(spans)
}
