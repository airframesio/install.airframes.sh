//! Colors. Terminals without 24-bit color get the nearest of the 256.

use ratatui::style::Color;
use std::sync::OnceLock;

static TRUECOLOR: OnceLock<bool> = OnceLock::new();

pub fn truecolor() -> bool {
    *TRUECOLOR.get_or_init(|| {
        let ct = std::env::var("COLORTERM").unwrap_or_default().to_lowercase();
        ct.contains("truecolor") || ct.contains("24bit")
    })
}

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    if truecolor() {
        return Color::Rgb(r, g, b);
    }
    // Grays sit on their own ramp in the 256-color table
    let (ri, gi, bi) = (r as i32, g as i32, b as i32);
    if (ri - gi).abs() < 10 && (gi - bi).abs() < 10 {
        if r < 8 {
            return Color::Indexed(16);
        }
        if r > 238 {
            return Color::Indexed(231);
        }
        return Color::Indexed(232 + ((r as u16 - 8) * 24 / 231).min(23) as u8);
    }
    let q = |v: u8| -> u8 {
        if v < 48 {
            0
        } else if v < 115 {
            1
        } else {
            ((v as u16 - 35) / 40).min(5) as u8
        }
    };
    Color::Indexed(16 + 36 * q(r) + 6 * q(g) + q(b))
}

pub fn amber() -> Color {
    rgb(245, 166, 35)
}
pub fn cyan() -> Color {
    rgb(86, 204, 242)
}
pub fn green() -> Color {
    rgb(88, 214, 141)
}
pub fn red() -> Color {
    rgb(240, 98, 98)
}
pub fn text() -> Color {
    rgb(222, 228, 238)
}
pub fn dim() -> Color {
    rgb(120, 134, 156)
}
pub fn faint() -> Color {
    rgb(62, 76, 100)
}
pub fn navy() -> Color {
    rgb(10, 22, 44)
}
