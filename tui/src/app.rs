//! Screens and state: the home list, the settings form and the live install.

use crate::ansi;
use crate::catalog;
use crate::engine::{self, Detect, Engine, Run};
use crate::export;
use crate::intro;
use crate::radio;
use crate::theme;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;
use std::collections::BTreeSet;
use std::time::Instant;

const DECODERS: [(&str, &str, &str); 4] = [
    ("acarsdec", "acarsdec", "VHF ACARS decoder, fed to Airframes. Built for this machine or installed from a ready-made binary."),
    ("dumpvdl2", "dumpvdl2", "VDL Mode 2 decoder, fed to Airframes."),
    ("dumphfdl", "dumphfdl", "HF Data Link decoder, fed to Airframes. Needs an HF-capable SDR and antenna."),
    ("vdlm2dec", "vdlm2dec", "VDL Mode 2 decoder, an alternative to dumpvdl2."),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Home,
    Config,
    Run,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Status,
    Catalog,
    Reconfigure,
    Update,
    Fix,
    SignIn,
    AutoUpdate(bool),
    RestoreDecoders,
    Uninstall,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    Header,
    Xng,
    Adsb,
    Decoder(String),
    App(String),
    Action(Action),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub kind: Kind,
    pub title: String,
    pub tag: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FKind {
    Header,
    Text,
    Choice(Vec<(String, String)>),
    Button,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub value: String,
    pub kind: FKind,
    pub help: String,
    pub required: bool,
}

impl Field {
    pub(crate) fn header(label: &str) -> Field {
        Field { id: String::new(), label: label.into(), value: String::new(), kind: FKind::Header, help: String::new(), required: false }
    }
    pub(crate) fn text(id: &str, label: &str, value: &str, help: &str, required: bool) -> Field {
        Field { id: id.into(), label: label.into(), value: value.into(), kind: FKind::Text, help: help.into(), required }
    }
    pub(crate) fn choice(id: &str, label: &str, value: &str, options: Vec<(String, String)>, help: &str) -> Field {
        Field { id: id.into(), label: label.into(), value: value.into(), kind: FKind::Choice(options), help: help.into(), required: false }
    }
    fn shown(&self) -> String {
        if self.id.starts_with("xng.sdr.") {
            return radio::display(&self.value);
        }
        match &self.kind {
            FKind::Choice(opts) => opts.iter().find(|(v, _)| *v == self.value).map(|(_, l)| l.clone()).unwrap_or_else(|| self.value.clone()),
            _ => self.value.clone(),
        }
    }
    fn secret(&self) -> bool {
        export::is_credential(&self.id, &self.value)
    }
}

pub enum ConfirmAction {
    Run { title: String, args: Vec<String>, sudo: bool },
    Kill,
    Rescan,
}

pub struct Confirm {
    pub text: String,
    pub action: ConfirmAction,
}

pub struct Pending {
    pub title: String,
    pub args: Vec<String>,
}

pub struct App {
    pub engine: Engine,
    pub catalog: Vec<catalog::App>,
    pub det: Detect,
    pub version: String,
    pub screen: Screen,
    pub started: Instant,
    pub quit: bool,
    pub rescan: bool,
    pub message: String,
    pub confirm: Option<Confirm>,
    /// A run waiting for administrator rights (asked outside the TUI)
    pub pending_sudo: Option<Pending>,

    pub items: Vec<Item>,
    pub cursor: usize,
    scroll: usize,
    pub sel_xng: bool,
    pub sel_adsb: bool,
    pub sel_dec: BTreeSet<String>,
    pub sel_apps: BTreeSet<String>,

    pub fields: Vec<Field>,
    pub fcur: usize,
    pub(crate) fscroll: usize,
    pub(crate) resume_fields: Vec<Field>,
    pub editing: Option<String>,
    picker: Option<radio::Picker>,
    search: Option<String>,
    search_origin: usize,
    pub(crate) advanced: bool,
    pub(crate) editing_profile: Option<String>,
    pub(crate) review_offset: usize,
    review_limit: usize,
    pub(crate) export: Option<export::Dialog>,
    pub(crate) exported: Vec<String>,
    preview: bool,

    run: Option<Run>,
    pub run_title: String,
    pub log: Vec<Line<'static>>,
    raw: Vec<String>,
    pub steps: Vec<String>,
    pub exit: Option<i32>,
    /// How the last run that changes the machine ended; the TUI exits with it
    pub result: i32,
    run_counts: bool,
    log_up: usize,
    log_width: usize,
    run_started: Instant,
    run_secs: u64,
    pub log_path: String,
    last_keepalive: Instant,
}

pub fn job_label(job: &str) -> &'static str {
    match job {
        "acars" => "ACARS (VHF), fed to Airframes",
        "vdl2" => "VDL Mode 2, fed to Airframes",
        "hfdl" => "HFDL (HF), fed to Airframes",
        "airband" => "Airband voice, fed to Airframes ATC",
        "ais" => "AIS ships, fed to Airframes",
        "adsb" => "ADS-B 1090 MHz",
        "uat" => "UAT 978 MHz (US ADS-B)",
        "sonde" => "Weather balloons (radiosondes)",
        "iridium" => "Iridium (needs an L-band antenna)",
        "aero-l" => "Inmarsat Aero L-band",
        "aero-c" => "Inmarsat Aero C-band (receiver IF)",
        "vor" => "VOR navigation",
        "ils" => "ILS localizer or glideslope",
        "dme" => "DME navigation",
        "rid-bt" => "Drone Remote ID over Bluetooth",
        "drone-rf" => "Drone RF fingerprinting",
        "ft8" => "FT8 amateur radio",
        "ft4" => "FT4 amateur radio",
        "wspr" => "WSPR propagation beacons",
        "std-c" => "Inmarsat STD-C / EGC (L-band)",
        "ads-l" => "ADS-L light aircraft (868 MHz)",
        "vdes" => "VDES ASM maritime data",
        "dsc" => "DSC maritime calling (HF)",
        "navtex" => "NAVTEX maritime broadcasts",
        "sarsat" => "COSPAS-SARSAT beacons (406 MHz)",
        "aprs" => "APRS amateur packet",
        "meshtastic" => "Meshtastic LoRa mesh",
        "meshcore" => "MeshCore LoRa mesh",
        "fanet" => "FANET paragliders and weather",
        "pocsag" => "POCSAG paging",
        "flex" => "FLEX paging",
        "eot" => "Rail end-of-train telemetry",
        "atcs" => "Rail ATCS control traffic",
        "itc" => "Rail ITC train control (220 MHz)",
        "time" => "Time stations (WWV, DCF77, ...)",
        "rid-wifi" => "Drone Remote ID over Wi-Fi",
        "dji-droneid" => "DJI DroneID",
        "drone-link" => "Drone control and video links",
        "fpv" => "Analog FPV video (5.8 GHz)",
        "analog-video" => "Analog video, PAL/NTSC",
        "ble" => "Bluetooth LE advertising",
        "ble5" => "Bluetooth 5 long range",
        "bt-classic" => "Bluetooth Classic devices",
        "keep-adsb" => "Leave it to the ADS-B decoder using it",
        "keep-old" => "Leave it to the decoder set up before",
        "off" => "Don't use it",
        _ => "",
    }
}

/// Settings the installer fills in from the receiver position.
fn is_position_key(key: &str) -> bool {
    matches!(key, "READSB_LAT" | "READSB_LON" | "LAT" | "LONG" | "ADSB_LAT" | "ADSB_LON" | "ALT")
}

/// Settings the installer works out itself unless a value is given.
fn is_auto_key(key: &str) -> bool {
    matches!(key, "BEASTHOST" | "ADSB_URL")
}

/// What a text setting starts as in the form.
pub(crate) fn field_default(cf: &catalog::Field) -> String {
    if is_auto_key(&cf.key) {
        String::new()
    } else if cf.kind == "select" && cf.default.is_empty() {
        cf.options.first().cloned().unwrap_or_default()
    } else {
        cf.default.clone()
    }
}

/// Breaks a styled line into rows of at most `width` cells; continuation
/// rows are indented to sit under the text.
pub(crate) fn wrap(line: Line<'static>, width: usize) -> Vec<Line<'static>> {
    use ratatui::text::Span as S;
    let total: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
    if total <= width {
        return vec![line];
    }
    let mut rows: Vec<Line<'static>> = Vec::new();
    let mut cur: Vec<S<'static>> = Vec::new();
    let mut used = 0usize;
    for span in line.spans {
        let mut text = String::new();
        for ch in span.content.chars() {
            if used == width {
                if !text.is_empty() {
                    cur.push(S::styled(std::mem::take(&mut text), span.style));
                }
                rows.push(Line::from(std::mem::take(&mut cur)));
                cur.push(S::raw("    "));
                used = 4;
            }
            text.push(ch);
            used += 1;
        }
        if !text.is_empty() {
            cur.push(S::styled(text, span.style));
        }
    }
    if !cur.is_empty() {
        rows.push(Line::from(cur));
    }
    rows
}

fn opt(v: &str, l: &str) -> (String, String) {
    (v.to_string(), l.to_string())
}

fn valid_station_uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(n, b)| match n {
        8 | 13 | 18 | 23 => b == b'-',
        14 => matches!(b, b'1'..=b'8'),
        19 => matches!(b, b'8' | b'9' | b'a' | b'A' | b'b' | b'B'),
        _ => b.is_ascii_hexdigit(),
    })
}

impl App {
    pub fn new(engine: Engine, version: &str) -> App {
        let now = Instant::now();
        let mut app = App {
            engine,
            catalog: catalog::load(),
            det: Detect::default(),
            version: version.to_string(),
            screen: Screen::Home,
            started: now,
            quit: false,
            rescan: false,
            message: String::new(),
            confirm: None,
            pending_sudo: None,
            items: Vec::new(),
            cursor: 0,
            scroll: 0,
            sel_xng: false,
            sel_adsb: false,
            sel_dec: BTreeSet::new(),
            sel_apps: BTreeSet::new(),
            fields: Vec::new(),
            fcur: 0,
            fscroll: 0,
            resume_fields: Vec::new(),
            editing: None,
            picker: None,
            search: None,
            search_origin: 0,
            advanced: false,
            editing_profile: None,
            review_offset: 0,
            review_limit: 0,
            export: None,
            exported: Vec::new(),
            preview: false,
            run: None,
            run_title: String::new(),
            log: Vec::new(),
            raw: Vec::new(),
            steps: Vec::new(),
            exit: None,
            result: 0,
            run_counts: false,
            log_up: 0,
            log_width: 96,
            run_started: now,
            run_secs: 0,
            log_path: String::new(),
            last_keepalive: now,
        };
        app.build_items();
        app
    }

    pub fn set_detect(&mut self, det: Detect) {
        self.det = det;
        let first = self.items.is_empty() || self.items.iter().all(|i| i.kind != Kind::Xng || self.cursor == 0);
        self.build_items();
        if first {
            // Suggest xng without ticking it. Opening an app on a machine
            // with a free SDR must never start an extra decoder.
            self.cursor = self.items.iter().position(|i| i.kind == Kind::Xng).unwrap_or(0);
        }
        self.cursor = self.cursor.min(self.items.len().saturating_sub(1));
    }

    pub fn refresh(&mut self, det: Detect) {
        let returning = self.screen == Screen::Run;
        self.sel_xng = false;
        self.sel_adsb = false;
        self.sel_dec.clear();
        self.sel_apps.clear();
        self.fields.clear();
        self.resume_fields.clear();
        self.editing_profile = None;
        self.search = None;
        self.advanced = false;
        self.cursor = 0;
        self.set_detect(det);
        if returning {
            self.sel_xng = false;
            self.cursor = self.items.iter().position(|i| i.kind == Kind::Action(Action::Status)).unwrap_or(1);
        }
        self.screen = Screen::Home;
        self.message.clear();
    }

    pub(crate) fn app(&self, id: &str) -> Option<&catalog::App> {
        self.catalog.iter().find(|a| a.id == id)
    }

    fn build_items(&mut self) {
        let d = &self.det;
        let mut items = vec![Item { kind: Kind::Header, title: "AIRFRAMES STATION".into(), tag: String::new() }];
        let xng_tag = if d.xng.is_empty() {
            "recommended".to_string()
        } else {
            format!("installed {} · {}", d.xng_version, d.xng_state)
        };
        items.push(Item { kind: Kind::Xng, title: if d.xng.is_empty() { "xng station" } else { "Reconfigure xng" }.into(), tag: xng_tag });
        items.push(Item { kind: Kind::Adsb, title: "ADS-B for Airframes' partners".into(), tag: String::new() });
        items.push(Item { kind: Kind::Header, title: "CLASSIC DECODERS".into(), tag: String::new() });
        for (id, name, _) in DECODERS {
            let running = d.decoders.iter().any(|x| x.contains(id));
            items.push(Item { kind: Kind::Decoder(id.into()), title: name.into(), tag: if running { "running".into() } else { String::new() } });
        }
        let mut group = String::new();
        for a in &self.catalog {
            if a.image.is_empty() && !d.app_native.contains(&a.id) {
                continue;
            }
            if a.group != group {
                group = a.group.clone();
                items.push(Item { kind: Kind::Header, title: format!("APPS · {}", group.to_uppercase()), tag: String::new() });
            }
            let state = d.apps.get(&a.id).map(String::as_str).unwrap_or("none");
            let tag = if state != "none" {
                match d.app_how.get(&a.id) {
                    Some(how) => format!("{state} · {how}"),
                    None => state.to_string(),
                }
            } else if d.native && !d.app_native.contains(&a.id) {
                "Docker only".to_string()
            } else {
                String::new()
            };
            items.push(Item { kind: Kind::App(a.id.clone()), title: a.name.clone(), tag });
        }
        items.push(Item { kind: Kind::Header, title: "THIS STATION".into(), tag: String::new() });
        let act = |a: Action, t: &str| Item { kind: Kind::Action(a), title: t.into(), tag: String::new() };
        items.push(act(Action::Status, "Status report"));
        items.push(act(Action::Catalog, "Check catalog for updates"));
        if !d.xng.is_empty() {
            items.push(act(Action::Reconfigure, "Reconfigure xng"));
            items.push(act(Action::Update, "Update xng"));
            items.push(act(Action::Fix, "Find and fix problems"));
            items.push(act(Action::SignIn, "Sign in to Airframes"));
            if d.systemd {
                items.push(act(Action::AutoUpdate(!d.auto_update), if d.auto_update { "Turn weekly updates off" } else { "Turn weekly updates on" }));
            }
            items.push(act(Action::RestoreDecoders, "Switch back to the old decoders"));
            items.push(act(Action::Uninstall, "Remove the xng station"));
        }
        self.items = items;
    }

    pub fn selected_count(&self) -> usize {
        self.sel_xng as usize + self.sel_adsb as usize + self.sel_dec.len() + self.sel_apps.len()
    }

    fn is_selected(&self, k: &Kind) -> bool {
        match k {
            Kind::Xng => self.sel_xng,
            Kind::Adsb => self.sel_adsb,
            Kind::Decoder(id) => self.sel_dec.contains(id),
            Kind::App(id) => self.sel_apps.contains(id),
            _ => false,
        }
    }

    fn toggle(&mut self) {
        let kind = self.items[self.cursor].kind.clone();
        self.message.clear();
        match kind {
            Kind::Xng => {
                if !self.sel_xng && self.det.sdrs.is_empty() {
                    self.message = "Connect an SDR and press F5, or choose another app.".into();
                    return;
                }
                self.sel_xng = !self.sel_xng;
                if self.sel_xng && !self.sel_dec.is_empty() {
                    self.sel_dec.clear();
                    self.message = "xng decodes ACARS, VDL2 and HFDL itself, so the separate decoders were unticked.".into();
                }
            }
            Kind::Adsb => self.sel_adsb = !self.sel_adsb,
            Kind::Decoder(id) => {
                if !self.sel_dec.remove(&id) {
                    self.sel_dec.insert(id);
                    if self.sel_xng {
                        self.sel_xng = false;
                        self.message = "The separate decoders and xng want the same SDRs, so xng was unticked.".into();
                    }
                }
            }
            Kind::App(id) => {
                if !self.sel_apps.remove(&id) {
                    self.sel_apps.insert(id);
                }
            }
            _ => {}
        }
    }

    fn step_cursor(&mut self, delta: i32) {
        let n = self.items.len() as i32;
        let mut c = self.cursor as i32;
        for _ in 0..n {
            c = (c + delta).rem_euclid(n);
            if self.items[c as usize].kind != Kind::Header {
                break;
            }
        }
        self.cursor = c as usize;
    }

    // ---- settings form --------------------------------------------------

    pub(crate) fn sdr_key(&self, i: usize) -> String {
        let s = &self.det.sdrs[i];
        let unique = self.det.sdrs.iter().filter(|o| o.serial == s.serial).count() == 1;
        if s.serial != "unknown" && !s.serial.is_empty() && !s.serial.contains(':') && unique {
            s.serial.clone()
        } else {
            i.to_string()
        }
    }

    pub(crate) fn field_index(&self, id: &str) -> usize {
        self.fields.iter().position(|f| f.id == id).unwrap_or(0)
    }

    fn sdr_plan(&self, i: usize) -> String {
        let mut mode = self.value(&format!("xng.sdr.{i}"));
        let channel = self.value(&format!("xng.mhz.{i}"));
        if !channel.is_empty() {
            mode.push('@');
            mode.push_str(&channel);
        }
        mode
    }

    fn saved_mode(&self, i: usize) -> &str {
        self.det.modes.get(&self.sdr_key(i))
            .or_else(|| self.det.modes.get(&i.to_string())).map(String::as_str)
            .unwrap_or_else(|| {
                let default = &self.det.sdrs[i].default_job;
                if self.det.xng.is_empty() || default.starts_with("keep-") { default } else { "off" }
            })
    }

    pub fn build_fields(&mut self) {
        self.editing_profile = None;
        self.review_offset = 0;
        let d = self.det.clone();
        let mut f: Vec<Field> = Vec::new();
        let yes_no = |y: &str, n: &str| vec![opt("yes", y), opt("no", n)];
        let mut taken: Vec<usize> = Vec::new();

        if !self.sel_apps.is_empty() {
            // Every selected app is accounted for. A Docker-only client
            // should never disappear just because this is a Debian host.
            let all_docker = !d.native || self.docker_only_selected().len() == self.sel_apps.len();
            let native_only = self.sel_apps.iter().any(|id| self.app(id).is_some_and(|a| a.image.is_empty()));
            let mut methods = Vec::new();
            let help = if all_docker {
                "These apps run in Docker. Applying this plan may install Docker if needed."
            } else if self.docker_only_selected().is_empty() {
                methods.push(opt("native", "Native"));
                "Native installs run directly on this system. Choose Docker for containers."
            } else {
                methods.push(opt("auto", "Native + Docker"));
                "Use native installs where available. Other selected apps use Docker and may install it."
            };
            if !native_only || methods.is_empty() { methods.push(opt("docker", "Docker")); }
            let preferred = if self.sel_apps.iter().all(|id| d.app_how.get(id).is_some_and(|m| m == "docker")) {
                "docker".to_owned()
            } else {
                methods[0].0.clone()
            };
            f.push(Field::header("How the apps run"));
            f.push(Field::choice("apps.method", "Run the apps", &preferred, methods, help));
        }
        // Apps first, so their SDRs are known when xng's are listed
        let mut app_fields: Vec<Field> = Vec::new();
        let mut wants_position = self.sel_xng || self.sel_adsb;
        for id in self.sel_apps.clone() {
            let Some(a) = self.app(&id).cloned() else { continue };
            app_fields.push(Field::header(&a.name));
            for cf in &a.fields {
                if is_position_key(&cf.key) {
                    wants_position = true;
                    continue;
                }
                let fid = format!("app.{}.{}", a.id, cf.key);
                match cf.kind.as_str() {
                    "sdr" => {
                        let mut opts: Vec<(String, String)> = Vec::new();
                        let mut pick = String::new();
                        for (i, s) in d.sdrs.iter().enumerate() {
                            if !a.sdr_types.contains(&s.kind) {
                                continue;
                            }
                            let mut label = format!("{} {}", s.name, s.serial);
                            if !s.busy.is_empty() {
                                label.push_str(&format!(" (used by {})", s.busy));
                            }
                            opts.push((self.sdr_key(i), label));
                            if s.busy.is_empty() && !taken.contains(&i)
                                && (self.det.xng.is_empty() || self.saved_mode(i) == "off") {
                                pick = self.sdr_key(i);
                            }
                        }
                        if !cf.required || pick.is_empty() {
                            opts.insert(0, opt("", if cf.key == "SDR" { "Auto when starting at boot" } else if d.sdrs.is_empty() { "No SDR plugged in yet" } else { "Choose a free SDR" }));
                            if !cf.required {
                                pick.clear();
                            }
                        }
                        if let Some(i) = (0..d.sdrs.len()).find(|i| self.sdr_key(*i) == pick && !pick.is_empty()) {
                            taken.push(i);
                        }
                        app_fields.push(Field::choice(&fid, &cf.label, &pick, opts, &cf.help));
                    }
                    "select" if !cf.options.is_empty() => {
                        let opts = cf.options.iter().map(|o| opt(o, o)).collect();
                        app_fields.push(Field::choice(&fid, &cf.label, &field_default(cf), opts, &cf.help));
                    }
                    _ => {
                        let mut help = cf.help.clone();
                        if is_auto_key(&cf.key) {
                            help.push_str(" Leave it blank and the installer points it at the ADS-B decoder on this machine (xng, readsb or Ultrafeeder).");
                        }
                        app_fields.push(Field::text(&fid, &cf.label, &field_default(cf), &help, cf.required))
                    }
                }
            }
        }

        if self.sel_xng {
            f.push(Field::header("Airframes station (xng)"));
            if d.signin.is_empty() {
                f.push(Field::choice(
                    "xng.signin",
                    "Sign in to Airframes",
                    "yes",
                    yes_no("Yes (code on the website)", "Not now"),
                    "Signing in puts the station on your Airframes account right away and lets airband audio feed Airframes ATC. The install shows a link and a short code to enter on the website. Without it your feed still counts, and you can claim the station later.",
                ));
            } else {
                f.push(Field::choice(
                    "xng.signin",
                    "Airframes account",
                    "keep",
                    vec![opt("keep", &format!("Signed in as {}", d.signin)), opt("yes", "Sign in again")],
                    "This machine is already signed in from an earlier run.",
                ));
            }
            f.push(Field::text(
                "xng.station",
                "Station name (ident)",
                &d.station,
                &format!("Human-readable name. Use 2–40 letters, digits, - or _. Leave blank to derive a name from your account and receiver ({}). Older feeds add a mode suffix.", d.hostname.to_uppercase()),
                false,
            ));
            f.push(Field::text(
                "xng.uuid", "Station UUID", &d.station_uuid,
                "Use the UUID from your Airframes station. Leave blank for automatic identification. Enter legacy to use per-mode idents instead.", false,
            ));
            f.push(Field::choice(
                "xng.transport", "Airframes feed",
                match d.transport.as_str() { "ports" | "udp" => "ports", "quic" => "quic", _ => "auto" },
                vec![opt("auto", "Auto · QUIC first"), opt("quic", "QUIC · skip TLS retry"), opt("ports", "Legacy ports")],
                "Auto tries QUIC, then TLS. Direct ports can still carry supported modes if the gateway fails. Legacy ports omit gateway-only feeds. ADS-B goes to partners.",
            ));
            f.push(Field::header("Radio assignments"));
            if d.sdrs.is_empty() {
                f.push(Field::choice("xng.empty", "SDRs", "", vec![opt("", "No SDR found")], "Connect a receiver and rescan before installing xng. Other apps can be selected independently."));
            }
            for (i, s) in d.sdrs.iter().enumerate() {
                let mut opts = vec![opt(&s.default_job, job_label(&s.default_job))];
                for j in &s.jobs {
                    if *j != s.default_job {
                        opts.push(opt(j, job_label(j)));
                    }
                }
                let mut help = format!("Enter opens modes and channels for {} {}. Use Space to tick several modes and Tab to set MHz for each.", s.name, s.serial);
                if !s.busy.is_empty() {
                    help.push_str(&format!(" {} is using it now.", s.busy));
                }
                if let Some(usb) = d.usb.get(&i) { help.push_str(&format!(" {usb}.")); }
                let active = self.saved_mode(i);
                f.push(Field::choice(&format!("xng.sdr.{i}"), &format!("{} {}", s.name, s.serial), active, opts, &help));
            }
            if !d.airband.is_empty() && !d.modes.values().any(|v| v.contains("airband@")) {
                f.push(Field::text("xng.airband", "Airband directory", &d.airband, "Saved directory channels in MHz. Use nearest to refresh. Manual radio channels take precedence.", false));
            }
            if d.xng.is_empty() || d.systemd {
                f.push(Field::header("Station service"));
            }
            if self.det.xng.is_empty() {
                f.push(Field::choice("xng.method", "Install xng", "auto",
                    vec![opt("auto", "Native, then Docker"), opt("native","Native only"),opt("docker","Docker only")],
                    "Auto tries the native binary first and falls back to Docker. Choose Native only to prevent installing Docker for xng."));
            }
            if d.systemd {
                f.push(Field::choice(
                    "xng.autoupdate",
                    "Weekly updates",
                    if d.xng.is_empty() || d.auto_update { "yes" } else { "no" },
                    yes_no("Update xng automatically", "I'll update it myself"),
                    "A systemd timer moves xng to the newest release once a week and keeps your configuration.",
                ));
            }
            if !d.decoders.is_empty() && d.xng.is_empty() {
                f.push(Field::choice(
                    "xng.takeover",
                    "Decoders already here",
                    "yes",
                    yes_no("xng takes over from them", "Leave them running"),
                    &format!("Found: {}. xng can take over their SDRs, station names, gain and frequencies, and stop them without removing them. You can switch back at any time.", d.decoders.join(", ")),
                ));
            }
        }

        crate::feeds::fields(self, &mut f);

        if wants_position {
            f.push(Field::header("Receiver position"));
            let need = self.sel_adsb;
            f.push(Field::text("lat", "Latitude", &d.lat, "Decimal degrees, for example 38.6800. Puts the station on the map (rounded), finds airband channels near you and centers maps.", need));
            f.push(Field::text("lon", "Longitude", &d.lon, "Decimal degrees, for example -120.9900. West is negative.", need));
            if self.sel_adsb || self.sel_xng || self.sel_apps.iter().any(|id|
                matches!(id.as_str(), "readsb" | "ultrafeeder" | "airplanes-live" | "plane-watch")) {
                f.push(Field::text("alt", "Antenna altitude", "", "Above sea level, for example 120m or 394ft. MLAT needs it.", need));
            }
        }

        if self.sel_adsb {
            f.push(Field::header("ADS-B for Airframes' partners"));
            f.push(Field::text("adsb.name", "Name on the MLAT map", &d.hostname, "Shown on Airplanes.Live's MLAT map.", false));
            f.push(Field::text("adsb.pwkey", "Plane Watch API key", "", "Optional. Make a feeder at atc.plane.watch to get one; blank feeds Airplanes.Live only.", false));
        }

        if !self.sel_dec.is_empty() {
            f.push(Field::header("Classic decoders"));
            f.push(Field::choice(
                "dec.method",
                "Install from",
                "binary",
                vec![opt("binary", "Ready-made binaries"), opt("source", "Source, compiled here"), opt("docker", "Docker containers")],
                "Binaries are quickest. Compiling takes a while on a small machine.",
            ));
            let region = if d.region.is_empty() { "north_america".to_string() } else { d.region.clone() };
            f.push(Field::choice(
                "dec.region",
                "Region",
                &region,
                vec![opt("north_america", "North America"), opt("europe", "Europe"), opt("asia_pacific", "Asia Pacific")],
                "Picks the frequencies to listen on.",
            ));
            f.push(Field::choice("dec.sdr", "SDR type", "rtlsdr", vec![opt("rtlsdr", "RTL-SDR"), opt("airspy", "Airspy"), opt("sdrplay", "SDRplay")], ""));
            let mut devices = vec![opt("", "Auto · free RTL-SDR")];
            for (i, s) in d.sdrs.iter().enumerate().filter(|(_, s)| s.kind == "rtlsdr" && s.busy.is_empty()) {
                devices.push((self.sdr_key(i), format!("{} {}", s.name, s.serial)));
            }
            if devices.len() > 1 {
                for id in &self.sel_dec {
                    f.push(Field::choice(&format!("device.{id}"), &format!("{id} radio"), "", devices.clone(), "RTL-SDR only. Each classic decoder needs a dedicated device. Leave at Auto to use an available one."));
                }
            }
            if self.sel_dec.len() == 1 {
                f.push(Field::text("dec.freq", "Frequencies", "", "Leave blank to use the regional plan. Enter values separated by spaces in this decoder's usual units.", false));
            }
            f.push(Field::choice("dec.service", "Start decoder", "yes",
                yes_no("Start automatically", "Manual start"),
                "Manual start prepares the decoder and leaves it stopped. Existing services keep running."));
            f.push(Field::text("dec.station", "Station ident", &d.station, "Classic decoders use the ident from your Airframes station page. UUID and QUIC are available in xng.", false));
        }

        f.extend(app_fields);

        f.push(Field::header("Finish"));
        f.push(Field::choice(
            "report",
            "Install report",
            "no",
            vec![opt("no", "Don't send"), opt("yes", "Send it")],
            "Helps fix installs that fail. It holds the installer version, OS, architecture, SDR types, modes and the step that failed; nothing that identifies you or the station.",
        ));
        f.push(Field { id: "preview".into(), label: "Preview plan".into(), value: String::new(), kind: FKind::Button, help: "Check radio assignments, routes and settings with the installer. Nothing is installed. Return here to make changes.".into(), required: false });
        let returning = self.sel_xng && !self.det.xng.is_empty();
        f.push(Field { id: "install".into(), label: if returning { "Apply changes" } else { "Install now" }.into(), value: String::new(), kind: FKind::Button, help: if returning { "Updates the station configuration and restarts xng. Existing apps stay installed." } else { "Starts installation. Press P to check the plan without making changes." }.into(), required: false });

        // Keep the draft when the operator returns to the catalog to add an app.
        for prev in &self.fields {
            if prev.id.is_empty() { continue; }
            if let Some(field) = f.iter_mut().find(|field| field.id == prev.id) {
                if let Some(index) = prev.id.strip_prefix("xng.sdr.").and_then(|n| n.parse::<usize>().ok()) {
                    field.value = self.sdr_plan(index);
                } else if field.kind == prev.kind {
                    field.value.clone_from(&prev.value);
                }
            }
        }
        self.fields = f;
        self.fcur = self.fields.iter().position(|x| x.kind != FKind::Header && self.field_visible(x)).unwrap_or(0);
        self.fscroll = 0;
        self.editing = None;
    }

    /// Names of the ticked apps that have no native install here
    fn docker_only_selected(&self) -> Vec<String> {
        self.sel_apps.iter().filter(|id| !self.det.app_native.contains(id)).filter_map(|id| self.app(id).map(|a| a.name.clone())).collect()
    }

    /// Resolved method, including mixed native and Docker installations.
    fn app_runs(&self, id: &str) -> Option<&'static str> {
        if self.value("apps.method") == "docker" || !self.det.native {
            Some("docker")
        } else if self.det.app_native.iter().any(|a| a == id) {
            Some("native")
        } else if self.value("apps.method") == "auto" {
            Some("docker")
        } else {
            None
        }
    }

    pub(crate) fn value(&self, id: &str) -> String {
        self.fields.iter().find(|f| f.id == id).map(|f| f.value.trim().to_string()).unwrap_or_default()
    }

    // A suggested default on a fresh radio can yield to an app. Saved
    // sessions and explicit mode/channel edits need a deliberate change.
    fn app_displaces_xng(&self, i: usize) -> bool {
        if !self.sel_xng { return false; }
        let plan = self.sdr_plan(i);
        !matches!(plan.as_str(), "" | "off") &&
            (!self.det.xng.is_empty() || plan != self.det.sdrs[i].default_job)
    }

    /// The SDR an app setting holds, as an index into the detected SDRs.
    fn app_sdr_indexes(&self) -> Vec<(usize, String)> {
        self.app_sdr_fields().into_iter().map(|(i, name, _)| (i, name)).collect()
    }

    /// The same, with the form field each choice was made in.
    fn app_sdr_fields(&self) -> Vec<(usize, String, usize)> {
        let mut out = Vec::new();
        for (at, f) in self.fields.iter().enumerate() {
            if !f.id.starts_with("app.") || f.value.is_empty() {
                continue;
            }
            let mut parts = f.id.splitn(3, '.');
            let (_, app, key) = (parts.next(), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let is_sdr = self.app(app).map(|a| a.fields.iter().any(|c| c.key == key && c.kind == "sdr")).unwrap_or(false);
            // An app being left out holds no SDR
            if key == "SDR" && self.value(&format!("app.{app}.RUN")) == "manual" {
                continue;
            }
            if !is_sdr || self.app_runs(app).is_none() {
                continue;
            }
            if let Some(i) = (0..self.det.sdrs.len()).find(|i| self.sdr_key(*i) == f.value) {
                let name = self.app(app).map(|a| a.name.clone()).unwrap_or_default();
                out.push((i, name, at));
            }
        }
        out
    }

    /// The installer's arguments for what was chosen, or the field to fix.
    pub fn build_args(&self) -> Result<Vec<String>, (usize, String)> {
        self.plan_args(false)
    }

    pub(crate) fn plan_args(&self, exporting: bool) -> Result<Vec<String>, (usize, String)> {
        if let Some(id) = &self.editing_profile {
            return self.profile_args(id);
        }
        if self.sel_xng && !self.det.xng.is_empty() {
            if let Some(id) = self.sel_apps.iter().find(|id| self.det.profiles.contains(id)) {
                return Err((self.field_index("apps.method"), format!("Untick {id}. Press R on it to edit separately.")));
            }
        }
        if self.sel_apps.contains("readsb") && self.sel_apps.contains("ultrafeeder") {
            return Err((self.field_index("apps.method"), "Ultrafeeder includes readsb. Untick one in the catalog.".into()));
        }
        if self.sel_adsb && self.sel_apps.iter().any(|id| matches!(id.as_str(), "airplanes-live" | "plane-watch" | "ultrafeeder" | "readsb")) {
            return Err((self.field_index("apps.method"), "Untick the ADS-B shortcut to use separate clients.".into()));
        }
        if self.sel_apps.contains("acars-bridge") && !self.value("app.acars-bridge.AB_DESTINATION").is_empty() &&
            self.value("app.acars-bridge.AB_DESTINATION_PORT").is_empty() {
            return Err((self.field_index("app.acars-bridge.AB_DESTINATION_PORT"), "Supply a destination port for this bridge.".into()));
        }
        if self.sel_apps.contains("hfdl-observer") && self.value("app.hfdl-observer.SOURCE") == "web888" {
            for (key, message) in [
                ("HOST", "Enter the Web-888 address."),
                ("PORT", "Use a receiver port from 1 to 65535."),
                ("RECEIVERS", "Choose between 1 and 13 receivers."),
                ("STATION", "Enter a station name for the Airframes feed."),
            ] {
                let id = format!("app.hfdl-observer.{key}");
                let v = self.value(&id);
                let valid = match key {
                    "RECEIVERS" => matches!(v.parse::<u8>(), Ok(1..=13)),
                    "PORT" => matches!(v.parse::<u16>(), Ok(1..)),
                    "STATION" => self.value("app.hfdl-observer.AIRFRAMES") != "true" ||
                        ((2..=40).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))),
                    _ => !v.is_empty(),
                };
                if !valid { return Err((self.field_index(&id), message.into())); }
            }
        }
        for (i, f) in self.fields.iter().enumerate() {
            if !self.field_visible(f) { continue; }
            if f.required && f.kind == FKind::Text && f.value.trim().is_empty() {
                return Err((i, format!("{} is needed.", f.label)));
            }
        }
        let coord = |id: &str, max: f64| -> Result<String, (usize, String)> {
            let v = self.value(id);
            if v.is_empty() {
                return Ok(v);
            }
            match v.parse::<f64>() {
                Ok(x) if x.abs() <= max => Ok(v),
                _ => Err((self.fields.iter().position(|f| f.id == id).unwrap_or(0), format!("That isn't a {}: use decimal degrees.", if max > 90.0 { "longitude" } else { "latitude" }))),
            }
        };
        let (lat, lon) = (coord("lat", 90.0)?, coord("lon", 180.0)?);
        if lat.is_empty() != lon.is_empty() {
            let i = self.fields.iter().position(|f| f.id == if lat.is_empty() { "lat" } else { "lon" }).unwrap_or(0);
            return Err((i, "Give both latitude and longitude, or neither.".into()));
        }

        let mut a: Vec<String> = vec!["-y".into()];
        a.push(if self.value("report") == "yes" { "--report".into() } else { "--no-report".into() });
        if !lat.is_empty() {
            a.extend(["--lat".into(), lat, "--lon".into(), lon]);
        }
        if self.sel_xng {
            if !self.det.xng.is_empty() {
                a.push("reconfigure".into());
            }
            a.push("xng".into());
            match self.value("xng.signin").as_str() {
                "yes" => a.push("--sign-in".into()),
                "no" => a.push("--no-sign-in".into()),
                _ => {}
            }
            let station = self.value("xng.station");
            if !station.is_empty() {
                if !station.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || !(2..=40).contains(&station.len()) {
                    let i = self.fields.iter().position(|f| f.id == "xng.station").unwrap_or(0);
                    return Err((i, "Use 2–40 letters, digits, - or _ for the station name.".into()));
                }
                a.extend(["--station-id".into(), station]);
            }
            let uuid = self.value("xng.uuid").to_ascii_lowercase();
            if !uuid.is_empty() {
                if uuid != "legacy" && !valid_station_uuid(&uuid) {
                    return Err((self.field_index("xng.uuid"), "Use a station UUID (8-4-4-4-12), legacy or blank.".into()));
                }
                a.extend(["--station-uuid".into(), uuid]);
            }
            a.extend(["--transport".into(), self.value("xng.transport")]);
            let method = self.value("xng.method");
            if matches!(method.as_str(), "native" | "docker") {
                a.extend(["--xng-method".into(), method]);
            }
            let taken: Vec<usize> = self.app_sdr_indexes().into_iter().map(|(i, _)| i).collect();
            // A fresh export must survive USB reordering and the change to
            // --no-sign-in. A migration is different: detect has no map of
            // legacy SDRs to jobs. Let the engine restore their assignments
            // before applying the operator's edits, just as on live setup.
            let fresh_export = exporting && self.det.xng.is_empty();
            let pin_defaults = fresh_export && self.det.decoders.is_empty();
            let mut modes = Vec::new();
            let mut changed = false;
            let mut active = false;
            let mut adsb = false;
            let mut auto_airband = false;
            let mut manual_airband = false;
            for (i, s) in self.det.sdrs.iter().enumerate() {
                let v = self.value(&format!("xng.sdr.{i}"));
                if fresh_export {
                    let key = self.sdr_key(i);
                    if key.contains([',', '=']) || key.contains(char::is_whitespace)
                        || self.det.sdrs.iter().enumerate().any(|(j, other)| j != i && other.serial == key) {
                        return Err((self.field_index(&format!("xng.sdr.{i}")), "Give each SDR a unique serial before exporting.".into()));
                    }
                }
                if taken.contains(&i) {
                    if self.app_displaces_xng(i) {
                        return Err((self.field_index(&format!("xng.sdr.{i}")), "Turn off this xng radio before assigning it to an app.".into()));
                    }
                    if pin_defaults || (!self.det.xng.is_empty() && !self.saved_mode(i).starts_with("keep-")) {
                        changed |= self.saved_mode(i) != "off";
                        modes.push(format!("{}=off", self.sdr_key(i)));
                    }
                    continue;
                }
                if v.is_empty() || v.starts_with("keep-") || (pin_defaults && !s.busy.is_empty() && v == s.default_job) {
                    if pin_defaults { modes.push(format!("{}=off", self.sdr_key(i))); }
                    continue;
                }
                let at = self.fields.iter().position(|f| f.id == format!("xng.mhz.{i}"))
                    .unwrap_or_else(|| self.field_index(&format!("xng.sdr.{i}")));
                let mut jobs = Vec::new();
                for item in self.sdr_plan(i).split(':') {
                    let (mode, raw) = item.split_once('@').unwrap_or((item, ""));
                    if !s.jobs.iter().any(|j| j == mode) && mode != s.default_job && mode != "off" {
                        return Err((at, format!("Choose a supported mode for {}.", s.name)));
                    }
                    if mode == "adsb" {
                        if adsb || self.sel_apps.contains("readsb") || self.sel_apps.contains("ultrafeeder") {
                            return Err((at, "Choose one ADS-B source for Beast port 30005.".into()));
                        }
                        adsb = true;
                    }
                    let freq = radio::channels(mode, raw).map_err(|msg| (at, msg.to_owned()))?;
                    auto_airband |= mode == "airband" && freq.is_empty();
                    manual_airband |= mode == "airband" && !freq.is_empty();
                    jobs.push(if freq.is_empty() { mode.to_owned() } else { format!("{mode}@{freq}") });
                }
                let selected = jobs.join(":");
                active |= selected != "off";
                changed |= selected != self.saved_mode(i);
                // New installs keep implicit defaults so legacy decoder migration
                // and unsigned airband fallback can still choose the right job.
                if pin_defaults || selected != s.default_job || !self.det.xng.is_empty() {
                    modes.push(format!("{}={selected}", self.sdr_key(i)));
                }
            }
            if !active {
                let id = if self.det.sdrs.is_empty() { "xng.empty" } else { "xng.sdr.0" };
                return Err((self.field_index(id), "Assign a free SDR to xng or untick xng in the catalog.".into()));
            }
            if !modes.is_empty() && (self.det.xng.is_empty() || changed) {
                a.extend(["--modes".into(), modes.join(",")]);
            }
            let airband = self.value("xng.airband");
            if auto_airband && !manual_airband && !airband.is_empty() {
                a.extend(["--airband".into(), airband]);
            }
            if self.det.systemd {
                a.push(if self.value("xng.autoupdate") == "no" { "--no-auto-update".into() } else { "--auto-update".into() });
            }
            if pin_defaults || self.value("xng.takeover") == "no" {
                a.push("--keep-old-decoders".into());
            }
        }
        if self.sel_adsb {
            a.push("adsb".into());
            a.extend(["--alt".into(), self.value("alt")]);
            let name = self.value("adsb.name");
            if !name.is_empty() {
                a.extend(["--mlat-name".into(), name]);
            }
            let key = self.value("adsb.pwkey");
            if !key.is_empty() {
                a.extend(["--planewatch-key".into(), key]);
            }
        }
        if !self.sel_dec.is_empty() {
            a.extend(self.sel_dec.iter().cloned());
            a.extend(["--method".into(), self.value("dec.method"), "--region".into(), self.value("dec.region"), "--sdr".into(), self.value("dec.sdr")]);
            let mut devices = Vec::new();
            let mut used = BTreeSet::new();
            for id in &self.sel_dec {
                let field = format!("device.{id}");
                let device = self.value(&field);
                if device.is_empty() { continue; }
                if self.value("dec.sdr") != "rtlsdr" { continue; }
                if !used.insert(device.clone()) || self.app_sdr_indexes().iter().any(|(i, _)| self.sdr_key(*i) == device) {
                    return Err((self.field_index(&field), "Choose a separate radio for each decoder.".into()));
                }
                devices.push(format!("{id}={device}"));
            }
            if !devices.is_empty() {
                a.extend(["--device".into(), devices.join(",")]);
            }
            if self.value("dec.service") == "no" { a.push("--no-service".into()); }
            let freq = self.value("dec.freq");
            if !freq.is_empty() {
                if !crate::settings::valid_frequencies(&freq) {
                    return Err((self.field_index("dec.freq"), "Use positive frequencies separated by spaces.".into()));
                }
                a.extend(["--freq".into(), freq]);
            }
            let station = self.value("dec.station");
            if !station.is_empty() && !self.sel_xng {
                a.extend(["--station-id".into(), station]);
            }
        }
        // Two apps can't share one SDR
        let held = self.app_sdr_fields();
        for (n, (i, name, at)) in held.iter().enumerate() {
            if let Some((_, other, _)) = held[..n].iter().find(|(j, _, _)| j == i) {
                return Err((*at, format!("{other} and {name} are both set to the same SDR. Give each one of its own.")));
            }
        }
        if !self.sel_apps.is_empty() {
            a.extend(["--app-method".into(), self.value("apps.method")]);
        }
        for id in &self.sel_apps {
            if self.app_runs(id).is_none() {
                return Err((self.field_index("apps.method"), format!("Choose Docker to install {id}.")));
            }
            a.push(id.clone());
            let Some(app) = self.app(id) else { continue };
            let run = self.value(&format!("app.{id}.RUN"));
            if run == "local" || run == "feed" {
                let field = |key: &str| self.fields.iter().position(|f| f.id == format!("app.{id}.{key}")).unwrap_or(0);
                if run == "feed" && self.value(&format!("app.{id}.STATION")).is_empty()
                    && (!self.sel_xng || self.value("xng.station").is_empty()) {
                    return Err((field("STATION"), "Enter the station ID to feed Airframes.".into()));
                }
                if id == "inmarsat-sniffer" {
                    let sat = self.value("app.inmarsat-sniffer.SAT");
                    let mode = self.value("app.inmarsat-sniffer.MODE");
                    if sat == "choose" {
                        return Err((field("SAT"), "Choose the satellite your antenna points at.".into()));
                    }
                    if mode != "aero" && (sat == "F1" || run == "feed") {
                        return Err((field("MODE"), "F1 and Airframes forwarding both require Aero mode.".into()));
                    }
                    if mode == "full" {
                        let radio = self.value("app.inmarsat-sniffer.SDR");
                        if !self.det.sdrs.iter().enumerate().any(|(i, s)|
                            s.kind == "hackrf" && (radio.is_empty() || self.sdr_key(i) == radio)) {
                            return Err((field("SDR"), "Full reception requires a HackRF.".into()));
                        }
                    }
                }
                if id == "aero-cli" && self.value("app.aero-cli.MHZ").is_empty() {
                    return Err((field("MHZ"), "Enter the receiver frequency for Aero in MHz.".into()));
                }
            }
            for cf in &app.fields {
                if run == "manual" && cf.key != "RUN" { continue; }
                let fid = format!("app.{}.{}", id, cf.key);
                let Some(f) = self.fields.iter().find(|f| f.id == fid) else { continue };
                if !self.field_visible(f) { continue; }
                let v = f.value.trim();
                if v.is_empty() || (v == field_default(cf) && cf.kind != "sdr") {
                    continue;
                }
                a.extend(["--set".into(), format!("{}.{}={}", id, cf.key, v)]);
            }
        }
        crate::feeds::append(self, &mut a)?;
        Ok(a)
    }

    fn step_field(&mut self, delta: i32) {
        let n = self.fields.len() as i32;
        let mut c = self.fcur as i32;
        for _ in 0..n {
            c = (c + delta).rem_euclid(n);
            if self.fields[c as usize].kind != FKind::Header && self.field_visible(&self.fields[c as usize]) {
                break;
            }
        }
        self.fcur = c as usize;
        self.review_offset = 0;
    }

    fn cycle(&mut self, delta: i32) {
        let f = &mut self.fields[self.fcur];
        if let FKind::Choice(opts) = &f.kind {
            if opts.is_empty() {
                return;
            }
            let i = opts.iter().position(|(v, _)| *v == f.value).unwrap_or(0) as i32;
            f.value = opts[(i + delta).rem_euclid(opts.len() as i32) as usize].0.clone();
            if let Some(index) = f.id.strip_prefix("xng.sdr.") {
                let key = format!("xng.mhz.{index}");
                let channel = radio::channel_help(&f.value);
                let at = self.fcur + 1;
                if self.fields.get(at).is_some_and(|f| f.id == key) {
                    self.fields.remove(at);
                }
                if let Some((default, help)) = channel {
                    self.fields.insert(at, Field::text(&key, "Receiver MHz", default, help, true));
                }
            }
        }
    }

    // ---- running the installer -----------------------------------------

    fn request_run(&mut self, title: &str, args: Vec<String>, sudo: bool) {
        if sudo && !engine::sudo_ready() {
            if !engine::has_sudo() {
                self.message = "This needs administrator rights, and sudo isn't installed. Run the installer as root.".into();
                return;
            }
            self.pending_sudo = Some(Pending { title: title.into(), args });
            return;
        }
        self.start_run(title, args);
    }

    pub fn start_run(&mut self, title: &str, args: Vec<String>) {
        self.log.clear();
        self.raw.clear();
        self.steps.clear();
        self.exit = None;
        self.preview = args.first().is_some_and(|arg| arg == "plan");
        self.run_counts = !matches!(args.first().map(String::as_str), Some("status" | "catalog" | "plan"));
        self.log_up = 0;
        self.log_path.clear();
        self.run_title = title.to_string();
        self.run_started = Instant::now();
        self.last_keepalive = Instant::now();
        self.message.clear();
        match self.engine.run(&args, self.log_width.clamp(40, 200) as u16) {
            Ok(r) => {
                self.run = Some(r);
                self.screen = Screen::Run;
            }
            Err(e) => self.message = format!("The installer couldn't be started: {e}"),
        }
    }

    /// Takes in new output; called on every tick.
    pub fn tick(&mut self) {
        let Some(run) = self.run.as_mut() else { return };
        let mut got = Vec::new();
        let mut closed = false;
        loop {
            match run.lines.try_recv() {
                Ok(l) => got.push(l),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    closed = true;
                    break;
                }
            }
        }
        for l in got {
            let plain = ansi::strip(&l);
            if let Some(step) = plain.strip_prefix("==> ") {
                self.steps.push(step.trim().to_string());
            }
            self.raw.push(plain);
            for row in wrap(ansi::parse(&l), self.log_width.max(20)) {
                self.log.push(row);
                if self.log_up > 0 {
                    self.log_up += 1;
                }
            }
        }
        if closed {
            let code = self.run.as_mut().and_then(|r| r.child.wait().ok()).and_then(|s| s.code()).unwrap_or(1);
            self.run = None;
            self.exit = Some(code);
            if self.run_counts {
                self.result = code;
            }
            self.run_secs = self.run_started.elapsed().as_secs();
            if !self.preview { self.save_log(); }
        } else if self.run_counts && self.last_keepalive.elapsed().as_secs() >= 60 {
            self.last_keepalive = Instant::now();
            std::thread::spawn(engine::sudo_keepalive);
        }
    }

    fn save_log(&mut self) {
        use std::os::unix::fs::OpenOptionsExt;
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let path = std::env::temp_dir().join(format!("airframes-installer-{secs}-{}.log", std::process::id()));
        let text = self.raw.join("\n") + "\n";
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path) {
            if std::io::Write::write_all(&mut f, text.as_bytes()).is_ok() {
                self.log_path = path.display().to_string();
            }
        }
    }

    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    fn kill(&mut self) {
        if let Some(r) = self.run.as_mut() {
            let _ = r.child.kill();
        }
    }

    fn upgrade_target(&self) -> Option<&str> {
        match &self.items[self.cursor].kind {
            Kind::Xng if !self.det.xng.is_empty() => Some("xng"),
            Kind::Decoder(id) | Kind::App(id) if self.det.profiles.contains(id) => Some(id),
            _ => None,
        }
    }

    fn confirm_upgrade(&mut self, id: &str) {
        self.confirm = Some(Confirm {
            text: format!("Update {id} using its saved settings? The service may restart."),
            action: ConfirmAction::Run {
                title: format!("Updating {id}"),
                args: vec!["-y".into(), "--no-report".into(), "update".into(), id.into()],
                sudo: true,
            },
        });
    }

    pub(crate) fn do_action(&mut self, a: Action) {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        match a {
            Action::Status => self.request_run("Status report", s(&["status"]), false),
            Action::Catalog => self.request_run("Checking catalog", s(&["catalog", "check"]), false),
            Action::Reconfigure => {
                if self.det.sdrs.is_empty() {
                    self.message = "Connect your SDR and press F5 to edit xng.".into();
                    return;
                }
                if self.selected_count() > usize::from(self.sel_xng) {
                    self.message = "Untick other clients to edit xng alone.".into();
                    return;
                }
                self.sel_xng = true;
                self.sel_dec.clear();
                self.build_fields();
                self.message.clear();
                self.screen = Screen::Config;
            }
            Action::Update => self.confirm_upgrade("xng"),
            Action::Fix => self.confirm = Some(Confirm {
                text: "Apply automatic repairs? The station may restart.".into(),
                action: ConfirmAction::Run { title: "Repairing the station".into(), args: s(&["-y", "--no-report", "fix"]), sudo: true },
            }),
            Action::SignIn => self.request_run("Signing in to Airframes", s(&["--no-report", "sign-in"]), true),
            Action::AutoUpdate(on) => self.request_run("Weekly updates", s(&["auto-update", if on { "on" } else { "off" }]), true),
            Action::RestoreDecoders => {
                self.confirm = Some(Confirm {
                    text: "Stop xng and start the decoders it took over again?".into(),
                    action: ConfirmAction::Run { title: "Switching back to the old decoders".into(), args: s(&["-y", "--no-report", "restore-decoders"]), sudo: true },
                })
            }
            Action::Uninstall => {
                self.confirm = Some(Confirm {
                    text: "Remove the xng station? Its configuration and sign-in stay, so setting it up again is quick.".into(),
                    action: ConfirmAction::Run { title: "Removing the xng station".into(), args: s(&["-y", "--no-report", "uninstall"]), sudo: true },
                })
            }
        }
    }

    // ---- keys -----------------------------------------------------------

    pub fn key(&mut self, k: KeyEvent) {
        let ctrl_c = k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c');
        if self.export.is_some() {
            self.export_key(k);
            return;
        }
        if let Some(c) = self.confirm.take() {
            match k.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => match c.action {
                    ConfirmAction::Run { title, args, sudo } => self.request_run(&title, args, sudo),
                    ConfirmAction::Kill => self.kill(),
                    ConfirmAction::Rescan => self.rescan = true,
                },
                _ => {}
            }
            return;
        }
        match self.screen {
            Screen::Home => self.key_home(k, ctrl_c),
            Screen::Config => self.key_config(k, ctrl_c),
            Screen::Run => self.key_run(k, ctrl_c),
        }
    }

    fn key_home(&mut self, k: KeyEvent, ctrl_c: bool) {
        if ctrl_c {
            self.quit = true;
            return;
        }
        if let Some(mut query) = self.search.take() {
            match k.code {
                KeyCode::Esc => { self.cursor = self.search_origin; self.message.clear(); return; }
                KeyCode::Enter => {
                    self.search = Some(query);
                    if self.search_hits().is_empty() {
                        self.message = "No match. Edit your search or press Esc.".into();
                    } else {
                        self.search = None;
                        self.message.clear();
                    }
                    return;
                }
                KeyCode::Backspace => { query.pop(); }
                KeyCode::Char(c) if !c.is_control() => query.push(c),
                _ => {}
            }
            self.message.clear();
            self.search = Some(query);
            let hits = self.search_hits();
            let idx = hits.iter().position(|i| *i == self.cursor).unwrap_or(0);
            let pos = match k.code {
                KeyCode::Down => (idx + 1) % hits.len().max(1),
                KeyCode::Up => idx.checked_sub(1).unwrap_or(hits.len().saturating_sub(1)),
                _ => 0,
            };
            if let Some(hit) = hits.get(pos) { self.cursor = *hit; }
            return;
        }
        self.message.clear();
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('/') => {
                self.search_origin = self.cursor;
                self.search = Some(String::new());
            },
            KeyCode::F(5) if !self.fields.is_empty() => {
                self.confirm = Some(Confirm { text: "Discard these draft settings and rescan the receiver?".into(), action: ConfirmAction::Rescan });
            }
            KeyCode::F(5) => self.rescan = true,
            KeyCode::Char('u' | 'U') => {
                if let Some(id) = self.upgrade_target().map(str::to_owned) {
                    self.confirm_upgrade(&id);
                }
            }
            KeyCode::Char('c' | 'C') => self.do_action(Action::Catalog),
            KeyCode::Char('s' | 'S') => self.do_action(Action::Status),
            KeyCode::Char('r' | 'R') => {
                if let Some(id) = self.upgrade_target().map(str::to_owned) {
                    self.edit_saved_client(&id);
                } else if matches!(self.items[self.cursor].kind, Kind::App(_) | Kind::Decoder(_)) {
                    self.message = "No saved settings for this client. Enter opens setup.".into();
                } else if !self.det.xng.is_empty() {
                    self.do_action(Action::Reconfigure);
                }
            },
            KeyCode::Tab | KeyCode::BackTab => {
                let delta = if k.code == KeyCode::Tab { 1 } else { -1 };
                for _ in 0..self.items.len() {
                    self.step_cursor(delta);
                    if self.cursor > 0 && self.items[self.cursor - 1].kind == Kind::Header { break; }
                }
            }
            KeyCode::Up | KeyCode::Char('k') => self.step_cursor(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step_cursor(1),
            KeyCode::PageUp => (0..8).for_each(|_| self.step_cursor(-1)),
            KeyCode::PageDown => (0..8).for_each(|_| self.step_cursor(1)),
            KeyCode::Home => {
                self.cursor = 0;
                self.step_cursor(1)
            }
            KeyCode::End => {
                self.cursor = self.items.len() - 1;
            }
            KeyCode::Char(' ') | KeyCode::Char('x') => self.toggle(),
            KeyCode::Char('d') | KeyCode::Delete | KeyCode::Backspace => {
                if let Kind::App(id) = self.items[self.cursor].kind.clone() {
                    if self.det.app_how.contains_key(&id) {
                        let name = self.app(&id).map(|a| a.name.clone()).unwrap_or_default();
                        self.confirm = Some(Confirm {
                            text: format!("Remove {name} and its settings?"),
                            action: ConfirmAction::Run { title: format!("Removing {name}"), args: vec!["-y".into(), "uninstall".into(), id], sudo: true },
                        });
                    }
                }
            }
            KeyCode::Enter | KeyCode::Right => {
                if let Kind::Action(a) = self.items[self.cursor].kind.clone() {
                    self.do_action(a);
                    return;
                }
                if self.selected_count() == 0 {
                    if let Some(id) = self.upgrade_target().map(str::to_owned) {
                        self.edit_saved_client(&id);
                        return;
                    }
                    self.toggle();
                }
                if self.selected_count() > 0 {
                    self.build_fields();
                    self.message.clear();
                    self.screen = Screen::Config;
                }
            }
            _ => {}
        }
    }

    fn search_hits(&self) -> Vec<usize> {
        let q = self.search.as_deref().unwrap_or("").to_lowercase();
        self.items.iter().enumerate().filter_map(|(i, it)| {
            let id = match &it.kind { Kind::App(id) => id.as_str(), _ => "" };
            let compact = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            (it.kind != Kind::Header && (compact(&it.title).contains(&compact(&q)) || (!id.is_empty() && compact(id).contains(&compact(&q))))).then_some(i)
        }).collect()
    }

    fn key_config(&mut self, k: KeyEvent, ctrl_c: bool) {
        if let Some(mut picker) = self.picker.take() {
            match picker.key(k.code) {
                radio::ResultKey::Continue if !ctrl_c => self.picker = Some(picker),
                radio::ResultKey::Apply(value) => {
                    self.fields[self.fcur].value = value;
                    if self.fields.get(self.fcur + 1).is_some_and(|f| f.id.starts_with("xng.mhz.")) {
                        self.fields.remove(self.fcur + 1);
                    }
                }
                _ => {}
            }
            return;
        }
        if let Some(mut buf) = self.editing.take() {
            match k.code {
                KeyCode::Enter | KeyCode::Down | KeyCode::Tab => {
                    self.fields[self.fcur].value = buf.trim().to_string();
                    self.step_field(1);
                }
                KeyCode::Up => {
                    self.fields[self.fcur].value = buf.trim().to_string();
                    self.step_field(-1);
                }
                KeyCode::Esc => {}
                KeyCode::Backspace => {
                    buf.pop();
                    self.editing = Some(buf);
                }
                KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                    buf.push(c);
                    self.editing = Some(buf);
                }
                KeyCode::Char('u') => self.editing = Some(String::new()),
                _ => self.editing = Some(buf),
            }
            return;
        }
        if ctrl_c {
            self.quit = true;
            return;
        }
        self.message.clear();
        let kind = self.fields[self.fcur].kind.clone();
        if let Some(i) = self.fields[self.fcur].id.strip_prefix("xng.sdr.").and_then(|id| id.parse::<usize>().ok()) {
            if matches!(k.code, KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l')) {
                if let Some((_, owner)) = self.app_sdr_indexes().iter().find(|(index, _)| *index == i && !self.app_displaces_xng(i)) {
                    self.message = format!("Choose a different SDR for {owner} first.");
                    return;
                }
                if matches!(k.code, KeyCode::Enter | KeyCode::Char(' ')) {
                    if let FKind::Choice(opts) = kind {
                        let jobs = opts.into_iter().map(|(job, _)| job).collect();
                        self.picker = Some(radio::Picker::new(&self.fields[self.fcur].label, jobs, &self.sdr_plan(i)));
                    }
                    return;
                }
            }
        }
        match k.code {
            KeyCode::Esc => {
                if self.editing_profile.take().is_some() { self.fields = std::mem::take(&mut self.resume_fields); }
                self.screen = Screen::Home;
            }
            KeyCode::F(2) if self.editing_profile.is_none() => {
                self.advanced = !self.advanced;
                if !self.field_visible(&self.fields[self.fcur]) { self.step_field(1); }
                self.message = if self.advanced { "All relevant settings shown." } else { "Basic settings and your changes shown." }.into();
            }
            KeyCode::Char(c) if kind == FKind::Text && !c.is_control() => {
                self.editing = Some(c.to_string());
            }
            KeyCode::Char('q') => {
                if self.editing_profile.take().is_some() { self.fields = std::mem::take(&mut self.resume_fields); }
                self.screen = Screen::Home;
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => self.step_field(-1),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.step_field(1),
            KeyCode::Left | KeyCode::Char('h') => self.cycle(-1),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') if kind != FKind::Text && kind != FKind::Button => self.cycle(1),
            KeyCode::Char('i') if kind != FKind::Text => self.fcur = self.fields.len() - 1,
            KeyCode::Char('e' | 'E') if kind == FKind::Button => self.open_export(),
            KeyCode::Char('p' | 'P') if kind != FKind::Text => self.preview_plan(),
            KeyCode::PageDown | KeyCode::PageUp if kind == FKind::Button && self.review_limit > 0 => {
                self.review_offset = if k.code == KeyCode::PageDown {
                    (self.review_offset + 4).min(self.review_limit)
                } else { self.review_offset.saturating_sub(4) };
            }
            KeyCode::PageDown | KeyCode::PageUp => {
                let delta = if k.code == KeyCode::PageDown { 1 } else { -1 };
                for _ in 0..self.fields.len() {
                    self.step_field(delta);
                    if self.fcur > 0 && self.fields[self.fcur - 1].kind == FKind::Header { break; }
                }
            }
            KeyCode::End => { self.review_offset = 0; self.fcur = self.fields.len() - 1; },
            KeyCode::Home => {
                self.fcur = 0;
                self.step_field(1)
            }
            KeyCode::Enter => match kind {
                FKind::Text => self.editing = Some(self.fields[self.fcur].value.clone()),
                FKind::Choice(_) => self.cycle(1),
                FKind::Button if self.fields[self.fcur].id == "preview" => self.preview_plan(),
                FKind::Button => self.install(),
                FKind::Header => {}
            },
            KeyCode::Backspace if kind == FKind::Text => self.editing = Some(String::new()),
            _ => {}
        }
    }

    fn preview_plan(&mut self) {
        match self.build_args() {
            Ok(mut args) => {
                args.insert(0, "plan".into());
                self.request_run("Preview · no changes", args, self.editing_profile.is_some());
            }
            Err((i, msg)) => {
                self.fcur = i;
                self.message = msg;
            }
        }
    }

    fn install(&mut self) {
        match self.build_args() {
            Ok(args) if self.editing_profile.is_some() => {
                let id = self.editing_profile.as_deref().unwrap_or_default();
                let note = if matches!(self.value("routes").as_str(), "replace" | "clear") { " Replace saved routes as shown." } else { "" };
                self.confirm = Some(Confirm {
                    text: if self.value("dec.service") == "no" {
                        format!("Prepare files for {id}? Any running service will stay up.")
                    } else { format!("Apply these changes to {id}?{note} The service may restart.") },
                    action: ConfirmAction::Run { title: format!("Reconfiguring {id}"), args, sudo: true },
                });
            }
            Ok(args) if self.sel_apps.iter().chain(self.sel_dec.iter()).any(|id| self.det.profiles.contains(id)) => {
                self.confirm = Some(Confirm {
                    text: "Replace saved client settings and feeds with this plan? Services may restart.".into(),
                    action: ConfirmAction::Run { title: "Applying station plan".into(), args, sudo: true },
                });
            }
            Ok(args) if args.iter().any(|arg| arg == "reconfigure") => {
                self.confirm = Some(Confirm {
                    text: "Apply these changes and restart the xng station?".into(),
                    action: ConfirmAction::Run { title: "Reconfiguring xng".into(), args, sudo: true },
                });
            }
            Ok(args) if self.value("xng.takeover") == "yes" => {
                self.confirm = Some(Confirm {
                    text: "Switch to xng and stop the previous decoders?".into(),
                    action: ConfirmAction::Run { title: "Switching to xng".into(), args, sudo: true },
                });
            }
            Ok(args) => self.request_run("Installing", args, true),
            Err((i, msg)) => {
                self.fcur = i;
                self.message = msg;
            }
        }
    }

    fn key_run(&mut self, k: KeyEvent, ctrl_c: bool) {
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.log_up = (self.log_up + 1).min(self.log.len()),
            KeyCode::Down | KeyCode::Char('j') => self.log_up = self.log_up.saturating_sub(1),
            KeyCode::PageUp => self.log_up = (self.log_up + 15).min(self.log.len()),
            KeyCode::PageDown => self.log_up = self.log_up.saturating_sub(15),
            KeyCode::End | KeyCode::Char('G') => self.log_up = 0,
            KeyCode::Home | KeyCode::Char('g') => self.log_up = self.log.len(),
            _ => {}
        }
        if self.running() {
            if ctrl_c || k.code == KeyCode::Char('q') {
                self.confirm = Some(Confirm { text: "Stop the installer where it is? What is already installed stays.".into(), action: ConfirmAction::Kill });
            }
            return;
        }
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            _ if ctrl_c => self.quit = true,
            KeyCode::Enter | KeyCode::Esc => {
                if self.preview {
                    self.screen = Screen::Config;
                    self.message = if self.exit == Some(0) { "Plan checked. No changes made." } else { "Adjust settings and preview again." }.into();
                    return;
                }
                if !self.run_counts {
                    self.screen = Screen::Home;
                    return;
                }
                self.rescan = true;
            }
            _ => {}
        }
    }

    // ---- drawing ---------------------------------------------------------

    pub fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        f.render_widget(Block::default().style(Style::default().bg(theme::navy())), area);
        if area.width < 60 || area.height < 16 {
            let p = Paragraph::new("The window is too small for the installer.\nMake it at least 60 by 16, or run it with --plain.")
                .alignment(Alignment::Center)
                .style(Style::default().fg(theme::amber()));
            f.render_widget(p, area);
            return;
        }
        let [head, body, foot] = Layout::vertical([Constraint::Length(2), Constraint::Min(5), Constraint::Length(2)]).areas(area);
        self.draw_header(f, head);
        if let Some(dialog) = &mut self.export {
            dialog.draw(f, Rect { height: body.height + foot.height, ..body });
            return;
        }
        if let Some(picker) = &self.picker {
            picker.draw(f, Rect { height: body.height + foot.height, ..body });
            return;
        }
        match self.screen {
            Screen::Home => self.draw_home(f, body),
            Screen::Config => self.draw_config(f, body),
            Screen::Run => self.draw_run(f, body),
        }
        self.draw_footer(f, foot);
        if let Some(c) = &self.confirm {
            let w = (c.text.len() as u16 + 8).clamp(40, area.width - 4);
            let inner = w.saturating_sub(4).max(1);
            let h = (c.text.len() as u16).div_ceil(inner) + 5;
            let r = Rect { x: (area.width - w) / 2, y: (area.height.saturating_sub(h)) / 2, width: w, height: h.min(area.height) };
            f.render_widget(Clear, r);
            let block = Block::default().borders(Borders::ALL).border_type(BorderType::Rounded).border_style(Style::default().fg(theme::amber())).style(Style::default().bg(theme::navy()));
            let text = vec![
                Line::from(Span::styled(c.text.clone(), Style::default().fg(theme::text()))),
                Line::default(),
                Line::from(vec![
                    Span::styled(" y ", Style::default().fg(theme::navy()).bg(theme::amber()).add_modifier(Modifier::BOLD)),
                    Span::styled(" yes    ", Style::default().fg(theme::text())),
                    Span::styled(" n ", Style::default().fg(theme::navy()).bg(theme::dim()).add_modifier(Modifier::BOLD)),
                    Span::styled(" no", Style::default().fg(theme::text())),
                ]),
            ];
            f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }).block(block.padding(ratatui::widgets::Padding::horizontal(1))), r);
        }
    }

    fn draw_header(&self, f: &mut Frame, area: Rect) {
        let t = if self.running() { self.started.elapsed().as_secs_f32() } else { 0.0 };
        let crumb = match self.screen {
            Screen::Home => "Choose what to set up",
            Screen::Config if self.picker.is_some() => "Modes and channels",
            Screen::Config if self.fields[self.fcur].kind == FKind::Button => "Review station",
            Screen::Config if self.editing_profile.is_some() => "Edit saved settings",
            Screen::Config => "Station settings",
            Screen::Run => self.run_title.as_str(),
        };
        let left = Line::from(vec![
            Span::styled(" ✈ ", Style::default().fg(theme::cyan())),
            Span::styled("AIRFRAMES", Style::default().fg(theme::amber()).add_modifier(Modifier::BOLD)),
            Span::styled(" INSTALLER ", Style::default().fg(theme::text()).add_modifier(Modifier::BOLD)),
            Span::styled(format!("v{}", self.version), Style::default().fg(theme::dim())),
            Span::styled("  ›  ", Style::default().fg(theme::faint())),
            Span::styled(crumb.to_string(), Style::default().fg(theme::cyan())),
        ]);
        f.render_widget(Paragraph::new(left), Rect { height: 1, ..area });
        let d = &self.det;
        if !d.os.is_empty() && area.width > 90 {
            let right = format!("{} {} · {} ", d.distro, d.arch, d.hostname).chars().take(area.width.saturating_sub(60) as usize).collect::<String>();
            f.render_widget(Paragraph::new(Span::styled(right, Style::default().fg(theme::dim()))).alignment(Alignment::Right), Rect { height: 1, ..area });
        }
        intro::spectrum(f.buffer_mut(), Rect { y: area.y + 1, height: 1, ..area }, t);
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let key = |k: &str, what: &str| {
            vec![
                Span::styled(format!(" {k} "), Style::default().fg(theme::navy()).bg(theme::cyan()).add_modifier(Modifier::BOLD)),
                Span::styled(format!(" {what}  "), Style::default().fg(theme::text())),
            ]
        };
        let mut spans: Vec<Span> = Vec::new();
        let mut hint = String::new();
        match self.screen {
            Screen::Home if self.search.is_some() => {
                hint = format!(" Find   /{}▏   {} matches", self.search.as_deref().unwrap_or(""), self.search_hits().len());
                spans.extend(key("↑↓", "match"));
                spans.extend(key("enter", "jump"));
                spans.extend(key("esc", "close"));
            }
            Screen::Home => {
                hint = if self.det.xng.is_empty() { " C  Catalog    S  Status    F5  Rescan    Tab  Next group" }
                    else { " R  Reconfigure   C  Catalog   S  Status   F5  Rescan   Tab  Groups" }.into();
                spans.extend(key("↑↓", "move"));
                if !matches!(self.items[self.cursor].kind, Kind::Action(_)) {
                    spans.extend(key("space", "tick"));
                }
                let n = self.selected_count();
                let enter = if matches!(self.items[self.cursor].kind, Kind::Action(_)) { "open".into() }
                    else if n > 0 { format!("continue with {n}") } else { "choose".into() };
                spans.extend(key("enter", &enter));
                if self.upgrade_target().is_some() {
                    spans.extend(key("u", "update"));
                    hint = " R  Edit    U  Update with saved settings    C  Catalog".into();
                }
                spans.extend(key("/", "find"));
                if matches!(&self.items[self.cursor].kind, Kind::App(id) if self.det.app_how.contains_key(id)) {
                    spans.extend(key("d", "remove"));
                }
                spans.extend(key("q", "quit"));
            }
            Screen::Config => {
                if self.editing.is_some() {
                    spans.extend(key("enter", "keep"));
                    spans.extend(key("ctrl+u", "clear"));
                    spans.extend(key("esc", "cancel"));
                } else {
                    hint = if self.fields[self.fcur].kind == FKind::Button {
                        if self.review_limit > 0 { " E  Export --config    PgUp/PgDn  Read full plan" }
                        else { " E  Export --config for scripts    P  Preview" }.into()
                    } else if self.editing_profile.is_some() {
                        " Blank keeps saved settings    End  Review".into()
                    } else {
                        format!(" F2  {}    PgUp/PgDn  Section    End  Review", if self.advanced { "Basic" } else { "Advanced" })
                    };
                    spans.extend(key("↑↓", "move"));
                    match self.fields[self.fcur].kind {
                        FKind::Text => {
                            spans.extend(key("enter", "edit"));
                            spans.extend(key("end", "review"));
                        }
                        FKind::Button => {
                            spans.extend(key("e", "export"));
                            if self.fields[self.fcur].id == "preview" {
                                spans.extend(key("enter", "preview"));
                            } else {
                                spans.extend(key("enter", "apply"));
                                spans.extend(key("p", "preview"));
                            }
                        }
                        _ if self.fields[self.fcur].id.starts_with("xng.sdr.") => {
                            spans.extend(key("enter", "modes + MHz"));
                            spans.extend(key("←→", "preset"));
                        }
                        _ => {
                            spans.extend(key("←→", "change"));
                            spans.extend(key("p", "preview"));
                        }
                    }
                    spans.extend(key("esc", "back"));
                }
            }
            Screen::Run => {
                spans.extend(key("↑↓", "scroll"));
                if self.running() {
                    spans.extend(key("q", "stop"));
                } else {
                    spans.extend(key("enter", if self.preview { "back to settings" } else { "back to the start" }));
                    spans.extend(key("q", "quit"));
                }
            }
        }
        let msg = if self.message.is_empty() { Line::from(Span::styled(hint, Style::default().fg(theme::dim()))) }
            else { Line::from(Span::styled(format!(" {}", self.message), Style::default().fg(theme::amber()))) };
        f.render_widget(Paragraph::new(vec![msg, Line::from(spans)]), area);
    }

    pub(crate) fn panel(title: &str) -> Block<'static> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme::faint()))
            .title(Span::styled(format!(" {title} "), Style::default().fg(theme::amber()).add_modifier(Modifier::BOLD)))
            .padding(ratatui::widgets::Padding::horizontal(1))
    }

    fn draw_home(&mut self, f: &mut Frame, area: Rect) {
        let [left, right] = Layout::horizontal([Constraint::Percentage(49), Constraint::Percentage(51)]).areas(area);
        let block = Self::panel(&format!("Station catalog · {} selected", self.selected_count()));
        let inner = block.inner(left);
        f.render_widget(block, left);
        let rows = inner.height as usize;
        if self.cursor < self.scroll + 1 {
            self.scroll = self.cursor.saturating_sub(1);
        }
        if self.cursor >= self.scroll + rows {
            self.scroll = self.cursor + 1 - rows;
        }
        let mut lines: Vec<Line> = Vec::new();
        for (i, it) in self.items.iter().enumerate().skip(self.scroll).take(rows) {
            let here = i == self.cursor;
            if it.kind == Kind::Header {
                lines.push(Line::from(Span::styled(it.title.clone(), Style::default().fg(theme::dim()).add_modifier(Modifier::BOLD))));
                continue;
            }
            let sel = self.is_selected(&it.kind);
            let mark = match (&it.kind, sel) {
                (Kind::Action(_), _) => " ▸ ",
                (_, true) => "[✓]",
                (_, false) => "[ ]",
            };
            let base = if here { Style::default().fg(theme::navy()).bg(theme::cyan()).add_modifier(Modifier::BOLD) } else { Style::default().fg(theme::text()) };
            let mark_style = if here {
                base
            } else if sel {
                Style::default().fg(theme::green()).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::dim())
            };
            let tag_style = if here {
                base
            } else if it.tag.contains("running") || it.tag.contains("active") || it.tag.starts_with("installed · ") {
                Style::default().fg(theme::green())
            } else if it.tag == "recommended" {
                Style::default().fg(theme::cyan())
            } else {
                Style::default().fg(theme::amber())
            };
            let w = inner.width as usize;
            let tag = if it.title.chars().count() + it.tag.chars().count() + 7 > w { "" } else { it.tag.as_str() };
            let title: String = it.title.chars().take(w.saturating_sub(5 + tag.chars().count())).collect();
            let pad = w.saturating_sub(5 + title.chars().count() + tag.chars().count());
            lines.push(Line::from(vec![
                Span::styled(if here { "❯" } else { " " }, base),
                Span::styled(mark, mark_style),
                Span::styled(format!(" {title}"), base),
                Span::styled(" ".repeat(pad), base),
                Span::styled(tag.to_string(), tag_style),
            ]));
        }
        f.render_widget(Paragraph::new(lines), inner);

        let [detail, machine] = Layout::vertical([Constraint::Min(6), Constraint::Length((self.det.sdrs.len() as u16 + 8).min(area.height / 2))]).areas(right);
        let (title, body) = self.detail();
        f.render_widget(Paragraph::new(body).wrap(Wrap { trim: true }).block(Self::panel(&title)), detail);
        f.render_widget(Paragraph::new(self.machine()).wrap(Wrap { trim: false }).block(Self::panel(&format!("Receiver · {} SDRs", self.det.sdrs.len()))), machine);
    }

    fn machine(&self) -> Vec<Line<'static>> {
        let d = &self.det;
        let label = |s: &str| Span::styled(format!("{s:<9}"), Style::default().fg(theme::dim()));
        let val = |s: String| Span::styled(s, Style::default().fg(theme::text()));
        let mut lines = Vec::new();
        if d.sdrs.is_empty() {
            lines.push(Line::from(vec![label("SDRs"), Span::styled("none found on USB", Style::default().fg(theme::amber()))]));
        }
        for (i, s) in d.sdrs.iter().enumerate() {
            let mut spans = vec![label(if i == 0 { "SDRs" } else { "" }), Span::styled("● ", Style::default().fg(theme::green())), val(format!("{} {}", s.name, s.serial))];
            if !s.busy.is_empty() {
                spans.push(Span::styled(format!("  in use by {}", s.busy), Style::default().fg(theme::amber())));
            } else if let Some(usb) = d.usb.get(&i) {
                spans.push(Span::styled(format!("  {usb}"), Style::default().fg(theme::dim())));
            }
            lines.push(Line::from(spans));
        }
        for note in &d.hardware_notes {
            lines.push(Line::from(Span::styled(format!("! {note}"), Style::default().fg(theme::amber()))));
        }
        let xng = if d.xng.is_empty() { "not installed".to_string() } else { format!("{} ({}), {}", d.xng_version, d.xng, d.xng_state) };
        lines.push(Line::from(vec![label("xng"), val(xng)]));
        if !d.station.is_empty() {
            lines.push(Line::from(vec![label("Station"), val(d.station.clone())]));
        }
        lines.push(Line::from(vec![label("System"), val(format!("{} {} ({})", d.os, d.arch, d.distro))]));
        if !d.signin.is_empty() {
            lines.push(Line::from(vec![label("Account"), val(d.signin.clone())]));
        }
        let mut found: Vec<String> = d.adsb.clone();
        found.extend(d.decoders.clone());
        if !found.is_empty() {
            lines.push(Line::from(vec![label("Running"), val(found.join(", "))]));
        }
        lines.push(Line::from(vec![label("Docker"), val(if d.docker { "installed".into() } else { "not installed (only needed if you choose it)".into() })]));
        lines
    }

    fn detail(&self) -> (String, Vec<Line<'static>>) {
        let it = &self.items[self.cursor];
        let p = |s: &str| Line::from(Span::styled(s.to_string(), Style::default().fg(theme::text())));
        let dim = |s: String| Line::from(Span::styled(s, Style::default().fg(theme::dim())));
        let fact = |k: &str, v: String| Line::from(vec![Span::styled(format!("{k:<10}"), Style::default().fg(theme::dim())), Span::styled(v, Style::default().fg(theme::cyan()))]);
        let mut out: Vec<Line> = Vec::new();
        let title;
        match &it.kind {
            Kind::Xng => {
                title = if self.det.xng.is_empty() { "Start with xng" } else { "Your xng station" }.to_string();
                if self.det.sdrs.is_empty() {
                    out.push(p("Connect an SDR, then press F5 to scan again. Other apps can be set up independently."));
                } else if self.det.xng.is_empty() {
                    out.push(p("Press Enter to set up xng. Choose compatible modes and channels on each radio, then check your plan."));
                } else {
                    out.push(p("Press R to edit this station. Check for updates with C or inspect reception with S."));
                    out.push(fact("Name", self.det.station.clone()));
                    if !self.det.station_uuid.is_empty() { out.push(fact("UUID", self.det.station_uuid.clone())); }
                }
                out.push(Line::default());
                out.push(fact("Feeds", "Airframes · QUIC first by default".into()));
                out.push(fact("Modes", "ACARS, VDL2, HFDL, AIS, ADS-B, airband, satellite and more".into()));
                out.push(Line::default());
                out.push(dim("To combine xng with a viewer, tick xng with Space, find ACARS Hub or HFDL Observer with / and tick it too.".into()));
            }
            Kind::Adsb => {
                title = "ADS-B for partners".to_string();
                out.push(p("Send 1090 MHz data to Airplanes.Live with MLAT. Add a Plane.Watch key for a second feed. Airframes receives other signals directly."));
                out.push(Line::default());
                out.push(p("It uses the ADS-B decoder already running here (xng, readsb, PiAware, ...) or installs readsb when there is none."));
                out.push(Line::default());
                out.push(fact("Needs", "antenna position and altitude".into()));
            }
            Kind::Decoder(id) => {
                let d = DECODERS.iter().find(|d| d.0 == id).unwrap();
                title = d.1.to_string();
                if self.det.profiles.contains(id) {
                    out.push(p("R edits saved settings. U updates with them. Space selects a fresh setup."));
                }
                out.push(p(d.2));
                out.push(Line::default());
                out.push(dim("The separate decoders are for people who want them. xng does the same jobs in one program, so they can't be ticked together with it.".into()));
            }
            Kind::App(id) => {
                let a = self.app(id).unwrap();
                title = a.name.clone();
                if self.det.profiles.contains(id) {
                    out.push(p("R edits saved settings. U updates with them. Space selects a fresh setup."));
                    out.push(Line::default());
                }
                match id.as_str() {
                    "acarshub" => out.push(p("View and search local messages in your browser. Select xng with ACARS Hub to keep feeding Airframes and send a local copy.")),
                    "acars-router" => out.push(p("Select xng and ACARS Hub to route a copy of decoded messages to the local viewer.")),
                    "hfdl-observer" => out.push(p("Use passive mode with xng HFDL, or select a Web-888 network receiver.")),
                    _ => out.push(p(&a.description)),
                }
                out.push(Line::default());
                if !a.web_port.is_empty() {
                    out.push(fact("Web page", format!("port {}", a.web_port)));
                }
                if a.needs_sdr {
                    out.push(fact("Needs", format!("an SDR of its own ({})", a.sdr_types.join(", "))));
                }
                if !a.ports.is_empty() {
                    out.push(fact("Ports", a.ports.iter().map(|p| p.rsplit(':').nth(1).unwrap_or(p).to_string()).collect::<Vec<_>>().join(", ")));
                }
                if a.image.starts_with("airframes-local/") {
                    out.push(fact("Source commit", a.version.chars().take(12).collect()));
                } else {
                    if !a.image.is_empty() {
                        out.push(fact("Image", a.image.rsplit('/').next().unwrap_or(&a.image).to_string()));
                    }
                    out.push(fact("Version", a.version.chars().take(28).collect()));
                }
                for n in &a.notes {
                    out.push(Line::default());
                    out.push(dim(n.clone()));
                }
                out.push(Line::default());
                out.push(dim(if a.image.is_empty() {
                    "Native ARM install only. Start manually on a free radio.".to_string()
                } else if matches!(id.as_str(), "acars-bridge" | "hfdl-observer") {
                    "Runs in Docker. Check the input and output addresses before starting.".to_string()
                } else if a.image.starts_with("airframes-local/") {
                    "Built locally from pinned source. Manual launch by default. Desktop clients need a graphical session.".to_string()
                } else if !self.det.native {
                    "Runs in a Docker container on this system. The same app Airwaves OS offers.".to_string()
                } else if self.det.app_native.contains(&a.id) {
                    "Choose native installation or a Docker container on the next screen.".to_string()
                } else {
                    "Only published as a Docker container; there is no native install. The same app Airwaves OS offers.".to_string()
                }));
            }
            Kind::Action(a) => {
                let (t, text) = match a {
                    Action::Status => ("Status report", "Checks the station and prints a report you can paste when asking for help. It holds no passwords or tokens, and changes nothing."),
                    Action::Catalog => ("Check catalog", "Compare the installer and installed versions against the published catalog. No software is changed."),
                    Action::Reconfigure => ("Reconfigure xng", "Edit saved station identity, radios, channels and routes. Existing apps stay installed until you remove them."),
                    Action::Update => ("Update xng", "Moves xng to the latest release and keeps its configuration."),
                    Action::Fix => ("Find and fix problems", "Looks for the common ones and repairs them: xng stopped or failed, SDR permissions, the TV tuner driver holding an SDR, a wrong clock, an SDR whose serial changed, the weekly update."),
                    Action::SignIn => ("Sign in", "Signs in to Airframes with a code on the website and puts this station on your account."),
                    Action::AutoUpdate(true) => ("Weekly updates", "Turns on the weekly timer that updates xng."),
                    Action::AutoUpdate(false) => ("Weekly updates", "Turns off the weekly timer that updates xng."),
                    Action::RestoreDecoders => ("Switch back", "Stops xng and starts the decoders it took over again (acarsdec, dumpvdl2, dumphfdl, vdlm2dec, AIS-catcher)."),
                    Action::Uninstall => ("Remove xng", "Stops xng and removes it. The configuration and sign-in stay, so setting it up again is quick."),
                };
                title = t.to_string();
                out.push(p(text));
            }
            Kind::Header => title = String::new(),
        }
        (title, out)
    }

    fn draw_config(&mut self, f: &mut Frame, area: Rect) {
        let visible = self.visible_rows();
        let current = visible.iter().position(|i| *i == self.fcur).unwrap_or(0);
        let reviewing = self.fields[self.fcur].kind == FKind::Button;
        let [left, right] = if reviewing && area.width < 88 {
            // A half-width review hides most routes on a small SSH screen.
            let [review, buttons] = Layout::vertical([Constraint::Min(7), Constraint::Length(4)]).areas(area);
            [buttons, review]
        } else {
            Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(area)
        };
        let block = Self::panel(&format!("Settings · {} / {}", current + 1, visible.len()));
        let inner = block.inner(left);
        f.render_widget(block, left);
        let rows = inner.height as usize;
        if reviewing && area.width < 88 {
            self.fscroll = visible.len().saturating_sub(2);
        } else if current < self.fscroll + 1 {
            self.fscroll = current.saturating_sub(1);
        } else if current >= self.fscroll + rows {
            self.fscroll = current + 1 - rows;
        }
        let taken = if self.editing_profile.is_none() { self.app_sdr_indexes() } else { Vec::new() };
        let w = inner.width as usize;
        let label_w = (w * 45 / 100).clamp(14, 30);
        let mut lines: Vec<Line> = Vec::new();
        let mut cursor_at: Option<(u16, u16)> = None;
        for &i in visible.iter().skip(self.fscroll).take(rows) {
            let fd = &self.fields[i];
            let here = i == self.fcur;
            match &fd.kind {
                FKind::Header => {
                    lines.push(Line::from(Span::styled(fd.label.to_uppercase(), Style::default().fg(theme::dim()).add_modifier(Modifier::BOLD))));
                }
                FKind::Button => {
                    let st = if here { Style::default().fg(theme::navy()).bg(theme::green()).add_modifier(Modifier::BOLD) } else { Style::default().fg(theme::green()).add_modifier(Modifier::BOLD) };
                    lines.push(Line::from(vec![Span::raw(if here { "❯ " } else { "  " }), Span::styled(format!("  ▶  {}  ", fd.label), st)]));
                }
                _ => {
                    let label: String = fd.label.chars().take(label_w - 1).collect();
                    let lab_style = if here { Style::default().fg(theme::amber()).add_modifier(Modifier::BOLD) } else { Style::default().fg(theme::text()) };
                    let mut spans = vec![Span::styled(if here { "❯ " } else { "  " }, Style::default().fg(theme::amber())), Span::styled(format!("{label:<label_w$}"), lab_style)];
                    let room = w.saturating_sub(label_w + 6);
                    // An SDR given to an app is no longer xng's to use
                    let app_owner = fd.id.strip_prefix("xng.sdr.").and_then(|n| n.parse::<usize>().ok()).and_then(|n| taken.iter().find(|(i, _)| *i == n)).map(|(_, name)| name.clone());
                    if let Some(owner) = app_owner {
                        if let Some(n) = fd.id.strip_prefix("xng.sdr.").and_then(|s| s.parse().ok()).filter(|n| self.app_displaces_xng(*n)) {
                            spans.push(Span::styled(format!("  ! {} + {owner}", self.sdr_plan(n)), Style::default().fg(theme::amber())));
                        } else {
                            spans.push(Span::styled(format!("  used by {owner}"), Style::default().fg(theme::dim())));
                        }
                    } else if here && self.editing.is_some() {
                        let buf = self.editing.clone().unwrap_or_default();
                        let shown: String = if export::is_credential(&fd.id, &buf) { "•".repeat(buf.chars().count().min(room)) } else {
                            buf.chars().rev().take(room).collect::<Vec<_>>().into_iter().rev().collect()
                        };
                        cursor_at = Some((inner.x + 2 + label_w as u16 + shown.chars().count() as u16, inner.y + lines.len() as u16));
                        spans.push(Span::styled(format!("{shown:<room$}"), Style::default().fg(theme::text()).bg(theme::faint())));
                    } else if let FKind::Choice(opts) = &fd.kind {
                        let many = opts.len() > 1;
                        let v: String = fd.shown().chars().take(room).collect();
                        let st = if here { Style::default().fg(theme::cyan()).add_modifier(Modifier::BOLD) } else { Style::default().fg(theme::cyan()) };
                        spans.push(Span::styled(if many && here { "‹ " } else { "  " }, Style::default().fg(theme::dim())));
                        spans.push(Span::styled(v, st));
                        spans.push(Span::styled(if many && here { " ›" } else { "" }, Style::default().fg(theme::dim())));
                    } else {
                        let v = fd.shown();
                        let (text, st) = if v.is_empty() {
                            let empty = if self.editing_profile.is_some() { "keep saved" } else if fd.required { "required" } else if matches!(fd.id.as_str(), "xng.uuid" | "xng.station") { "auto" } else { "optional" };
                            (empty.to_string(), Style::default().fg(if fd.required { theme::amber() } else { theme::dim() }))
                        } else if fd.secret() {
                            ("•".repeat(v.chars().count().min(room)), Style::default().fg(theme::text()))
                        } else {
                            (v.chars().take(room).collect(), Style::default().fg(theme::text()))
                        };
                        spans.push(Span::raw("  "));
                        spans.push(Span::styled(text, st));
                    }
                    lines.push(Line::from(spans));
                }
            }
        }
        f.render_widget(Paragraph::new(lines), inner);
        if let Some((x, y)) = cursor_at {
            f.set_cursor_position((x.min(inner.x + inner.width - 1), y));
        }

        let fd = &self.fields[self.fcur];
        if fd.kind == FKind::Button {
            self.draw_review(f, right);
            return;
        }
        let mut help: Vec<Line> = vec![Line::from(Span::styled(fd.help.clone(), Style::default().fg(theme::text())))];
        if self.editing_profile.is_some() {
            f.render_widget(Paragraph::new(help).wrap(Wrap { trim: true }).block(Self::panel(&fd.label)), right);
            return;
        }
        if fd.id == "xng.uuid" && !fd.value.is_empty() {
            help.insert(0, Line::from(Span::styled(fd.value.clone(), Style::default().fg(theme::cyan()))));
        }
        if fd.id.starts_with("xng.sdr.") {
            help.insert(0, Line::from(Span::styled(fd.shown(), Style::default().fg(theme::cyan()))));
            for note in &self.det.hardware_notes {
                help.push(Line::from(Span::styled(note.clone(), Style::default().fg(theme::amber()))));
            }
        }
        if let FKind::Choice(opts) = &fd.kind {
            if opts.len() > 1 && !fd.id.starts_with("xng.sdr.") {
                help.push(Line::default());
                // Keep the chosen option in view when the list is long
                let room = (right.height.saturating_sub(self.selected_count() as u16 + 9) as usize).max(3);
                let at = opts.iter().position(|(v, _)| *v == fd.value).unwrap_or(0);
                let from = if opts.len() > room { at.saturating_sub(room / 2).min(opts.len() - room) } else { 0 };
                for (v, l) in opts.iter().skip(from).take(room) {
                    let on = *v == fd.value;
                    help.push(Line::from(Span::styled(format!("{} {}", if on { "●" } else { "○" }, l), Style::default().fg(if on { theme::cyan() } else { theme::dim() }))));
                }
            }
        }
        let [help_area, sum_area] = Layout::vertical([Constraint::Min(5), Constraint::Length((self.selected_count() as u16 + 2).min(area.height / 3))]).areas(right);
        f.render_widget(Paragraph::new(help).wrap(Wrap { trim: true }).block(Self::panel(&fd.label.clone())), help_area);
        let mut sum: Vec<Line> = Vec::new();
        let dot = |s: String| Line::from(vec![Span::styled("● ", Style::default().fg(theme::green())), Span::styled(s, Style::default().fg(theme::text()))]);
        if self.sel_xng {
            sum.push(dot("xng station".into()));
        }
        if self.sel_adsb {
            sum.push(dot("ADS-B for partners".into()));
        }
        for d in &self.sel_dec {
            sum.push(dot(d.clone()));
        }
        for a in &self.sel_apps {
            let name = self.app(a).map(|a| a.name.clone()).unwrap_or_default();
            sum.push(dot(match self.app_runs(a) {
                Some("native") => format!("{name} · native"),
                Some(_) => format!("{name} · Docker"),
                None => format!("{name} · left out"),
            }));
        }
        f.render_widget(Paragraph::new(sum).block(Self::panel("Selected")), sum_area);
    }

    fn draw_review(&mut self, f: &mut Frame, area: Rect) {
        let mut lines = Vec::new();
        let mut row = |label: &str, value: String| {
            lines.push(Line::from(vec![
                Span::styled(format!("{label:<10}"), Style::default().fg(theme::dim())),
                Span::styled(value, Style::default().fg(theme::text())),
            ]));
        };
        let args = self.build_args();
        let held = self.app_sdr_indexes();
        let mut ingest = crate::feeds::Ingest::default();
        if self.sel_xng {
            let ports = self.value("xng.transport") == "ports";
            let sign_in = !self.det.signin.is_empty() || self.value("xng.signin") == "yes";
            for i in 0..self.det.sdrs.len() {
                if !held.iter().any(|(index, _)| *index == i) {
                    ingest.add(&self.sdr_plan(i), ports, sign_in);
                }
            }
        }
        if let Some(id) = &self.editing_profile {
            row("Edit", id.clone());
            for field in &self.fields {
                if field.value.is_empty() || !self.field_visible(field) || (field.id == "routes" && field.value=="keep") { continue; }
                let value = if field.secret() { "updated".to_owned() } else { field.shown() };
                row("Change", format!("{} · {value}",field.label));
            }
        } else {
            if self.sel_xng {
                let ident = self.value("xng.station");
                row("Station", if ident.is_empty() { "automatic name".into() } else { ident });
                let uuid = self.value("xng.uuid");
                row("Identity", if uuid.is_empty() {
                    if self.det.station_uuid.is_empty() { "automatic" } else { "keep UUID" }.into()
                } else if uuid == "legacy" { "legacy idents".into() } else { format!("UUID {}…", uuid.chars().take(8).collect::<String>()) });
                if ingest.eligible {
                    row("Airframes", self.value("xng.transport"));
                } else {
                    row("Airframes", "No xng ingest for these modes".into());
                }
                let list = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>().join(", ");
                if !ingest.gateway.is_empty() {
                    row("Gateway", format!("{} if supported", list(&ingest.gateway)));
                }
                if !ingest.local.is_empty() { row("Local", list(&ingest.local)); }
                if !ingest.opt_in.is_empty() { row("Opt-in", format!("{} local by default", list(&ingest.opt_in))); }
                if ingest.atc { row("ATC", "Airband when signed in".into()); }
                row("Account", match self.value("xng.signin").as_str() {
                    "yes" => "sign in on apply", "keep" => "keep signed in", _ => "skip sign-in",
                }.into());
                for (i, _) in self.det.sdrs.iter().enumerate() {
                    let job = held.iter().find(|(index, _)| *index == i).map(|(_, name)| name.clone())
                        .unwrap_or_else(|| radio::display(&self.sdr_plan(i)));
                    row(&self.sdr_key(i), job);
                }
                if self.det.sdrs.is_empty() { row("Radios", "No SDR plugged in".into()); }
                if self.det.xng.is_empty() { row("Install", self.value("xng.method")); }
                if self.det.systemd { row("Weekly", self.value("xng.autoupdate")); }
            }
            if self.sel_adsb {
                row("Partners", if self.value("adsb.pwkey").is_empty() { "Airplanes.Live" } else { "Airplanes.Live, Plane.Watch" }.into());
            }
            for id in &self.sel_dec {
                let device = self.value(&format!("device.{id}"));
                row("Decoder", format!("{id} · {}", if self.value("dec.sdr") == "rtlsdr" && !device.is_empty() { device } else { self.value("dec.sdr") }));
            }
            if !self.sel_dec.is_empty() {
                row("Auto start", self.value("dec.service"));
                if !self.value("dec.freq").is_empty() { row("Channels", self.value("dec.freq")); }
            }
            for id in &self.sel_apps { row(self.app_runs(id).unwrap_or("skipped"), id.clone()); }
            if self.sel_xng && self.sel_apps.contains("acarshub") {
                row("Viewer", if self.sel_apps.contains("acars-router") { "xng → Router → Hub" } else { "xng → ACARS Hub" }.into());
            }
            if self.sel_apps.contains("hfdl-observer") {
                row("Observer", self.value("app.hfdl-observer.SOURCE"));
                if self.value("app.hfdl-observer.SOURCE") == "web888" {
                    row("Airframes", self.value("app.hfdl-observer.AIRFRAMES"));
                    row("Local Hub", self.value("app.hfdl-observer.HUB"));
                } else if !self.sel_xng || !(0..self.det.sdrs.len()).any(|i| self.sdr_plan(i).contains("hfdl")) {
                    row("Input", "Needs local HFDL data".into());
                }
            }
            if let Ok(args) = &args {
                if let Some(route) = args.windows(2).find(|a| a[0] == "--feeds") {
                    let routes = route[1].split(',').filter(|&id| {
                        id != "airframes" || ingest.eligible || !self.sel_dec.is_empty()
                    }).collect::<Vec<_>>();
                    if !routes.is_empty() { row("Routes", routes.join(", ")); }
                }
            }
            row("Report", self.value("report"));
        }
        let mut detail = Vec::new();
        if let Err((_, message)) = args {
            detail.insert(0, Line::from(Span::styled(message, Style::default().fg(theme::amber()))));
        }
        if self.value("dec.service") == "no" {
            detail.push(Line::from(Span::styled("Manual start won't stop a running decoder.", Style::default().fg(theme::amber()))));
        }
        if self.value("xng.takeover") == "yes" {
            detail.push(Line::from(Span::styled("Existing decoders will stop.", Style::default().fg(theme::amber()))));
        }
        detail.extend(lines);
        detail.push(Line::default());
        detail.push(Line::from(Span::styled(self.fields[self.fcur].help.clone(), Style::default().fg(theme::cyan()))));
        let width = area.width.saturating_sub(4).max(8) as usize;
        let rows = area.height.saturating_sub(2) as usize;
        let text: Vec<_> = detail.into_iter().flat_map(|line| wrap(line, width)).collect();
        self.review_limit = text.len().saturating_sub(rows);
        self.review_offset = self.review_offset.min(self.review_limit);
        let title = if self.review_limit > 0 {
            format!("Review · {}–{} of {}", self.review_offset + 1, self.review_offset + rows, text.len())
        } else { "Review".into() };
        f.render_widget(Paragraph::new(text).scroll((self.review_offset as u16, 0)).block(Self::panel(&title)), area);
    }

    fn draw_run(&mut self, f: &mut Frame, area: Rect) {
        let wide = area.width >= 100;
        let [left, right] = Layout::horizontal([Constraint::Length(if wide { 36 } else { 0 }), Constraint::Min(20)]).areas(area);
        let secs = if self.running() { self.run_started.elapsed().as_secs() } else { self.run_secs };
        let spin = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'][(self.started.elapsed().as_millis() / 90 % 10) as usize];
        if wide {
            let mut lines: Vec<Line> = Vec::new();
            let n = self.steps.len();
            let rows = left.height.saturating_sub(5) as usize;
            for (i, s) in self.steps.iter().enumerate().skip(n.saturating_sub(rows)) {
                let last = i + 1 == n;
                let (mark, st) = if last && self.running() {
                    (spin.to_string(), Style::default().fg(theme::amber()).add_modifier(Modifier::BOLD))
                } else if last && self.exit.unwrap_or(0) != 0 {
                    ("✗".to_string(), Style::default().fg(theme::red()).add_modifier(Modifier::BOLD))
                } else {
                    ("✓".to_string(), Style::default().fg(theme::green()))
                };
                let text: String = s.chars().take(left.width.saturating_sub(7) as usize).collect();
                lines.push(Line::from(vec![Span::styled(format!("{mark} "), st), Span::styled(text, if last { Style::default().fg(theme::text()) } else { Style::default().fg(theme::dim()) })]));
            }
            if lines.is_empty() {
                lines.push(Line::from(Span::styled(format!("{spin} Starting"), Style::default().fg(theme::amber()))));
            }
            lines.push(Line::default());
            lines.push(Line::from(Span::styled(format!("{}:{:02} elapsed", secs / 60, secs % 60), Style::default().fg(theme::dim()))));
            f.render_widget(Paragraph::new(lines).block(Self::panel("Steps")), left);
        }
        let (title, color) = match self.exit {
            None => (format!("{spin} {}", self.run_title), theme::amber()),
            Some(0) if self.preview => ("✓ Plan checked · no changes made".to_string(), theme::green()),
            Some(0) => ("✓ Finished".to_string(), theme::green()),
            Some(c) => (format!("✗ Stopped with an error (exit {c})"), theme::red()),
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(if self.exit.is_some() { color } else { theme::faint() }))
            .title(Span::styled(format!(" {title} "), Style::default().fg(color).add_modifier(Modifier::BOLD)))
            .padding(ratatui::widgets::Padding::horizontal(1));
        let inner = block.inner(right);
        f.render_widget(block, right);
        self.log_width = inner.width as usize;
        let mut rows = inner.height as usize;
        let mut tail: Vec<Line> = Vec::new();
        if self.exit.is_some() && !self.log_path.is_empty() {
            tail.push(Line::from(Span::styled(format!("Everything above is saved in {}", self.log_path), Style::default().fg(theme::dim()))));
            rows = rows.saturating_sub(1);
        }
        self.log_up = self.log_up.min(self.log.len().saturating_sub(rows));
        let end = self.log.len().saturating_sub(self.log_up);
        let start = end.saturating_sub(rows);
        let mut lines: Vec<Line> = self.log[start..end].to_vec();
        lines.extend(tail);
        f.render_widget(Paragraph::new(lines), inner);
        if self.log_up > 0 {
            let note = format!(" {} more below ", self.log_up);
            let r = Rect { x: right.x + right.width.saturating_sub(note.len() as u16 + 2), y: right.y + right.height - 1, width: note.len() as u16, height: 1 };
            f.render_widget(Paragraph::new(Span::styled(note, Style::default().fg(theme::navy()).bg(theme::amber()))), r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn satellite_clients_support_both_methods_and_mix_with_docker_only_apps() {
        let mut app = App::new(Engine::new(Some("../installer".into())).unwrap(), "test");
        let clients = ["jaero", "iridium-sniffer", "iridium-toolkit", "aero-cli", "sdrreceiver", "gr-iridium", "inmarsat-sniffer"];
        for id in clients {
            assert!(app.items.iter().any(|i| i.kind == Kind::App(id.into())));
        }
        let mut det = Detect { native: true, ..Default::default() };
        det.app_native = clients.iter().map(|s| s.to_string()).collect();
        app.set_detect(det);
        app.sel_xng = false;
        for id in clients {
            app.cursor = app.items.iter().position(|i| i.kind == Kind::App(id.into())).unwrap();
            app.toggle();
        }
        app.build_fields();
        app.cycle(1);
        assert_eq!(app.value("apps.method"), "docker");
        app.cycle(1);
        assert_eq!(app.value("apps.method"), "native");
        let args = app.build_args().unwrap();
        for id in clients {
            assert!(args.iter().any(|a| a == id));
        }
        app.sel_apps.insert("acarshub".into());
        app.build_fields();
        assert_eq!(app.value("apps.method"), "auto");
        let args = app.build_args().unwrap();
        assert!(args.windows(2).any(|pair| pair == ["--app-method", "auto"]));
        assert!(args.iter().any(|a| a == "acarshub"));
        assert_eq!(app.app_runs("jaero"), Some("native"));
        app.fields.iter_mut().find(|f| f.id == "app.iridium-sniffer.RUN").unwrap().value = "feed".into();
        assert!(app.build_args().is_err());
        app.fields.iter_mut().find(|f| f.id == "app.iridium-sniffer.STATION").unwrap().value = "TEST".into();
        assert!(app.build_args().unwrap().contains(&"iridium-sniffer.RUN=feed".to_string()));
    }

    #[test]
    fn inmarsat_startup_requires_a_matching_plan() {
        let mut app = App::new(Engine::new(Some("../installer".into())).unwrap(), "test");
        app.set_detect(crate::engine::parse_detect("sdr=hackrf|SAT|0|HackRF|vdl2|vdl2 off|\n"));
        app.sel_xng = false;
        app.sel_apps.insert("inmarsat-sniffer".into());
        app.build_fields();
        let set = |app: &mut App, key: &str, value: &str| {
            let id = format!("app.inmarsat-sniffer.{key}");
            app.fields.iter_mut().find(|f| f.id == id).unwrap().value = value.into();
        };
        set(&mut app, "RUN", "local");
        assert!(app.build_args().is_err());
        set(&mut app, "SAT", "F1");
        set(&mut app, "MODE", "full");
        assert!(app.build_args().is_err());
        set(&mut app, "SAT", "AF1");
        let args = app.build_args().unwrap();
        assert!(args.contains(&"inmarsat-sniffer.SAT=AF1".into()));
        assert!(args.contains(&"inmarsat-sniffer.MODE=full".into()));
    }

    #[test]
    fn frequency_field_follows_the_selected_radio_job() {
        let mut app = App::new(Engine::new(Some("../installer".into())).unwrap(), "test");
        app.set_detect(crate::engine::parse_detect("sdr=rtlsdr|TEST|0|RTL-SDR|acars|acars vor off|\n"));
        app.sel_xng = true;
        app.build_fields();
        app.fcur = app.fields.iter().position(|f| f.id == "xng.sdr.0").unwrap();
        app.cycle(1);
        assert!(app.build_args().is_err());
        app.fields[app.fcur + 1].value = "113.2".into();
        assert!(app.build_args().unwrap().contains(&"TEST=vor@113.2".to_string()));
        app.cycle(1);
        assert!(!app.fields.iter().any(|f| f.id == "xng.mhz.0"));
    }
}
