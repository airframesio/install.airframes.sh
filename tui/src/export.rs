//! Save reviewed choices as an argument array. No shell evaluation, credentials
//! or permission to make changes are stored in the file.
use crate::{
    app::{wrap, App},
    theme,
};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};
use std::{
    fs::OpenOptions,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

pub(crate) fn is_credential(id: &str, value: &str) -> bool {
    let id = id.to_ascii_uppercase();
    [
        "PWKEY",
        "API_KEY",
        "PASSWORD",
        "SECRET",
        "TOKEN",
        "MQTT_USER",
    ]
    .iter()
    .any(|suffix| id.ends_with(suffix))
        || (id.starts_with("APP.") || id.starts_with("FEED.")) && value.contains(['@', '?', '#'])
}

pub(crate) struct Dialog {
    path: String,
    json: String,
    notes: Vec<String>,
    receipt: Option<String>,
    error: String,
    offset: usize,
    limit: usize,
}

fn default_path() -> String {
    let dir = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir);
    for i in 1..=1000 {
        let suffix = if i == 1 {
            String::new()
        } else {
            format!("-{i}")
        };
        let path = dir.join(format!("airframes-station{suffix}.json"));
        if !path.is_symlink() && !path.exists() {
            return path
                .to_str()
                .filter(|p| !p.contains(char::is_control))
                .unwrap_or_default()
                .into();
        }
    }
    String::new()
}

/// Interactive runs pass these secrets only via process environment. Config
/// exports keep the variable names and drop their values.
pub(crate) struct Invocation {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    notes: Vec<String>,
}

pub(crate) fn prepare(args: Vec<String>, exporting: bool) -> Result<Invocation, &'static str> {
    let invalid = "Check the installer options and values, then preview again.";
    let mut args = args.into_iter();
    let mut replay = Vec::new();
    let mut variables = Vec::new();
    let mut notes = Vec::new();
    // Consume values in pairs. A key can itself look like a CLI flag.
    // New options must be classified before they can enter an export.
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "-y" | "--no-sign-in" if exporting => {}
            "--sign-in" if exporting => {
                notes.push("Sign in separately with ./installer sign-in after setup.".into())
            }
            "-y" | "--no-sign-in" | "--sign-in" => replay.push(flag),
            "--planewatch-key" => {
                let value = args.next().ok_or(invalid)?;
                let name = "AIRFRAMES_SECRET_PLANEWATCH_KEY";
                replay.extend(["--planewatch-key-env".into(), name.into()]);
                variables.push((name.to_owned(), value));
            }
            "--set" => {
                let value = args.next().ok_or(invalid)?;
                let (id, raw) = value.split_once('=').ok_or(invalid)?;
                if !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
                {
                    return Err(invalid);
                }
                if is_credential(&format!("app.{id}"), raw) {
                    let name = format!(
                        "AIRFRAMES_SECRET_{}",
                        id.to_ascii_uppercase().replace(['.', '-'], "_")
                    );
                    if variables.iter().any(|(key, _)| key == &name) {
                        return Err(invalid);
                    }
                    replay.extend(["--set-env".into(), format!("{id}={name}")]);
                    variables.push((name, raw.to_string()));
                } else {
                    replay.extend([flag, value]);
                }
            }
            "--lat" | "--lon" | "--alt" | "--station-id" | "--station-uuid" | "--transport"
            | "--xng-method" | "--modes" | "--airband" | "--mlat-name" | "--method"
            | "--region" | "--sdr" | "--device" | "--freq" | "--app-method" | "--feeds" => {
                let value = args
                    .next()
                    .filter(|v| !v.starts_with("--"))
                    .ok_or(invalid)?;
                replay.extend([flag, value]);
            }
            "--report"
            | "--no-report"
            | "--auto-update"
            | "--no-auto-update"
            | "--keep-old-decoders"
            | "--service"
            | "--no-service" => replay.push(flag),
            "reconfigure" if exporting => {
                notes.push("Replays changes to this receiver's existing settings.".into());
                replay.push(flag);
            }
            _ if !flag.starts_with('-') => replay.push(flag),
            _ => return Err(invalid),
        }
    }
    if exporting && !variables.is_empty() {
        notes.push("Set these environment variables before preview or apply. Credential values are excluded.".into());
        notes.extend(variables.drain(..).map(|(key, _)| key));
    }
    Ok(Invocation {
        args: replay,
        env: variables,
        notes,
    })
}

impl Dialog {
    fn new(args: Vec<String>, app: &App) -> Result<Self, &'static str> {
        let invalid = "Cannot export these options. Check values and preview the plan.";
        let Invocation {
            args: mut replay,
            mut notes,
            ..
        } = prepare(args, true)?;
        if app.sel_xng && app.editing_profile.is_none() {
            replay.push("--no-sign-in".into());
            notes.push("Replay uses --no-sign-in. Existing sign-in is kept.".into());
            if app.det.xng.is_empty() {
                if app.det.decoders.is_empty() {
                    notes.push("Pins detected SDRs. Check for added radios before replay.".into());
                } else if app.value("xng.takeover") == "yes" {
                    notes.push("Takeover can stop legacy decoders. Unedited radios inherit their settings on replay.".into());
                } else {
                    notes.push("Legacy decoders keep their radios. Unedited assignments resolve on replay.".into());
                }
                if app
                    .det
                    .sdrs
                    .iter()
                    .enumerate()
                    .any(|(i, s)| app.sdr_key(i) != s.serial)
                {
                    notes.push(
                        "Some radios use USB indexes. Check their order before replay.".into(),
                    );
                }
            }
            if app
                .fields
                .iter()
                .any(|f| f.id.starts_with("xng.sdr.") && f.value.contains("airband"))
            {
                notes.push("ATC needs a saved sign-in. For airband, verify the location or specify channels in MHz.".into());
            }
        }
        if replay.len() > 4096
            || replay
                .iter()
                .any(|v| v.is_empty() || v.len() > 32768 || v.contains(char::is_control))
        {
            return Err(invalid);
        }
        let json = serde_json::to_string_pretty(&replay).map_err(|_| invalid)? + "\n";
        if json.len() > 262144 {
            return Err("This plan is too large for --config.");
        }
        Ok(Self {
            path: default_path(),
            json,
            notes,
            receipt: None,
            error: String::new(),
            offset: 0,
            limit: 0,
        })
    }

    fn save(&self) -> Result<String, String> {
        let path = Path::new(&self.path);
        if !path.is_absolute() || self.path.contains(char::is_control) {
            return Err("Enter an absolute path, e.g. /home/pi/station.json.".into());
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => "File exists. Choose a new name.".to_owned(),
                _ => format!("Cannot create file. {e}"),
            })?;
        if let Err(e) = file
            .write_all(self.json.as_bytes())
            .and_then(|()| file.sync_all())
        {
            return Err(format!("Write failed. Check for an incomplete file. {e}"));
        }
        let quoted = format!("'{}'", self.path.replace('\'', "'\\''"));
        let mut lines = vec![format!("Saved {} (private station data)", self.path)];
        lines.extend(self.notes.clone());
        lines.extend([
            String::new(),
            "Preview with a local installer on this receiver".into(),
            format!("./installer plan --config {quoted} --json"),
            String::new(),
            "Apply after checking the plan".into(),
            format!("./installer --config {quoted} --non-interactive --json"),
        ]);
        Ok(lines.join("\n"))
    }

    pub(crate) fn draw(&mut self, f: &mut Frame, area: Rect) {
        let [body, footer] =
            Layout::vertical([Constraint::Min(8), Constraint::Length(2)]).areas(area);
        let mut lines = Vec::new();
        let (title, keys) = if let Some(receipt) = &self.receipt {
            for line in receipt.lines() {
                let color = if line.starts_with("./installer ") {
                    theme::cyan()
                } else {
                    theme::text()
                };
                lines.push(Line::from(Span::styled(
                    line.to_owned(),
                    Style::default().fg(color),
                )));
            }
            (
                "Export saved",
                " Esc  Back to review     Q  Quit and print commands",
            )
        } else {
            lines.push(Line::from("Save a private JSON file on this receiver."));
            lines.push(Line::from("Contains station data, including any location."));
            lines.push(Line::from("No installation or changes to services."));
            lines.push(Line::default());
            lines.push(Line::from(Span::styled(
                format!("{}▏", self.path),
                Style::default().fg(theme::cyan()),
            )));
            lines.push(Line::default());
            lines.extend(self.notes.iter().cloned().map(Line::from));
            (
                "Export for --config",
                " Enter  Save     Ctrl+U  Clear path     Esc  Cancel",
            )
        };
        let block = App::panel(title);
        let inner = block.inner(body);
        let rows: Vec<_> = lines
            .into_iter()
            .flat_map(|line| wrap(line, inner.width as usize))
            .collect();
        self.limit = rows.len().saturating_sub(inner.height as usize);
        self.offset = self.offset.min(self.limit);
        f.render_widget(
            Paragraph::new(rows)
                .block(block)
                .scroll((self.offset as u16, 0))
                .style(Style::default().fg(theme::text())),
            body,
        );
        let status = if !self.error.is_empty() {
            format!(" {}", self.error)
        } else if self.limit > 0 {
            format!(
                " PgUp/PgDn  Scroll     {} / {}",
                self.offset + 1,
                self.limit + 1
            )
        } else if self.receipt.is_some() {
            " Commands will print again on exit.".into()
        } else {
            " Edit the path if needed. Existing files are safe.".into()
        };
        f.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(status, Style::default().fg(theme::amber()))),
                Line::from(Span::styled(keys, Style::default().fg(theme::cyan()))),
            ]),
            footer,
        );
    }
}

impl App {
    pub(crate) fn open_export(&mut self) {
        match self.plan_args(true) {
            Ok(args) => match Dialog::new(args, self) {
                Ok(dialog) => self.export = Some(dialog),
                Err(msg) => self.message = msg.into(),
            },
            Err((i, msg)) => {
                self.fcur = i;
                self.message = msg;
            }
        }
    }

    pub(crate) fn export_key(&mut self, k: KeyEvent) {
        let Some(d) = &mut self.export else { return };
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        d.error.clear();
        match k.code {
            KeyCode::Esc => self.export = None,
            KeyCode::Char('c') if ctrl => self.export = None,
            KeyCode::PageDown | KeyCode::Down => d.offset = (d.offset + 4).min(d.limit),
            KeyCode::PageUp | KeyCode::Up => d.offset = d.offset.saturating_sub(4),
            KeyCode::Char('q' | 'Q') if d.receipt.is_some() => self.quit = true,
            _ if d.receipt.is_some() => {}
            KeyCode::Enter => match d.save() {
                Ok(receipt) => {
                    self.exported.push(receipt.clone());
                    d.receipt = Some(receipt);
                    d.offset = 0;
                }
                Err(msg) => d.error = msg,
            },
            KeyCode::Char('u') if ctrl => {
                d.path.clear();
                d.offset = 0;
            }
            KeyCode::Backspace => {
                d.path.pop();
            }
            KeyCode::Char(c) if !ctrl && !c.is_control() => d.path.push(c),
            _ => {}
        }
    }
}
