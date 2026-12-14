//! The opening animation: signals rise out of a spectrum waterfall and
//! assemble the Airframes wordmark while an aircraft crosses the sky.
//!
//! Drawn with half blocks, so every terminal cell is two pixels tall.

use crate::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub const DURATION: f32 = 5.6;

const GLYPH_W: usize = 7;
const GLYPH_H: usize = 9;
const WORD: &str = "AIRFRAMES";

fn glyph(c: char) -> [&'static str; GLYPH_H] {
    match c {
        'A' => ["..###..", ".#####.", "##...##", "##...##", "#######", "#######", "##...##", "##...##", "##...##"],
        'I' => ["#######", "#######", "..###..", "..###..", "..###..", "..###..", "..###..", "#######", "#######"],
        'R' => ["######.", "#######", "##...##", "##...##", "######.", "#####..", "##.###.", "##..###", "##...##"],
        'F' => ["#######", "#######", "##.....", "##.....", "#####..", "#####..", "##.....", "##.....", "##....."],
        'M' => ["##...##", "###.###", "#######", "#######", "##.#.##", "##...##", "##...##", "##...##", "##...##"],
        'E' => ["#######", "#######", "##.....", "##.....", "#####..", "#####..", "##.....", "#######", "#######"],
        'S' => [".######", "#######", "##.....", "###....", ".#####.", "....###", ".....##", "#######", "######."],
        _ => ["......."; GLYPH_H],
    }
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

fn hash2(a: i32, b: i32) -> f32 {
    hash((a as u32).wrapping_mul(73_856_093) ^ (b as u32).wrapping_mul(19_349_663))
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Navy, teal, amber, white: the waterfall's color map.
fn heat(v: f32) -> [f32; 3] {
    let v = v.clamp(0.0, 1.0);
    let stops: [(f32, [f32; 3]); 5] = [
        (0.0, [6.0, 14.0, 34.0]),
        (0.3, [10.0, 70.0, 110.0]),
        (0.55, [30.0, 160.0, 190.0]),
        (0.8, [245.0, 166.0, 35.0]),
        (1.0, [255.0, 244.0, 214.0]),
    ];
    for w in stops.windows(2) {
        if v <= w[1].0 {
            return lerp3(w[0].1, w[1].1, (v - w[0].0) / (w[1].0 - w[0].0));
        }
    }
    stops[4].1
}

/// The wordmark's color across its width: amber, warm white, cyan.
fn brand(u: f32) -> [f32; 3] {
    let u = u.clamp(0.0, 1.0);
    if u < 0.5 {
        lerp3([245.0, 150.0, 25.0], [255.0, 236.0, 190.0], u * 2.0)
    } else {
        lerp3([255.0, 236.0, 190.0], [70.0, 200.0, 250.0], (u - 0.5) * 2.0)
    }
}

struct Carrier {
    x: f32,
    width: f32,
    amp: f32,
    bursty: bool,
}

struct Particle {
    tx: f32,
    ty: f32,
    sx: f32,
    delay: f32,
    bend: f32,
}

pub struct Intro {
    w: usize,
    h: usize,
    carriers: Vec<Carrier>,
    particles: Vec<Particle>,
    logo_top: f32,
    logo_bottom: f32,
    logo_left: f32,
    logo_right: f32,
    px: Vec<[f32; 3]>,
    layer: Vec<[f32; 3]>,
}

impl Intro {
    /// `w` by `h` terminal cells.
    pub fn new(w: u16, h: u16) -> Intro {
        let (w, h) = (w as usize, h as usize * 2);
        let n = (w / 7).max(5);
        let carriers: Vec<Carrier> = (0..n)
            .map(|i| {
                let i = i as u32;
                Carrier {
                    x: (i as f32 + 0.15 + 0.7 * hash(i * 7 + 1)) / n as f32 * w as f32,
                    width: 0.6 + 1.8 * hash(i * 7 + 2),
                    amp: 0.45 + 0.55 * hash(i * 7 + 3),
                    bursty: hash(i * 7 + 4) > 0.45,
                }
            })
            .collect();

        // The wordmark: the largest of a few scales that keep its strokes even
        let hf = h as f32;
        let gap = if w >= 88 { 2 } else { 1 };
        let word_w = WORD.len() * (GLYPH_W + gap) - gap;
        let scale = [3.0f32, 2.0, 1.5, 1.0]
            .into_iter()
            .find(|s| (word_w as f32 + 3.0) * s <= w as f32 * 0.94 && GLYPH_H as f32 * s <= hf * 0.34)
            .unwrap_or(1.0);
        let lw = (word_w as f32 * scale) as usize;
        let lh = (GLYPH_H as f32 * scale) as usize;
        // Italic lean, in whole steps
        let lean = |y: usize| (((lh - 1 - y) as f32 / (3.0 * scale)).floor() * scale).floor();
        let left = ((w as f32 - lw as f32 - lean(0)) / 2.0).floor();
        let top = (hf * 0.30 - lh as f32 / 2.0).floor();
        let mut particles = Vec::new();
        for y in 0..lh {
            for x in 0..lw {
                let gx = ((x as f32 + 0.5) / scale) as usize;
                let gy = (((y as f32 + 0.5) / scale) as usize).min(GLYPH_H - 1);
                let letter = gx / (GLYPH_W + gap);
                let col = gx % (GLYPH_W + gap);
                if col >= GLYPH_W || letter >= WORD.len() {
                    continue;
                }
                let c = WORD.as_bytes()[letter] as char;
                if glyph(c)[gy].as_bytes()[col] != b'#' {
                    continue;
                }
                let i = particles.len() as u32;
                let tx = left + x as f32 + lean(y);
                let ty = top + y as f32;
                let from = &carriers[(hash(i * 5 + 11) * n as f32) as usize % n];
                particles.push(Particle {
                    tx,
                    ty,
                    sx: from.x + (hash(i * 5 + 12) - 0.5) * 3.0,
                    delay: 0.9 + 1.25 * (x as f32 / lw.max(1) as f32) + 0.35 * hash(i * 5 + 13),
                    bend: (hash(i * 5 + 14) - 0.5) * w as f32 * 0.25,
                });
            }
        }
        Intro {
            w,
            h,
            carriers,
            particles,
            logo_top: top,
            logo_bottom: top + lh as f32,
            logo_left: left,
            logo_right: left + lw as f32 + lean(0),
            px: vec![[0.0; 3]; w * h],
            layer: vec![[0.0; 3]; w * h],
        }
    }

    pub fn fits(w: u16, h: u16) -> bool {
        w >= 60 && h >= 18
    }

    fn add(buf: &mut [[f32; 3]], w: usize, h: usize, x: f32, y: f32, c: [f32; 3], a: f32) {
        if x < 0.0 || y < 0.0 {
            return;
        }
        let (xi, yi) = (x as usize, y as usize);
        if xi >= w || yi >= h {
            return;
        }
        let p = &mut buf[yi * w + xi];
        p[0] += c[0] * a;
        p[1] += c[1] * a;
        p[2] += c[2] * a;
    }

    fn scene(&mut self, t: f32) {
        let (w, h) = (self.w, self.h);
        let fall_top = h as f32 * 0.60;
        let scroll = t * 16.0;

        // Sky, stars and the waterfall
        for y in 0..h {
            let v = y as f32 / h as f32;
            let sky = lerp3([3.0, 6.0, 16.0], [8.0, 20.0, 46.0], v);
            let depth = smooth(fall_top, fall_top + h as f32 * 0.12, y as f32);
            let row = (h - y) as f32 + scroll;
            for x in 0..w {
                let mut c = sky;
                let star = hash2(x as i32, y as i32 * 3 + 1);
                if star > 0.985 && depth < 1.0 {
                    let tw = 0.5 + 0.5 * (t * (2.0 + 6.0 * hash2(x as i32, y as i32)) + star * 40.0).sin();
                    let s = (1.0 - depth) * tw * 150.0 * ((star - 0.985) / 0.015);
                    c = [c[0] + s, c[1] + s, c[2] + s * 1.15];
                }
                if depth > 0.0 {
                    let mut v = 0.10 * hash2(x as i32, row as i32) + 0.05;
                    for (i, k) in self.carriers.iter().enumerate() {
                        let d = (x as f32 - k.x) / k.width;
                        if d.abs() > 3.0 {
                            continue;
                        }
                        let mut a = k.amp * (-d * d).exp();
                        if k.bursty {
                            let on = hash2(i as i32 * 31 + 7, (row / 5.0) as i32);
                            a *= if on > 0.42 { 1.0 } else { 0.08 };
                        }
                        a *= 0.7 + 0.3 * hash2(i as i32 + 99, row as i32);
                        v += a;
                    }
                    c = lerp3(c, heat(v), depth * (0.55 + 0.45 * v.min(1.0)));
                }
                self.px[y * w + x] = c;
            }
        }

        // The wordmark: particles leave the carriers and settle into place
        for p in self.layer.iter_mut() {
            *p = [0.0; 3];
        }
        let span = (self.logo_right - self.logo_left).max(1.0);
        let shine_x = self.logo_left - 20.0 + ((t - 3.1).max(0.0) * 0.55).fract() * (span + 60.0);
        for p in &self.particles {
            let k = ((t - p.delay) / 0.85).clamp(0.0, 1.0);
            if k <= 0.0 {
                continue;
            }
            let u = (p.tx - self.logo_left) / span;
            let mut col = brand((u + 0.12 * (t * 0.9).sin()).clamp(0.0, 1.0));
            if k < 1.0 {
                // In flight: a short trail along an eased, slightly bent path
                for (step, alpha) in [(0.0, 1.0), (0.05, 0.5), (0.11, 0.25), (0.18, 0.12)] {
                    let kk = (k - step).max(0.0);
                    let e = 1.0 - (1.0 - kk).powi(3);
                    let x = p.sx + (p.tx - p.sx) * e + p.bend * (kk * std::f32::consts::PI).sin() * (1.0 - kk);
                    let y = (h as f32 - 2.0) + (p.ty - (h as f32 - 2.0)) * e;
                    Self::add(&mut self.layer, w, h, x, y, lerp3(col, [255.0, 255.0, 255.0], 0.5), alpha);
                }
            } else {
                let settle = ((t - p.delay - 0.85) / 0.3).clamp(0.0, 1.0);
                let flash = 1.0 - settle;
                let d = (p.tx - (p.ty - self.logo_top) * 0.9 - shine_x) / 5.0;
                let shine = if t > 3.1 { (-d * d).exp() } else { 0.0 };
                col = lerp3(col, [255.0, 255.0, 255.0], (0.7 * flash + 0.75 * shine).min(1.0));
                Self::add(&mut self.layer, w, h, p.tx, p.ty, col, 1.0);
            }
        }
        // Composite with a soft glow around the letters
        for y in 0..h {
            for x in 0..w {
                let l = self.layer[y * w + x];
                let mut glow = [0.0f32; 3];
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let n = self.layer[ny as usize * w + nx as usize];
                    glow = [glow[0] + n[0], glow[1] + n[1], glow[2] + n[2]];
                }
                let p = &mut self.px[y * w + x];
                if l[0] + l[1] + l[2] > 1.0 {
                    *p = [l[0].min(255.0), l[1].min(255.0), l[2].min(255.0)];
                } else {
                    for i in 0..3 {
                        p[i] += glow[i] * 0.05;
                    }
                }
            }
        }

        // An aircraft crosses above the wordmark, trailing a contrail
        let fly = (t - 2.3) / 2.4;
        if (0.0..=1.0).contains(&fly) {
            const PLANE: [&str; 5] = ["..##......", "#..###....", "##########", "#..###....", "..##......"];
            let px = -12.0 + fly * (w as f32 + 24.0);
            let py = (self.logo_top - 7.0 - 2.0 * (fly * 3.0).sin()).max(1.0);
            let mut x = px - 1.0;
            let mut i = 0.0f32;
            while x > 0.0 && i < w as f32 * 0.55 {
                let a = (1.0 - i / (w as f32 * 0.55)).powi(2) * 0.55;
                let wob = (i * 0.35 + t * 3.0).sin() * 0.6;
                Self::add(&mut self.px, w, h, x, py + 2.0 + wob, [200.0, 225.0, 255.0], a);
                x -= 1.0;
                i += 1.0;
            }
            for (ry, row) in PLANE.iter().enumerate() {
                for (rx, ch) in row.bytes().enumerate() {
                    if ch == b'#' {
                        let (x, y) = (px + rx as f32, py + ry as f32);
                        if x >= 0.0 && (x as usize) < w && (y as usize) < h {
                            self.px[y as usize * w + x as usize] = [255.0, 250.0, 240.0];
                        }
                    }
                }
            }
        }

        // Fade in at the start, out at the end
        let fade = smooth(0.0, 0.5, t) * (1.0 - smooth(DURATION - 0.55, DURATION - 0.05, t));
        if fade < 1.0 {
            for p in self.px.iter_mut() {
                *p = [p[0] * fade, p[1] * fade, p[2] * fade];
            }
        }
    }

    pub fn render(&mut self, buf: &mut Buffer, area: Rect, t: f32, version: &str) {
        if area.width as usize != self.w || area.height as usize * 2 != self.h {
            *self = Intro::new(area.width, area.height);
        }
        self.scene(t);
        let (w, h) = (self.w, self.h);
        let to = |c: [f32; 3]| theme::rgb(c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8);
        for cy in 0..h / 2 {
            for cx in 0..w {
                let top = self.px[cy * 2 * w + cx];
                let bot = self.px[(cy * 2 + 1) * w + cx];
                buf[(area.x + cx as u16, area.y + cy as u16)].set_char('▀').set_fg(to(top)).set_bg(to(bot));
            }
        }

        // Words under the mark
        let fade = 1.0 - smooth(DURATION - 0.55, DURATION - 0.05, t);
        let mut put = |row: u16, text: &str, col: [f32; 3], alpha: f32, shown: usize| {
            if row >= area.height || alpha <= 0.0 {
                return;
            }
            let n = text.chars().count();
            let x0 = (w.saturating_sub(n)) / 2;
            for (i, ch) in text.chars().enumerate().take(shown) {
                let cx = x0 + i;
                if cx >= w || ch == ' ' {
                    continue;
                }
                let under = self.px[(row as usize * 2) * w + cx];
                let fg = lerp3(under, col, (alpha * fade).clamp(0.0, 1.0));
                buf[(area.x + cx as u16, area.y + row)].set_char(ch).set_fg(to(fg)).set_bg(to(under));
            }
        };
        let base = (self.logo_bottom / 2.0).ceil() as u16 + 1;
        let title = "I N S T A L L E R";
        put(base, title, [245.0, 166.0, 35.0], smooth(3.0, 3.6, t), title.len());
        let tag = "Decode the skies. Feed the community.";
        let typed = (((t - 3.5) * 34.0).max(0.0) as usize).min(tag.len());
        put(base + 2, tag, [215.0, 226.0, 240.0], 1.0, typed);
        let ver = format!("v{version}");
        put(base + 4, &ver, [110.0, 130.0, 160.0], smooth(4.0, 4.5, t), ver.len());
        let hint = "press any key";
        if area.height > base + 7 {
            put(area.height - 1, hint, [90.0, 105.0, 130.0], smooth(1.0, 1.6, t) * 0.9, hint.len());
        }
    }
}

/// One row of live spectrum for the header of every screen.
pub fn spectrum(buf: &mut Buffer, area: Rect, t: f32) {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    for i in 0..area.width {
        let x = i as f32;
        let mut v = 0.12 + 0.10 * hash2(i as i32, (t * 9.0) as i32);
        for k in 0..6 {
            let cx = (hash(k * 13 + 5) * area.width as f32 + (t * (0.4 + hash(k * 13 + 6))).sin() * 3.0).abs();
            let d = (x - cx) / (0.9 + 1.5 * hash(k * 13 + 7));
            let on = hash2(k as i32 * 17, (t * (1.5 + 2.0 * hash(k * 13 + 8))) as i32) > 0.35;
            if on {
                v += (0.4 + 0.6 * hash(k * 13 + 9)) * (-d * d).exp();
            }
        }
        let v = v.clamp(0.0, 1.0);
        let c = heat(0.25 + 0.75 * v);
        buf[(area.x + i, area.y)]
            .set_char(BARS[((v * 7.99) as usize).min(7)])
            .set_fg(theme::rgb(c[0] as u8, c[1] as u8, c[2] as u8));
    }
}
