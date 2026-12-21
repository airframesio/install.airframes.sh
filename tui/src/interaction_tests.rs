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
        assert!(view.contains("continue with 1"));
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
    let mut app = station("app=tar1090|running|docker|yes\napp_profile=tar1090\napp_profile=dumpvdl2\n");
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
