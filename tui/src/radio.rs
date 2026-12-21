//! Draft a shared capture on one receiver. Esc discards the working copy.
//! The installer performs the hardware-specific tuning checks before it starts.
use crate::{app::job_label, theme};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};
use ratatui::Frame;

fn exclusive(mode: &str) -> bool {
    matches!(
        mode,
        "adsb" | "uat" | "drone-rf" | "rid-bt" | "drone-link" | "analog-video" | "fpv"
    )
}

fn idle(mode: &str) -> bool {
    mode == "off" || mode.starts_with("keep-")
}

pub fn channel_help(mode: &str) -> Option<(&'static str, &'static str)> {
    Some(match mode {
        "aero-l" => ("", "Enter the Aero L-band channel at your site in MHz."),
        "aero-c" => (
            "",
            "Enter the frequency at the SDR after downconversion, in MHz.",
        ),
        "dme" => ("", "Enter the DME carrier in MHz, from 962 to 1213."),
        "vor" => (
            "",
            "Enter the local VOR frequency in MHz, for example 113.2.",
        ),
        "ils" => (
            "",
            "Enter the ILS localizer or glideslope in MHz, for example 110.3.",
        ),
        "rid-bt" => ("2402", "Choose 2402, 2426 or 2480 MHz."),
        "drone-rf" => ("2440", "Center of the 20 MHz capture."),
        _ => return None,
    })
}

/// Return the CLI channel list without allowing mode or device delimiters.
pub fn channels(mode: &str, input: &str) -> Result<String, &'static str> {
    let mut out = Vec::new();
    let mut hz = Vec::new();
    if input.trim().is_empty() {
        return match channel_help(mode) {
            Some(("", help)) => Err(help),
            Some((default, _)) => Ok(default.into()),
            None => Ok(String::new()),
        };
    }
    for channel in input.split([',', '+']) {
        let freq = channel.trim();
        let (whole, frac) = freq.split_once('.').unwrap_or((freq, ""));
        if whole.is_empty()
            || whole.len() > 4
            || frac.len() > 6
            || freq.ends_with('.')
            || !whole
                .bytes()
                .chain(frac.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return Err("Use decimal MHz separated by commas, up to six decimal places.");
        }
        let n = (freq.parse::<f64>().unwrap_or_default() * 1e6).round() as u64;
        if !(1..=6_000_000_000).contains(&n) {
            return Err("Enter a receiver frequency above 0 and at most 6000 MHz.");
        }
        if hz.contains(&n) {
            return Err("That channel is already listed.");
        }
        if !hz.is_empty() && exclusive(mode) {
            return Err("This mode uses one center frequency.");
        }
        hz.push(n);
        out.push(freq);
    }
    Ok(out.join("+"))
}

pub fn display(encoded: &str) -> String {
    encoded
        .replace('+', ", ")
        .replace(':', " + ")
        .replace('@', " ")
}

pub enum ResultKey {
    Continue,
    Cancel,
    Apply(String),
}

pub struct Picker {
    title: String,
    jobs: Vec<String>,
    selected: Vec<(String, String)>,
    cursor: usize,
    filter: String,
    search: bool,
    edit: Option<String>,
    message: String,
}

impl Picker {
    pub fn new(title: &str, jobs: Vec<String>, active: &str) -> Picker {
        let selected = active
            .split(':')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (name, tune) = s.split_once('@').unwrap_or((s, ""));
                (name.to_owned(), tune.to_owned())
            })
            .collect::<Vec<_>>();
        let cursor = jobs
            .iter()
            .position(|j| selected.iter().any(|(name, _)| name == j))
            .unwrap_or(0);
        Picker {
            title: title.to_string(),
            jobs,
            selected,
            cursor,
            filter: String::new(),
            search: false,
            edit: None,
            message: String::new(),
        }
    }

    fn visible(&self) -> Vec<&str> {
        let query = self.filter.to_ascii_lowercase();
        self.jobs
            .iter()
            .filter(|j| j.contains(&query) || job_label(j).to_ascii_lowercase().contains(&query))
            .map(String::as_str)
            .collect()
    }

    fn select(&mut self, job: &str, freq: String) {
        if idle(job) {
            self.selected.clear();
        } else {
            self.selected.retain(|(m, _)| !idle(m));
        }
        if let Some((_, value)) = self.selected.iter_mut().find(|(m, _)| m == job) {
            *value = freq;
        } else {
            self.selected.push((job.to_string(), freq));
        }
    }

    fn encoded(&self) -> String {
        if self.selected.is_empty() {
            return "off".into();
        }
        self.selected
            .iter()
            .map(|(m, c)| {
                if c.is_empty() {
                    m.clone()
                } else {
                    format!("{m}@{c}")
                }
            })
            .collect::<Vec<_>>()
            .join(":")
    }

    pub fn key(&mut self, key: KeyCode) -> ResultKey {
        use KeyCode::*;
        self.message.clear();
        if self.search {
            match key {
                Esc => {
                    self.search = false;
                    self.filter.clear();
                }
                Enter if !self.visible().is_empty() => self.search = false,
                Backspace => {
                    self.filter.pop();
                }
                Char(c) if !c.is_control() => self.filter.push(c),
                _ => {}
            }
            self.cursor = 0;
            return ResultKey::Continue;
        }
        let visible = self.visible();
        let count = visible.len();
        let job = visible.get(self.cursor).copied().unwrap_or("").to_owned();
        if let Some(mut buf) = self.edit.take() {
            match key {
                Esc => {}
                Enter | Tab => match channels(&job, &buf) {
                    Ok(freq) => self.select(&job, freq),
                    Err(reason) => {
                        self.message = reason.into();
                        self.edit = Some(buf);
                    }
                },
                _ => {
                    match key {
                        Backspace => {
                            buf.pop();
                        }
                        Delete => buf.clear(),
                        Char(c) => buf.push(c),
                        _ => {}
                    }
                    self.edit = Some(buf);
                }
            }
            return ResultKey::Continue;
        }
        match key {
            Esc if !self.filter.is_empty() => {
                self.filter.clear();
                self.cursor = self.jobs.iter().position(|j| *j == job).unwrap_or(0);
            }
            Esc => return ResultKey::Cancel,
            Enter => return ResultKey::Apply(self.encoded()),
            Char('/') => {
                self.filter.clear();
                self.search = true;
                self.cursor = 0;
            }
            Up | Char('k') => {
                self.cursor = self
                    .cursor
                    .checked_sub(1)
                    .unwrap_or(count.saturating_sub(1))
            }
            Down | Char('j') => self.cursor = (self.cursor + 1) % count.max(1),
            Home => self.cursor = 0,
            End => self.cursor = count.saturating_sub(1),
            PageDown => self.cursor = (self.cursor + 8).min(count.saturating_sub(1)),
            PageUp => self.cursor = self.cursor.saturating_sub(8),
            Char(' ') | Tab if !job.is_empty() => {
                let existing = self.selected.iter().position(|(m, _)| m == &job);
                if let (Char(' '), Some(i)) = (key, existing) {
                    self.selected.remove(i);
                } else if idle(&job) {
                    self.select(&job, String::new());
                } else if self
                    .selected
                    .iter()
                    .any(|(m, _)| !idle(m) && m != &job && (exclusive(m) || exclusive(&job)))
                {
                    self.message = "Dedicated capture. Untick the other mode first.".into();
                } else {
                    let (default, _) = channel_help(&job).unwrap_or(("", ""));
                    if key == Tab || (channel_help(&job).is_some() && default.is_empty()) {
                        self.edit = Some(
                            existing
                                .map(|i| self.selected[i].1.replace('+', ", "))
                                .unwrap_or(default.into()),
                        );
                    } else {
                        self.select(&job, default.into());
                    }
                }
            }
            _ => {}
        }
        ResultKey::Continue
    }

    pub fn draw(&self, f: &mut Frame, area: Rect) {
        let accent = Style::default()
            .fg(theme::cyan())
            .add_modifier(Modifier::BOLD);
        let focus = Style::default()
            .fg(theme::navy())
            .bg(theme::cyan())
            .add_modifier(Modifier::BOLD);
        let text = Style::default().fg(theme::text());
        let dim = Style::default().fg(theme::dim());
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme::faint()))
            .title(Span::styled(format!(" {} · xng ", self.title), accent))
            .padding(ratatui::widgets::Padding::horizontal(1));
        let inner = block.inner(area);
        f.render_widget(block, area);
        let [head, list, foot] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(2),
            Constraint::Length(if area.height > 15 { 5 } else { 4 }),
        ])
        .areas(inner);
        let summary = if self.search || !self.filter.is_empty() {
            format!(
                "Filter   /{}{}",
                self.filter,
                if self.search { "▏" } else { "" }
            )
        } else {
            "Tick compatible modes to share this radio.".into()
        };
        f.render_widget(
            Paragraph::new(vec![
                Line::from(vec![
                    Span::styled("Plan     ", dim),
                    Span::styled(display(&self.encoded()), accent),
                ]),
                Line::from(Span::styled(summary, text)),
            ]),
            head,
        );
        let visible = self.visible();
        let active = visible.get(self.cursor).copied().unwrap_or("");
        let rows = list.height as usize;
        let start = self
            .cursor
            .saturating_sub(rows / 2)
            .min(visible.len().saturating_sub(rows));
        let mut lines = Vec::new();
        if visible.is_empty() {
            lines.push(Line::from(Span::styled(
                "No match. Shorten the filter or press Esc.",
                dim,
            )));
        }
        for (i, mode) in visible.iter().enumerate().skip(start).take(rows) {
            let here = i == self.cursor;
            let value = self
                .selected
                .iter()
                .find(|(m, _)| m.as_str() == *mode)
                .map(|(_, c)| c);
            let style = if here {
                focus
            } else if value.is_some() {
                accent
            } else {
                text
            };
            let label = match value {
                Some(freq) if !freq.is_empty() => format!("{} MHz", freq.replace('+', ", ")),
                _ => job_label(mode).to_string(),
            };
            let mark = if value.is_some() { "[✓]" } else { "[ ]" };
            let line = format!(" {mark} {mode:<14} {label}");
            lines.push(Line::from(Span::styled(
                format!("{line:<width$}", width = list.width as usize),
                style,
            )));
        }
        f.render_widget(Paragraph::new(lines), list);
        let hint = if idle(active) {
            "Leave this device free for other decoders."
        } else if let Some((_, help)) = channel_help(active) {
            help
        } else if exclusive(active) {
            "Uses this receiver exclusively."
        } else if active == "airband" {
            "Blank uses nearby channels. Sign in for Airframes ATC."
        } else {
            "Leave MHz blank for presets. Shared modes must fit one capture."
        };
        let (line, keys) = if let Some(buf) = &self.edit {
            let tail = buf
                .chars()
                .rev()
                .take(inner.width.saturating_sub(15) as usize)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>();
            (
                format!("MHz   {tail}▏"),
                "Enter keep   , add channel   Del clear   Esc cancel",
            )
        } else if self.search {
            (
                "Find by mode or description".into(),
                "Enter use filter    Esc clear",
            )
        } else {
            (
                format!(
                    "{} of {} modes",
                    (self.cursor + 1).min(visible.len()),
                    visible.len()
                ),
                "↑↓ move   Space tick   Tab MHz   / find   Enter apply   Esc back",
            )
        };
        let [info, actions] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(2)]).areas(foot);
        let msg = if self.message.is_empty() {
            Span::styled(hint.to_owned(), dim)
        } else {
            Span::styled(self.message.clone(), Style::default().fg(theme::amber()))
        };
        f.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(line, accent)),
                Line::from(msg),
            ])
            .wrap(Wrap { trim: true }),
            info,
        );
        f.render_widget(
            Paragraph::new(keys).style(text).wrap(Wrap { trim: true }),
            actions,
        );
    }
}
