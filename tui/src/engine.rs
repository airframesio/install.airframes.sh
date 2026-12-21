//! The bash installer underneath: asking it what is on this machine and
//! running it unattended with the choices made in the TUI.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;

/// The installer script this binary was built with.
const EMBEDDED: &str = include_str!("../../installer");

#[derive(Debug, Clone, Default)]
pub struct Sdr {
    pub kind: String,
    pub serial: String,
    pub name: String,
    pub default_job: String,
    pub jobs: Vec<String>,
    pub busy: String,
}

#[derive(Debug, Clone, Default)]
pub struct Detect {
    pub os: String,
    pub arch: String,
    pub distro: String,
    pub hostname: String,
    pub docker: bool,
    pub systemd: bool,
    pub signin: String,
    pub sdrs: Vec<Sdr>,
    pub adsb: Vec<String>,
    pub decoders: Vec<String>,
    pub xng: String,
    pub xng_version: String,
    pub xng_state: String,
    pub station: String,
    pub station_uuid: String,
    pub transport: String,
    pub modes: BTreeMap<String, String>,
    pub airband: String,
    pub lat: String,
    pub lon: String,
    pub usb: BTreeMap<usize, String>,
    pub hardware_notes: Vec<String>,
    pub auto_update: bool,
    pub apps: BTreeMap<String, String>,
    /// How each installed app runs: native or docker
    pub app_how: BTreeMap<String, String>,
    pub profiles: Vec<String>,
    /// Apps with a native install on this machine
    pub app_native: Vec<String>,
    /// Native app installs work here (Debian family with systemd)
    pub native: bool,
    pub region: String,
}

pub struct Engine {
    pub script: PathBuf,
    temp: Option<PathBuf>,
}

impl Engine {
    /// `given` is a copy of the installer on disk; without one the embedded
    /// copy is written to a private temporary directory.
    pub fn new(given: Option<PathBuf>) -> std::io::Result<Engine> {
        if let Some(p) = given {
            return Ok(Engine { script: p, temp: None });
        }
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("airframes-tui-{}-{}", std::process::id(), nanos));
        // create (not create_all): fails if someone made the path first
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let script = dir.join("installer");
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(&script)?;
        std::io::Write::write_all(&mut f, EMBEDDED.as_bytes())?;
        Ok(Engine { script, temp: Some(dir) })
    }

    fn command(&self, args: &[String]) -> Command {
        let mut c = Command::new("bash");
        c.arg(&self.script).args(args);
        c.env("AIRFRAMES_ENGINE", "1").env("AIRFRAMES_NO_TTY", "1");
        c
    }

    pub fn detect(&self) -> Detect {
        let out = self
            .command(&["detect".to_string()])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let text = match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
            _ => String::new(),
        };
        parse_detect(&text)
    }

    /// Runs the installer with `args`; its output arrives line by line.
    pub fn run(&self, args: &[String], columns: u16) -> std::io::Result<Run> {
        // Use the same credential references as --config. Keys entered in
        // the TUI must never appear in bash's command-line arguments.
        let invocation = crate::export::prepare(args.to_vec(), false)
            .map_err(|msg| std::io::Error::new(std::io::ErrorKind::InvalidInput, msg))?;
        // One pipe for stdout and stderr keeps the lines in order
        let mut c = Command::new("bash");
        c.arg("-c").arg("exec bash \"$0\" \"$@\" 2>&1").arg(&self.script)
            .args(invocation.args).envs(invocation.env);
        c.env("AIRFRAMES_ENGINE", "1")
            .env("AIRFRAMES_NO_TTY", "1")
            .env("AIRFRAMES_COLOR", "1")
            .env("AIRFRAMES_COLUMNS", columns.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = c.spawn()?;
        let stdout = child.stdout.take().expect("piped");
        let (tx, rx) = channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.by_ref().take(64 * 1024).read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buf);
                        let line = line.trim_end_matches('\n');
                        // A line redrawn with carriage returns: keep the last state
                        let line = line.trim_end_matches('\r');
                        let line = line.rsplit('\r').next().unwrap_or("");
                        if tx.send(line.to_string()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Run { child, lines: rx })
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        if let Some(dir) = &self.temp {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

pub struct Run {
    pub child: Child,
    pub lines: Receiver<String>,
}

pub fn parse_detect(text: &str) -> Detect {
    let mut d = Detect::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "os" => d.os = v.into(),
            "arch" => d.arch = v.into(),
            "distro" => d.distro = v.into(),
            "hostname" => d.hostname = v.into(),
            "docker" => d.docker = v == "true",
            "systemd" => d.systemd = v == "true",
            "native" => d.native = v == "true",
            "signin" => d.signin = v.into(),
            "adsb" => d.adsb.push(v.into()),
            "decoder" => d.decoders.push(v.into()),
            "xng" => d.xng = v.into(),
            "xng_version" => d.xng_version = v.into(),
            "xng_state" => d.xng_state = v.into(),
            "station" => d.station = v.into(),
            "station_uuid" => d.station_uuid = v.into(),
            "transport" => d.transport = v.into(),
            "modes" => {
                for (sdr, modes) in v.split(',').filter_map(|s| s.split_once('=')) {
                    d.modes.insert(sdr.into(), modes.into());
                }
            }
            "airband" => d.airband = v.into(),
            "lat" => d.lat = v.into(),
            "lon" => d.lon = v.into(),
            "usb" => {
                let mut parts = v.split('|');
                if let (Some(Ok(index)), Some(port), Some(speed)) = (parts.next().map(str::parse), parts.next(), parts.next()) {
                    let mut label = format!("USB {port}");
                    if !speed.is_empty() {
                        label.push_str(&format!(" · {speed} Mb/s"));
                    }
                    d.usb.insert(index, label);
                }
            }
            "hardware_note" => d.hardware_notes.push(v.into()),
            "auto_update" => d.auto_update = v == "true",
            "region" => d.region = v.into(),
            "app_profile" => d.profiles.push(v.into()),
            "app" => {
                // id|state|how|native install here (yes/no)
                let f: Vec<&str> = v.split('|').collect();
                if f.len() >= 2 {
                    d.apps.insert(f[0].into(), f[1].into());
                    if let Some(how) = f.get(2).filter(|h| !h.is_empty()) {
                        d.app_how.insert(f[0].into(), (*how).into());
                    }
                    if f.get(3) == Some(&"yes") {
                        d.app_native.push(f[0].into());
                    }
                }
            }
            "sdr" => {
                // kind|serial|index|name|default job|jobs|busy
                let f: Vec<&str> = v.split('|').collect();
                if f.len() >= 7 {
                    d.sdrs.push(Sdr {
                        kind: f[0].into(),
                        serial: f[1].into(),
                        name: f[3].into(),
                        default_job: f[4].into(),
                        jobs: f[5].split_whitespace().map(String::from).collect(),
                        busy: f[6].into(),
                    });
                }
            }
            _ => {}
        }
    }
    d
}

/// Does sudo work without asking (or are we root)?
pub fn sudo_ready() -> bool {
    if is_root() {
        return true;
    }
    Command::new("sudo")
        .args(["-n", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn is_root() -> bool {
    Command::new("id")
        .arg("-u")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false)
}

pub fn has_sudo() -> bool {
    Command::new("sudo").arg("-V").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

/// Keeps sudo's timestamp fresh while a long install runs.
pub fn sudo_keepalive() {
    let _ = Command::new("sudo")
        .args(["-n", "-v"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_detect_output() {
        let d = parse_detect(
            "os=linux\narch=arm64\ndocker=true\nsignin=kevin\n\
             sdr=rtlsdr|00000001|0|RTL-SDR|acars|acars vdl2 off|\n\
             sdr=airspyhf|unknown|0|Airspy HF+|hfdl|hfdl off|\n\
             xng=native\nxng_version=0.39.1\nnative=true\napp=tar1090|running|native|yes\napp=satdump|none||no\nregion=europe\n",
        );
        assert_eq!(d.os, "linux");
        assert!(d.docker);
        assert_eq!(d.sdrs.len(), 2);
        assert_eq!(d.sdrs[0].jobs, vec!["acars", "vdl2", "off"]);
        assert_eq!(d.sdrs[1].name, "Airspy HF+");
        assert_eq!(d.apps["tar1090"], "running");
        assert_eq!(d.app_how["tar1090"], "native");
        assert!(d.native && d.app_native == vec!["tar1090".to_string()]);
        assert_eq!(d.xng_version, "0.39.1");
    }
}
