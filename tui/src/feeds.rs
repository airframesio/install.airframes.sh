//! Only explicitly requested routes are added. Existing feeds are managed
//! separately and are never implicitly uninstalled by reconfiguration.
use crate::app::{App, Field};
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

/// Summarize exceptions to the selected transport, including mixed captures.
/// The same table drives the browser planner and the CLI schema.
#[derive(Default)]
pub struct Ingest {
    pub eligible: bool,
    pub gateway: BTreeSet<String>,
    pub local: BTreeSet<String>,
    pub opt_in: BTreeSet<String>,
    pub atc: bool,
}

impl Ingest {
    pub fn add(&mut self, job: &str, ports: bool, sign_in: bool) {
        #[derive(serde::Deserialize)]
        struct Catalog {
            xng_ingest: HashMap<String, String>,
        }
        static CATALOG: OnceLock<Catalog> = OnceLock::new();
        let catalog = CATALOG.get_or_init(|| {
            serde_json::from_str(include_str!("../../catalog.json")).expect("generated catalog")
        });
        for session in job.split(':') {
            let mode = session.split('@').next().unwrap_or_default();
            if mode.is_empty() || mode == "off" || mode.starts_with("keep-") {
                continue;
            }
            let name = mode.to_ascii_uppercase();
            match catalog.xng_ingest.get(mode).map(String::as_str) {
                Some("gateway-or-direct") => self.eligible = true,
                Some("gateway") if !ports => {
                    self.eligible = true;
                    self.gateway.insert(name);
                }
                Some("atc") if sign_in => {
                    self.eligible = true;
                    self.atc = true;
                }
                Some("opt-in") => {
                    self.opt_in.insert(name);
                }
                Some("partner-only") => {}
                _ => {
                    self.local.insert(name);
                }
            }
        }
    }
}


const ULTRAFEEDER: [(&str, &str); 3] = [
    ("adsb-fi", "adsb.fi"),
    ("adsb-lol", "ADSB.lol · CC0"),
    ("theairtraffic", "TheAirTraffic"),
];
const MARINE: [(&str, &str); 3] = [
    ("marinetraffic", "MarineTraffic"),
    ("vesselfinder", "VesselFinder"),
    ("aishub", "AISHub"),
];

fn toggle(id: &str, label: &str, help: &str) -> Field {
    Field::choice(
        &format!("feed.{id}"),
        label,
        "no",
        vec![
            ("no".into(), "Skip".into()),
            ("yes".into(), "Enable".into()),
        ],
        help,
    )
}

pub fn profile_fields(id: &str, f: &mut Vec<Field>) {
    if id == "ais-catcher" {
        for (id, name) in MARINE {
            f.push(Field::text(
                &format!("feed.{id}"),
                name,
                "",
                "Enter the assigned host:port or leave blank to omit this destination.",
                false,
            ));
        }
    } else {
        for (id, label) in ULTRAFEEDER {
            f.push(Field::choice(
                &format!("feed.{id}"),
                label,
                "no",
                vec![
                    ("no".into(), "Omit".into()),
                    ("yes".into(), "Include".into()),
                ],
                "Include this 1090 MHz destination in the new list. ADSB.lol publishes under CC0.",
            ));
        }
    }
}

pub fn replace_routes(app: &App, id: &str, args: &mut Vec<String>) -> Result<(), (usize, String)> {
    let mut routes = Vec::new();
    if id == "ais-catcher" {
        marine_routes(app, args, &mut routes)?;
    } else {
        for (id, _) in ULTRAFEEDER {
            if app.value(&format!("feed.{id}")) == "yes" {
                routes.push(id);
            }
        }
    }
    if routes.is_empty() {
        return Err((
            app.field_index("routes"),
            "Add a route or choose Remove all.".into(),
        ));
    }
    args.extend(["--feeds".to_owned(), routes.join(",")]);
    Ok(())
}

pub fn fields(app: &App, f: &mut Vec<Field>) {
    if !app.sel_adsb
        && (app.sel_xng || app.sel_apps.contains("ultrafeeder") || app.sel_apps.contains("readsb"))
    {
        f.push(Field::header("Optional ADS-B feeds"));
        if app.sel_apps.is_empty()
            && ["plane-watch", "airplanes-live"]
                .iter()
                .any(|id| !app.det.profiles.iter().any(|p| p == id))
        {
            let mut methods = vec![("docker".into(), "Docker".into())];
            if app.det.native {
                methods.insert(0, ("native".into(), "Native".into()));
            }
            f.push(Field::choice("feed.method", "Partner apps", if app.det.native { "native" } else { "docker" }, methods,
                "Only applies if an ADS-B partner below is enabled. Docker is needed outside Debian-based hosts with systemd."));
        }
        let managed = |id: &str| app.det.profiles.iter().any(|p| p == id);
        if !app.sel_apps.contains("airplanes-live") && !managed("airplanes-live") {
            f.push(toggle(
                "airplanes-live", "Airplanes.Live",
                "Needs an ADS-B source. Select adsb on a dedicated xng radio, use readsb or connect an existing Beast source. Add position and altitude for MLAT.",
            ));
        }
        if !app.sel_apps.contains("plane-watch") && !managed("plane-watch") {
            f.push(Field::text(
                "feed.pwkey", "Plane.Watch key", "",
                "Enter the feeder API key from Plane.Watch to share ADS-B, or leave blank. Add antenna position and altitude for MLAT.",
                false,
            ));
        }
        if app.sel_apps.contains("ultrafeeder") {
            for (id, label) in ULTRAFEEDER {
                f.push(toggle(id, label, "Shares 1090 MHz data through Ultrafeeder in Docker. ADSB.lol publishes data under CC0."));
            }
        }
    }
    if app.sel_apps.contains("ais-catcher") {
        f.push(Field::header("Optional AIS feeds"));
        for (id, name) in MARINE {
            f.push(Field::text(
                &format!("feed.{id}"),
                name,
                "",
                "Enter the UDP destination assigned to you as host:port to share AIS. Leave blank to skip.",
                false,
            ));
        }
    }
}

pub fn append(app: &App, args: &mut Vec<String>) -> Result<(), (usize, String)> {
    let mut routes = Vec::new();
    if app.value("feed.airplanes-live") == "yes" {
        routes.push("airplanes-live");
    }
    let key = app.value("feed.pwkey");
    if !key.is_empty() {
        routes.push("plane-watch");
        args.extend(["--planewatch-key".into(), key]);
    }
    if !app.sel_adsb {
        for partner in ["airplanes-live", "plane-watch"] {
            if app.sel_apps.contains(partner) && args.iter().any(|v| v == partner) {
                routes.push(partner);
            }
        }
    }
    if !routes.is_empty() && app.sel_apps.is_empty() {
        args.extend(["--app-method".into(), app.value("feed.method")]);
    }
    let alt = app.value("alt");
    if !app.sel_adsb
        && !alt.is_empty()
        && (!routes.is_empty()
            || app.sel_apps.contains("plane-watch")
            || app.sel_apps.contains("airplanes-live"))
    {
        if app.value("lat").is_empty() {
            return Err((
                app.field_index("lat"),
                "MLAT needs both coordinates and altitude.".into(),
            ));
        }
        args.extend(["--alt".into(), alt]);
    }
    for (id, _) in ULTRAFEEDER {
        if app.value(&format!("feed.{id}")) == "yes" {
            if app.value("apps.method") != "docker" {
                return Err((
                    app.field_index("apps.method"),
                    "Choose Docker for additional Ultrafeeder routes.".into(),
                ));
            }
            routes.push(id);
        }
    }
    marine_routes(app, args, &mut routes)?;
    if !routes.is_empty() || (!app.sel_adsb && (app.sel_xng || !app.sel_dec.is_empty())) {
        if app.sel_xng || !app.sel_dec.is_empty() {
            routes.insert(0, "airframes");
        }
        args.extend(["--feeds".into(), routes.join(",")]);
    }
    Ok(())
}

fn marine_routes(
    app: &App,
    args: &mut Vec<String>,
    routes: &mut Vec<&'static str>,
) -> Result<(), (usize, String)> {
    for (id, name) in MARINE {
        let field = format!("feed.{id}");
        let endpoint = app.value(&field);
        if endpoint.is_empty() {
            continue;
        }
        if !endpoint.rsplit_once(':').is_some_and(|(host, port)| {
            !host.is_empty()
                && !host.contains(char::is_whitespace)
                && port.parse::<u16>().is_ok_and(|p| p > 0)
        }) {
            return Err((
                app.field_index(&field),
                format!("Use the UDP host:port assigned by {name}."),
            ));
        }
        if app.sel_adsb && app.editing_profile.is_none() {
            return Err((
                app.field_index(&field),
                "Select readsb and its feeds instead of the ADS-B shortcut to include AIS routes."
                    .into(),
            ));
        }
        routes.push(id);
        args.extend([
            "--set".into(),
            format!("ais-catcher.{}={endpoint}", id.to_ascii_uppercase()),
        ]);
    }
    Ok(())
}
