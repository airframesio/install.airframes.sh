# install.airframes.sh

The Airframes Installer and the page that serves it at <https://install.airframes.sh>.

```bash
curl -sSL https://install.airframes.sh/installer | bash
```

It sets up an Airframes station (xng), the classic decoders, ADS-B feeding for
Airframes' partners, satellite clients and community apps.

## Three ways to run it

| How | What you get |
| --- | --- |
| `installer` on a terminal | The full-screen interface: animated intro, tick what you want, one settings page, live install log |
| `installer --plain` | The same choices as numbered questions, one at a time (`--no-tui` works too) |
| `installer -y xng ...` | No questions; everything comes from flags. See `installer --help` |

`--no-intro` skips the opening animation. If the full-screen program can't be
fetched for a machine, the installer says so and carries on with the plain questions.

## Community apps: native or Docker

The installer asks how the apps should run and never brings Docker in on its own.

| App | Native | Docker |
| --- | --- | --- |
| readsb, tar1090 | wiedehopf's install scripts | yes |
| ADS-B Ultrafeeder | readsb + tar1090 + graphs1090 | yes |
| dump978 | built from FlightAware's source | yes |
| Plane.Watch feeder | `pw-feeder` release binary (no MLAT) | yes |
| Airplanes.Live feeder | their own feed client (`airplanes-live/feed`), with MLAT | yes, as Ultrafeeder with no radio |
| AIS-Catcher | its own installer, from the package | yes |
| rtl_airband | built from source, starter config | yes |
| rtl_433 | the system package | yes |
| JAERO (`jaero`) | Inmarsat Aero desktop decoder, built from source | no |
| `iridium-sniffer` | Iridium L-band SDR and IQ decoder, built from source | no |
| `iridium-toolkit` | Python frame parser and ACARS reassembler | no |
| SatDump | built from its release source (command-line program, no service) | yes |
| radiosonde_auto_rx | built from source into `/opt/radiosonde_auto_rx`, own Python environment | yes (its own image) |
| ACARS Hub, ACARS Router, Ship Feeder | no (published as containers only) | yes |

Native installs need Debian, Ubuntu or Raspberry Pi OS with systemd. Launch the satellite clients manually. Other native apps run as services.
Unattended: `--app-method native` (the default with `-y`), `docker`, or `auto`
(native where there is one, Docker for the container-only apps).

### Satellite clients

Choose **Community apps → Satellites** or name the clients on the command line.

```bash
installer -y jaero
installer -y iridium-sniffer iridium-toolkit
installer apps
```

- For Inmarsat Aero, start `jaero` from a Linux desktop and select the receiver audio input.
- For Iridium L-band, `iridium-sniffer --help` lists receiver and IQ file options.
  The CPU build includes HackRF, bladeRF and SoapySDR support. Install the appropriate
  SoapySDR driver for your hardware if needed. The built-in ACARS decoder works on its own.
- To process demodulated frames, `iridium-parser` runs the toolkit parser and
  `iridium-toolkit` runs its reassembler. For example, use
  `iridium-parser capture.bits | iridium-toolkit -m acars` for a local recording.
  The optional forwarder is available as `iridium-acars-to-airframes`.

These three clients use pinned upstream commits under `/opt/airframes/<app>`.
Setup leaves your radios and feeds alone. Use `installer uninstall <app>` to
remove a client and its launchers. The installer leaves system packages in place.

### Weather balloons

radiosonde_auto_rx is set up from `/etc/radiosonde_auto_rx/station.cfg`, which the installer
writes. Unless told otherwise it feeds Airframes: over MQTT (`mqtt.airframes.io:8883`, TLS,
topic `ingest/sonde/<station>/<serial>`, an Airframes API key as the login or anonymous), which
carries every decoded frame in full, and with the UDP summary to `feed.airframes.io:5573`.
MQTT needs the build that has it (1.9.1 beta: a fixed commit of the project's testing branch,
the `testing` image in Docker). `MQTT_HOST=off` installs release 1.9.0 and feeds by UDP only;
`MQTT_HOST=<broker>` publishes to a broker of your own instead; `AIRFRAMES=false` feeds nobody.

```bash
installer -y radiosonde-auto-rx --set radiosonde-auto-rx.SONDE_CALLSIGN=XX-KSEA-SONDE
installer -y tar1090 rtl-433                       # native
installer -y --app-method docker acarshub tar1090  # containers
installer apps                                     # what is installed, and how
installer uninstall tar1090
```

## Layout

- `installer`: the engine, one bash file. Everything the other two front ends do goes through it.
- `tui/`: the full-screen interface (Rust, ratatui). It embeds `installer`, reads `installer detect`,
  and runs the engine with flags. One static binary per platform.
- `tools/gen-catalog.py`: regenerates the app catalog in `installer` and `tui/src/catalog.json`
  from the Airwaves OS catalog (`airframesio/airwaves-os`, `.../airwaves-os/config/catalog.json`).
- `tools/tui-shot.py`: drives the TUI on a pseudo-terminal and saves PNG screenshots.
- `tests/e2e/`: end-to-end scenarios in containers with a stubbed API, Docker and systemd.
- `index.html`, `style.css`, `site.js`: the static installer page. Preview it with
  `python3 -m http.server 8000 --bind 127.0.0.1` at <http://127.0.0.1:8000>.
  The copy buttons read the displayed commands. Keep them in sync with `installer --help`.
  The signal catalog uses the mode names from [xng v0.41.0](https://github.com/airframesio/xng/blob/v0.41.0/crates/xng-types/src/mode.rs).
  When updating it, compare the CLI names in `Mode::as_str` (excluding the external
  decoder wrapper) with `XNG_MODES_ALL` in `installer`. List modes outside that
  installer list under “Directly in xng”.

## Search and link previews

The homepage serves its canonical URL, Open Graph and X card tags, and JSON-LD
without JavaScript. The station guide uses FAQ microdata on the visible answers.
Keep the setup steps and `llms.txt` in sync when commands or signal support change.
The sitemap contains the homepage only. Keep `404.html` at the root so Cloudflare
Pages returns 404 for missing resources.

Run `python3 tests/site_metadata_test.py` for the offline metadata checks.
To refresh the share card, run the following from the repository root with
Playwright and Chromium installed. Set the `?v=` value on each share image URL in `index.html` to the first 12
characters of the new PNG’s SHA-256 digest, then run the metadata checks again.

```sh
playwright screenshot --viewport-size 1200,630 --wait-for-timeout 500 "file://$PWD/tools/social-card.html" og-image.png
```

## Working on it

```bash
bash -n installer && shellcheck -S error installer
(cd tui && cargo test)
# The TUI scenarios drive the static build
pip install ziglang cargo-zigbuild
(cd tui && cargo zigbuild --release --target x86_64-unknown-linux-musl)
tests/e2e/run.sh                 # all scenarios (needs Docker)
tests/e2e/run.sh apps-native tui # just some

# Try the TUI against your working copy
(cd tui && cargo run -- --engine ../installer)
```

## Releasing

Bump `VERSION` in `installer` and `version` in `tui/Cargo.toml` together. When that
reaches `main`, the "TUI release" workflow builds the six binaries and publishes them
as release `installer-v<VERSION>` with `SHA256SUMS`; the installer downloads its own
version's binary from there and checks it. Until that release exists the one-liner
uses the plain questions.
