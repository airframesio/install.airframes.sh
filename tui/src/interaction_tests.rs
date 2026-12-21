//! Exercise the real screens and key handlers without USB, sudo or network access.
use crate::app::{App, Kind, Screen};
use crate::engine::{parse_detect, Engine};
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyCode::*, KeyEvent, KeyModifiers};
use ratatui::Terminal;

const RADIOS: &str = "os=linux\narch=arm64\ndistro=debian\nhostname=PI\nnative=true\n\
    usb=0|1-1.2|480\nusb=1|1-1.3|480\n\
    sdr=rtlsdr|00000001|0|RTL-SDR|acars|acars ais vdes adsb vor off|\n\
    sdr=rtlsdr|00000002|1|RTL-SDR|vdl2|vdl2 ais vdes adsb off|\n\
    app=tar1090|none||yes\napp=readsb|none||yes\napp=ultrafeeder|none||yes\napp=ais-catcher|none||yes\n";
const RETURNING: &str = "xng=native\nxng_version=0.43.2\nxng_state=active\nstation=TEST\n\
    station_uuid=0ec1c24c-cfaa-4ba4-86f1-cea352eff271\ntransport=quic\n\
    modes=00000001=ais@161.975+162.025:vdes,00000002=off\nlat=37.125\nlon=-121.75\n";

fn station(extra: &str) -> App {
    let mut app = App::new(Engine::new(Some("../installer".into())).unwrap(), "test");
    app.set_detect(parse_detect(&format!("{RADIOS}{extra}")));
    app
}

fn press(app: &mut App, key: KeyCode) {
    app.key(KeyEvent::new(key, KeyModifiers::NONE));
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, Char(c));
    }
}

fn screen(app: &mut App, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| app.draw(f)).unwrap();
    let buf = term.backend().buffer();
    (0..h)
        .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn set(app: &mut App, id: &str, text: &str) {
    app.fields.iter_mut().find(|f| f.id == id).unwrap().value = text.into();
}

fn pair(args: &[String], key: &str, value: &str) -> bool {
    args.windows(2).any(|p| p == [key, value])
}

#[test]
fn setup_review_and_search_at_ssh_sizes() {
    let mut app = station("");
    let home = screen(&mut app, 120, 40);
    assert!(home.contains("Choose what to set up"));
    assert!(home.contains("RTL-SDR 00000002"));
    assert!(home.contains("USB 1-1.2"));
    for (w, h) in [(80, 24), (60, 16)] {
        let view = screen(&mut app, w, h);
        assert!(view.contains("xng station"));
        assert!(view.contains("choose"));
    }
    press(&mut app, Enter);
    assert!(screen(&mut app, 120, 40).contains("Sign in to Airframes"));
    press(&mut app, Right);
    assert!(screen(&mut app, 120, 40).contains("Not now"));
    press(&mut app, End);
    assert!(screen(&mut app, 120, 40).contains("Install now"));
    assert!(screen(&mut app, 60, 16).contains("Review"));
    assert!(app.build_args().unwrap().contains(&"--no-sign-in".into()));
    press(&mut app, Esc);
    type_text(&mut app, "/tar1090");
    press(&mut app, Enter);
    assert_eq!(app.items[app.cursor].kind, Kind::App("tar1090".into()));
    press(&mut app, Char(' '));
    press(&mut app, Enter);
    assert_eq!(app.value("xng.signin"), "no");
    assert_eq!(app.selected_count(), 2);
}

#[test]
fn shared_capture_picker_uses_real_serial_and_channel_lists() {
    let mut app = station("");
    press(&mut app, Enter);
    app.fcur = app.field_index("xng.sdr.0");
    press(&mut app, Enter);
    assert!(screen(&mut app, 60, 16).contains("Tab MHz"));
    press(&mut app, Char(' ')); // clear ACARS
    press(&mut app, Down);
    press(&mut app, Tab);
    type_text(&mut app, "161.975, 162.025");
    press(&mut app, Enter);
    press(&mut app, Down);
    press(&mut app, Char(' ')); // VDES
    press(&mut app, Down);
    press(&mut app, Char(' ')); // ADS-B must not silently take over
    assert!(screen(&mut app, 80, 24).contains("Dedicated capture"));
    press(&mut app, Enter);
    let args = app.build_args().unwrap();
    assert!(pair(&args, "--modes", "00000001=ais@161.975+162.025:vdes"));
    press(&mut app, Enter);
    press(&mut app, Char(' '));
    press(&mut app, Esc);
    assert_eq!(app.build_args().unwrap(), args);
}

#[test]
fn reconfigure_keeps_saved_values_until_edited_and_confirms_restart() {
    let mut app = station(RETURNING);
    press(&mut app, Char('r'));
    assert_eq!(app.screen, Screen::Config);
    assert_eq!(app.value("xng.sdr.0"), "ais@161.975+162.025:vdes");
    let args = app.build_args().unwrap();
    assert!(args.contains(&"reconfigure".into()));
    assert!(pair(&args, "--station-id", "TEST"));
    assert!(pair(
        &args,
        "--station-uuid",
        "0ec1c24c-cfaa-4ba4-86f1-cea352eff271"
    ));
    assert!(pair(&args, "--transport", "quic"));
    assert!(pair(&args, "--lat", "37.125"));
    assert!(!args.contains(&"--modes".into()));
    set(&mut app, "xng.sdr.1", "vdl2");
    let args = app.build_args().unwrap();
    assert!(pair(
        &args,
        "--modes",
        "00000001=ais@161.975+162.025:vdes,00000002=vdl2"
    ));
    press(&mut app, End);
    press(&mut app, Enter);
    assert!(app.confirm.is_some());
    press(&mut app, Esc);
    assert!(!app.running());
    set(&mut app, "xng.uuid", "11111111-aaaa-0000-8000-000000000000");
    assert_eq!(app.build_args().unwrap_err().0, app.field_index("xng.uuid"));
    set(&mut app, "xng.uuid", "legacy");
    assert!(pair(&app.build_args().unwrap(), "--station-uuid", "legacy"));
}

#[test]
fn optional_routes_come_after_airframes_and_keys_remain_masked() {
    let mut app = station("");
    press(&mut app, Enter);
    set(&mut app, "xng.sdr.1", "adsb");
    set(&mut app, "feed.airplanes-live", "yes");
    app.fcur = app.field_index("feed.pwkey");
    press(&mut app, Enter);
    type_text(&mut app, "12e0dc82-1417-412e-8d6a-9826bdb3c388");
    assert!(!screen(&mut app, 140, 40).contains("bdb3c388"));
    press(&mut app, Enter);
    press(&mut app, End);
    assert!(!screen(&mut app, 140, 40).contains("12e0dc82"));
    let args = app.build_args().unwrap();
    assert!(pair(
        &args,
        "--feeds",
        "airframes,airplanes-live,plane-watch"
    ));
    assert!(pair(&args, "--app-method", "native"));
    assert!(!args.contains(&"adsb".into()));
}

#[test]
fn docker_and_marine_route_arguments_follow_selected_apps() {
    let mut app = station("");
    app.sel_xng = false;
    app.sel_apps
        .extend(["ultrafeeder".into(), "ais-catcher".into()]);
    app.build_fields();
    set(&mut app, "feed.adsb-lol", "yes");
    assert!(app.build_args().is_err());
    set(&mut app, "apps.method", "docker");
    set(&mut app, "feed.aishub", "example.org:6100");
    let args = app.build_args().unwrap();
    assert!(pair(&args, "--feeds", "adsb-lol,aishub"));
    assert!(pair(&args, "--set", "ais-catcher.AISHUB=example.org:6100"));
    set(&mut app, "feed.aishub", "example.org:67000");
    assert!(app.build_args().is_err());
}

#[test]
fn classic_decoders_take_separate_receivers_and_legacy_ident() {
    let mut app = station("");
    app.sel_xng = false;
    app.sel_dec.extend(["dumpvdl2".into(), "acarsdec".into()]);
    app.build_fields();
    set(&mut app, "dec.station", "TEST");
    set(&mut app, "device.acarsdec", "00000001");
    set(&mut app, "device.dumpvdl2", "00000001");
    assert!(app.build_args().is_err());
    set(&mut app, "device.dumpvdl2", "00000002");
    let args = app.build_args().unwrap();
    assert!(pair(
        &args,
        "--device",
        "acarsdec=00000001,dumpvdl2=00000002"
    ));
    assert!(pair(&args, "--station-id", "TEST"));
    assert!(!args.contains(&"--station-uuid".into()));
}

#[test]
fn invalid_channels_and_empty_captures_are_blocked() {
    use crate::radio::channels;
    for invalid in [
        "131.5,131.50",
        "0",
        "12.1234567",
        "100+1=off",
        "131..55",
        "121,",
    ] {
        assert!(channels("acars", invalid).is_err());
    }
    assert!(channels("adsb", "1090,1091").is_err());
    assert!(channels("aero-l", "").is_err());
    let mut app = station("");
    press(&mut app, Enter);
    set(&mut app, "xng.sdr.0", "off");
    set(&mut app, "xng.sdr.1", "off");
    assert!(app.build_args().is_err());
}

#[test]
fn updates_are_scoped_to_the_highlighted_profile_and_confirmed() {
    use crate::app::ConfirmAction;
    let mut app =
        station("app=tar1090|running|docker|yes\napp_profile=tar1090\napp_profile=dumpvdl2\n");
    for id in ["tar1090", "dumpvdl2"] {
        type_text(&mut app, &format!("/{id}"));
        press(&mut app, Enter);
        assert!(screen(&mut app, 100, 32).contains("Update with saved settings"));
        press(&mut app, Char('u'));
        let ConfirmAction::Run { args, .. } = &app.confirm.as_ref().unwrap().action else {
            panic!("missing scoped upgrade");
        };
        assert_eq!(args, &["-y", "--no-report", "update", id]);
        press(&mut app, Esc);
        assert!(app.confirm.is_none());
    }
    type_text(&mut app, "/readsb");
    press(&mut app, Enter);
    press(&mut app, Char('u'));
    assert!(app.confirm.is_none());
}

#[test]
fn first_visit_installs_only_the_selected_client_and_offers_more_settings() {
    for radios in ["", RADIOS] {
        let mut app = App::new(Engine::new(Some("../installer".into())).unwrap(), "test");
        app.set_detect(parse_detect(&format!("os=linux\nnative=true\n{radios}")));
        assert_eq!(app.selected_count(), 0);
        if radios.is_empty() {
            press(&mut app, Enter);
            assert_eq!(app.screen, Screen::Home);
            assert!(screen(&mut app, 60, 16).contains("F5"));
        }
        type_text(&mut app, "/acars hub");
        press(&mut app, Enter);
        press(&mut app, Enter);
        let args = app.build_args().unwrap();
        assert!(pair(&args, "--app-method", "docker"));
        assert!(args.contains(&"acarshub".into()));
        assert!(!args.contains(&"xng".into()));
        assert!(!args.contains(&"--set".into()));
        let i = app.field_index("app.acarshub.ACARS_CONNECTIONS");
        assert!(!app.visible_rows().contains(&i));
        press(&mut app, F(2));
        assert!(app.visible_rows().contains(&i));
        set(
            &mut app,
            "app.acarshub.ACARS_CONNECTIONS",
            "udp://host.local:5550",
        );
        press(&mut app, F(2));
        assert!(app.visible_rows().contains(&i));
        assert!(pair(
            &app.build_args().unwrap(),
            "--set",
            "acarshub.ACARS_CONNECTIONS=udp://host.local:5550"
        ));
    }
}

#[test]
fn edits_one_saved_client_without_resending_credentials_or_losing_the_draft() {
    let mut app = station("app=plane-watch|running|docker|yes\napp_profile=plane-watch\n");
    press(&mut app, Enter);
    set(&mut app, "xng.station", "ROOF");
    press(&mut app, Esc);
    type_text(&mut app, "/plane-watch");
    press(&mut app, Enter);
    press(&mut app, Char('R'));
    assert!(app.build_args().is_err());
    set(&mut app, "app.plane-watch.BEASTHOST", "home.lan");
    assert_eq!(
        app.build_args().unwrap(),
        [
            "-y",
            "--no-report",
            "reconfigure",
            "plane-watch",
            "--set",
            "plane-watch.BEASTHOST=home.lan"
        ]
    );
    set(&mut app, "app.plane-watch.API_KEY", "sensitive");
    press(&mut app, End);
    for w in [60, 80, 125] {
        let view = screen(&mut app, w, 16);
        assert!(view.contains("plane-watch"));
        assert!(!view.contains("sensitive"));
    }
    press(&mut app, Enter);
    assert!(app.confirm.is_some());
    press(&mut app, Esc);
    press(&mut app, Esc);
    assert_eq!(app.value("xng.station"), "ROOF");
    assert!(app.editing_profile.is_none());
}

#[test]
fn replace_or_clear_routes_requires_an_explicit_choice() {
    let mut app = station("app=ais-catcher|running|docker|yes\napp_profile=ais-catcher\n");
    type_text(&mut app, "/ais-catcher");
    press(&mut app, Enter);
    press(&mut app, Char('r'));
    set(&mut app, "routes", "replace");
    assert!(app.build_args().is_err());
    set(&mut app, "feed.aishub", "example.net:1234");
    assert!(pair(&app.build_args().unwrap(), "--feeds", "aishub"));
    set(&mut app, "routes", "clear");
    let args = app.build_args().unwrap();
    assert!(pair(&args, "--feeds", "none"));
    assert!(!args.contains(&"--set".into()));
    set(&mut app, "routes", "keep");
    assert!(app.build_args().is_err());
}

#[test]
fn existing_xng_radio_cannot_be_silently_taken_by_an_app() {
    let mut app = station(RETURNING);
    app.sel_xng = true;
    app.sel_apps.insert("ais-catcher".into());
    app.build_fields();
    assert_eq!(app.value("app.ais-catcher.AIS_SERIAL"), "00000002");
    set(&mut app, "app.ais-catcher.AIS_SERIAL", "00000001");
    assert_eq!(
        app.build_args().unwrap_err().0,
        app.field_index("xng.sdr.0")
    );
    set(&mut app, "xng.sdr.0", "off");
    set(&mut app, "xng.sdr.1", "vdl2");
    assert!(pair(
        &app.build_args().unwrap(),
        "--modes",
        "00000001=off,00000002=vdl2"
    ));
}

#[test]
fn compact_review_shows_whole_plan_and_search_esc_restores_focus() {
    let mut app = station("");
    let origin = app.cursor;
    type_text(&mut app, "/zz-no-match");
    press(&mut app, Enter);
    assert!(app.message.contains("No match"));
    press(&mut app, Esc);
    assert_eq!(app.cursor, origin);
    press(&mut app, Char(' '));
    app.sel_apps
        .extend(["acarshub".into(), "acars-router".into()]);
    press(&mut app, Enter);
    press(&mut app, End);
    let first = screen(&mut app, 60, 16);
    assert!(first.contains("Station"));
    assert!(first.contains("PgUp/PgDn"));
    for _ in 0..6 {
        press(&mut app, PageDown);
    }
    let last = screen(&mut app, 60, 16);
    assert!(last.contains("Report"));
    press(&mut app, Home);
    app.fcur = app.field_index("xng.station");
    type_text(&mut app, "home");
    press(&mut app, Enter);
    assert_eq!(app.value("xng.station"), "home");
}

#[test]
fn observer_web888_options_follow_source_and_never_reach_passive_mode() {
    let mut app = station("");
    type_text(&mut app, "/hfdl observer");
    press(&mut app, Enter);
    press(&mut app, Enter);
    let index = app.field_index("app.hfdl-observer.HOST");
    assert!(!app.visible_rows().contains(&index));
    set(&mut app, "app.hfdl-observer.SOURCE", "web888");
    assert_eq!(app.build_args().unwrap_err().0, index);
    set(&mut app, "app.hfdl-observer.HOST", "web888.lan");
    set(&mut app, "app.hfdl-observer.AIRFRAMES", "true");
    assert_eq!(
        app.build_args().unwrap_err().0,
        app.field_index("app.hfdl-observer.STATION")
    );
    set(&mut app, "app.hfdl-observer.STATION", "ROOF");
    assert!(pair(
        &app.build_args().unwrap(),
        "--set",
        "hfdl-observer.HOST=web888.lan"
    ));
    set(&mut app, "app.hfdl-observer.SOURCE", "passive");
    assert!(!app.build_args().unwrap().contains(&"--set".into()));
}

#[test]
fn xng_edits_leave_saved_addons_and_managed_feeds_alone() {
    let mut app = station(&format!(
        "{RETURNING}app_profile=airplanes-live\napp_profile=plane-watch\napp_profile=acarshub\n"
    ));
    press(&mut app, Enter);
    assert!(!app.fields.iter().any(|f| f.id.starts_with("feed.")));
    let args = app.build_args().unwrap();
    assert!(pair(&args, "--feeds", "airframes"));
    assert!(!args.contains(&"--xng-method".into()));
    app.sel_apps.insert("acarshub".into());
    app.build_fields();
    assert!(app.build_args().unwrap_err().1.contains("edit separately"));
}

#[test]
fn standalone_classic_and_xng_advanced_choices_reach_the_engine() {
    let mut app = station("");
    press(&mut app, Enter);
    set(&mut app, "xng.method", "native");
    assert!(pair(&app.build_args().unwrap(), "--xng-method", "native"));
    app.sel_xng = false;
    app.sel_dec.insert("dumpvdl2".into());
    app.build_fields();
    set(&mut app, "dec.service", "no");
    set(&mut app, "dec.freq", "136.65,136.975");
    assert_eq!(app.build_args().unwrap_err().0, app.field_index("dec.freq"));
    set(&mut app, "dec.freq", "136.65 136.975");
    let args = app.build_args().unwrap();
    assert!(pair(&args, "--freq", "136.65 136.975"));
    assert!(args.contains(&"--no-service".into()));
}

#[test]
fn weekly_updates_are_only_available_with_systemd() {
    for (detect, supported) in [
        ("", false),
        ("systemd=false\n", false),
        ("systemd=true\n", true),
    ] {
        let mut app = station(&format!("{RETURNING}{detect}"));
        assert_eq!(
            app.items
                .iter()
                .any(|item| item.title.contains("weekly updates")),
            supported
        );
        press(&mut app, Char('r'));
        assert_eq!(
            app.fields.iter().any(|f| f.id == "xng.autoupdate"),
            supported
        );
        let args = app.build_args().unwrap();
        assert_eq!(args.iter().any(|v| v.contains("auto-update")), supported);
        press(&mut app, End);
        assert_eq!(screen(&mut app, 120, 40).contains("Weekly"), supported);
        if supported {
            assert!(args.contains(&"--no-auto-update".into()));
            set(&mut app, "xng.autoupdate", "yes");
            assert!(app.build_args().unwrap().contains(&"--auto-update".into()));
        }
    }
}

#[test]
fn review_shows_only_actual_destinations_for_adsb_and_uat() {
    let mut app = station("");
    app.det.sdrs[1].jobs.push("uat".into());
    press(&mut app, Enter);
    set(&mut app, "xng.sdr.0", "adsb");
    set(&mut app, "xng.sdr.1", "uat");
    set(&mut app, "feed.airplanes-live", "yes");
    press(&mut app, End);
    let view = screen(&mut app, 120, 40);
    assert!(view.contains("No xng ingest"));
    assert!(view.contains("airplanes-live"));
    assert!(!view.contains("airframes, airplanes-live"));
    set(&mut app, "xng.sdr.1", "vdl2");
    assert!(screen(&mut app, 120, 40).contains("airframes, airplanes-live"));
}

#[test]
fn review_accounts_for_gateway_only_local_and_optional_feeds() {
    let mut app = station("");
    press(&mut app, Enter);
    set(&mut app, "xng.sdr.0", "vor@111.1");
    set(&mut app, "xng.sdr.1", "vdes");
    set(&mut app, "xng.transport", "ports");
    press(&mut app, End);
    let view = screen(&mut app, 120, 40);
    assert!(view.contains("No xng ingest"));
    assert!(view.contains("VDES, VOR"));
    set(&mut app, "xng.transport", "auto");
    assert!(screen(&mut app, 120, 40).contains("VDES if supported"));

    let mut routes = crate::feeds::Ingest::default();
    routes.add("rid-bt:airband@121.5", false, false);
    assert!(!routes.eligible && routes.local.contains("AIRBAND") && routes.opt_in.contains("RID-BT"));
    routes.add("airband", false, true);
    assert!(routes.eligible && routes.atc);
    let mut mixed = crate::feeds::Ingest::default();
    mixed.add("ais@161.975+162.025:vdes", true, false);
    assert!(mixed.eligible && mixed.local.contains("VDES"));
}

#[test]
fn classic_service_change_is_explicit_on_return_visits() {
    let mut app = station("app_profile=dumpvdl2\n");
    type_text(&mut app, "/dumpvdl2");
    press(&mut app, Enter);
    press(&mut app, Char('R'));
    assert!(app.build_args().is_err());
    set(&mut app, "dec.device", "00000002");
    assert!(!app
        .build_args()
        .unwrap()
        .iter()
        .any(|v| v.contains("service")));
    set(&mut app, "dec.device", "");
    app.fcur = app.field_index("dec.service");
    press(&mut app, Right);
    assert_eq!(
        app.build_args().unwrap(),
        ["-y", "--no-report", "reconfigure", "dumpvdl2", "--service"]
    );
    press(&mut app, Right);
    assert!(app.build_args().unwrap().contains(&"--no-service".into()));
    press(&mut app, End);
    assert!(screen(&mut app, 80, 24).contains("won't stop"));
    press(&mut app, Char('E'));
    assert!(app.export.is_some());
    press(&mut app, Esc);
    press(&mut app, Enter);
    assert!(app.confirm.as_ref().unwrap().text.contains("stay up"));
}

#[test]
fn export_keeps_the_plan_private_and_prints_copyable_commands_after_ssh_exit() {
    use std::os::unix::fs::PermissionsExt;
    let mut app = station("");
    press(&mut app, Enter);
    set(&mut app, "xng.sdr.1", "adsb");
    set(&mut app, "feed.pwkey", "testsecret");
    let original = app.build_args().unwrap();
    press(&mut app, End);
    assert!(screen(&mut app, 60, 16).contains("Export"));
    press(&mut app, Char('e'));
    let prompt = screen(&mut app, 100, 30);
    assert!(prompt.contains("station data"));
    assert!(prompt.contains("AIRFRAMES_SECRET_PLANEWATCH_KEY"));
    assert!(!prompt.contains("testsecret"));
    press(&mut app, Esc);
    assert!(app.exported.is_empty());
    press(&mut app, Up);
    press(&mut app, Char('E'));
    let path = std::env::temp_dir().join(format!("airframes 'test' {}.json", std::process::id()));
    let path = path.to_str().unwrap();
    app.key(KeyEvent::new(Char('u'), KeyModifiers::CONTROL));
    type_text(&mut app, path);
    press(&mut app, Enter);
    let receipt = app.exported.first().unwrap().clone();
    assert!(receipt.contains("plan --config"));
    assert!(receipt.contains("installer sign-in"));
    assert!(receipt.contains("--non-interactive --json"));
    assert!(receipt.contains("'\\''test'\\''"));
    assert!(!receipt.contains("testsecret"));
    let data = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!data.contains("testsecret"));
    let args: Vec<String> = serde_json::from_str(&data).unwrap();
    assert!(pair(
        &args,
        "--planewatch-key-env",
        "AIRFRAMES_SECRET_PLANEWATCH_KEY"
    ));
    assert!(args.contains(&"--no-sign-in".into()));
    assert!(pair(&args, "--modes", "00000001=acars,00000002=adsb"));
    assert!(args.contains(&"--keep-old-decoders".into()));
    assert!(!args
        .iter()
        .any(|v| matches!(v.as_str(), "-y" | "--sign-in" | "--non-interactive")));
    assert_eq!(app.build_args().unwrap(), original);
    assert!(screen(&mut app, 60, 16).contains("PgUp/PgDn"));
    for _ in 0..10 {
        press(&mut app, PageDown);
    }
    assert!(screen(&mut app, 60, 16).contains("Apply after checking"));
    press(&mut app, Enter);
    assert!(!app.running());
    press(&mut app, Esc);
    press(&mut app, Char('e'));
    app.key(KeyEvent::new(Char('u'), KeyModifiers::CONTROL));
    type_text(&mut app, path);
    press(&mut app, Enter);
    assert!(screen(&mut app, 60, 16).contains("File exists"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), data);
    std::fs::remove_file(path).unwrap();
    assert_eq!(app.exported.len(), 1);
}

#[test]
fn export_of_a_profile_omits_xng_defaults_and_hidden_secrets() {
    let mut app = station("app_profile=plane-watch\n");
    press(&mut app, Enter);
    press(&mut app, Esc);
    app.edit_saved_client("plane-watch");
    press(&mut app, End);
    press(&mut app, Char('e'));
    assert!(app.export.is_none());
    assert!(app.message.contains("Change a setting"));
    set(&mut app, "app.plane-watch.API_KEY", "private-value");
    press(&mut app, End);
    press(&mut app, Char('e'));
    let display = screen(&mut app, 100, 30);
    assert!(display.contains("AIRFRAMES_SECRET_PLANE_WATCH_API_KEY"));
    assert!(!display.contains("private-value"));
    assert!(!display.contains("--no-sign-in"));
}

#[test]
fn bash_and_exports_share_credential_references_but_only_bash_gets_the_environment() {
    let args: Vec<_> = [
        "plan",
        "-y",
        "--report",
        "--sign-in",
        "xng",
        "--planewatch-key",
        "--flag-shaped-key",
        "--set",
        "plane-watch.API_KEY=my-key",
        "--set",
        "radiosonde-auto-rx.MQTT_PASSWORD=private-password",
        "--set",
        "acarshub.ADSB_URL=https://user:private@receiver.local/",
        "--set",
        "plane-watch.BEASTHOST=receiver.local",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let live = crate::export::prepare(args.clone(), false).unwrap();
    let file = crate::export::prepare(args, true).unwrap();
    for references in [&live.args, &file.args] {
        assert!(pair(
            references,
            "--planewatch-key-env",
            "AIRFRAMES_SECRET_PLANEWATCH_KEY"
        ));
        assert!(pair(
            references,
            "--set-env",
            "plane-watch.API_KEY=AIRFRAMES_SECRET_PLANE_WATCH_API_KEY"
        ));
        assert!(pair(
            references,
            "--set",
            "plane-watch.BEASTHOST=receiver.local"
        ));
        assert!(!references
            .iter()
            .any(|v| v.contains("private") || v.contains("-key") && v != "--planewatch-key-env"));
    }
    assert!(live.args.contains(&"--sign-in".into()));
    assert!(live.args.contains(&"-y".into()));
    assert_eq!(live.env.len(), 4);
    assert!(file.env.is_empty());
    assert!(live.env.contains(&(
        "AIRFRAMES_SECRET_PLANEWATCH_KEY".into(),
        "--flag-shaped-key".into()
    )));
    assert!(!file.args.contains(&"--sign-in".into()));
    assert!(!file.args.contains(&"-y".into()));
}

#[test]
fn fresh_xng_exports_pin_serials_and_never_change_live_defaults() {
    let mut app = station(
        "sdr=rtlsdr|AIRPORT|2|RTL-SDR|airband|airband vdl2 off|\n\
        sdr=rtlsdr|EXTERNAL|3|RTL-SDR|keep-adsb|adsb off|readsb\n",
    );
    press(&mut app, Enter);
    assert!(!app.build_args().unwrap().contains(&"--modes".into()));
    let export = app.plan_args(true).unwrap();
    assert!(pair(
        &export,
        "--modes",
        "00000001=acars,00000002=vdl2,AIRPORT=airband,EXTERNAL=off"
    ));
    assert!(export.contains(&"--keep-old-decoders".into()));
    set(&mut app, "xng.sdr.0", "ais@161.975+162.025:vdes");
    set(&mut app, "xng.sdr.1", "off");
    let export = app.plan_args(true).unwrap();
    assert!(pair(
        &export,
        "--modes",
        "00000001=ais@161.975+162.025:vdes,00000002=off,AIRPORT=airband,EXTERNAL=off"
    ));
    assert!(pair(
        &app.build_args().unwrap(),
        "--modes",
        "00000001=ais@161.975+162.025:vdes,00000002=off"
    ));
}

#[test]
fn exported_joint_install_leaves_the_apps_radio_off_in_xng() {
    let mut app = station("");
    app.sel_xng = true;
    app.sel_apps.insert("ais-catcher".into());
    app.build_fields();
    set(&mut app, "app.ais-catcher.AIS_SERIAL", "00000001");
    let args = app.plan_args(true).unwrap();
    assert!(pair(&args, "--modes", "00000001=off,00000002=vdl2"));
    assert!(pair(&args, "--set", "ais-catcher.AIS_SERIAL=00000001"));
}

#[test]
fn exports_preserve_migration_choices_and_saved_station_patches() {
    let mut app = station("decoder=acarsdec\n");
    press(&mut app, Enter);
    let takeover = app.plan_args(true).unwrap();
    assert!(!takeover.contains(&"--modes".into()));
    assert!(!takeover.contains(&"--keep-old-decoders".into()));
    set(&mut app, "xng.takeover", "no");
    set(&mut app, "xng.sdr.1", "ais");
    let keep = app.plan_args(true).unwrap();
    assert!(keep.contains(&"--keep-old-decoders".into()));
    assert!(pair(&keep, "--modes", "00000002=ais"));
    let mut app = station(RETURNING);
    press(&mut app, Char('R'));
    assert_eq!(app.plan_args(true).unwrap(), app.build_args().unwrap());
    assert!(!app.plan_args(true).unwrap().contains(&"--modes".into()));
}

#[test]
fn ambiguous_index_and_serial_do_not_silently_swap_radios_on_export() {
    let mut app = station("");
    app.det.sdrs[0].serial = "unknown".to_owned();
    app.det.sdrs[1].serial = "0".to_owned();
    press(&mut app, Enter);
    assert!(app.plan_args(true).unwrap_err().1.contains("unique serial"));
}
