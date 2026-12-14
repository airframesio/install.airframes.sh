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
| JAERO (`jaero`) and `sdrreceiver` | Desktop Inmarsat Aero decoder and multichannel receiver | local build, X11 |
| `aero-cli` | Headless Inmarsat Aero publisher and decoder | local build |
| `inmarsat-sniffer` | Multichannel Aero L-band and experimental STD-C/EGC | local build |
| `iridium-sniffer` | Iridium L-band SDR and IQ decoder | local build |
| `gr-iridium` | GNU Radio demodulator with a private copy of iridium-toolkit | local build |
| `iridium-toolkit` | Python frame parser and ACARS reassembler | local build |
| `hfdl-autopilot` | Archived 0.2.0 scheduler for dumphfdl, ARM64 and ARMHF only | no |
| SatDump | built from its release source (command-line program, no service) | yes |
| radiosonde_auto_rx | built from source into `/opt/radiosonde_auto_rx`, own Python environment | yes (its own image) |
| ACARS Hub, ACARS Router, Ship Feeder | no (published as containers only) | yes |

Native installs need Debian, Ubuntu or Raspberry Pi OS with systemd. Satellite tools and hfdl-autopilot default to manual launch. Other native apps run as services.
Unattended: `--app-method native` (the default with `-y`), `docker`, or `auto`
(native where there is one, Docker for the container-only apps).

### Radio channels in xng

The installer offers all 43 built-in modes from xng v0.42.0 on compatible radios.
Select a mode in the terminal UI or pass a serial or index in `--modes`.
For `aero-l`, `aero-c`, `vor`, `ils` and `dme`, append `@MHz` with the channel
at the receiver. For C-band use your downconverter output. Example frequencies
are illustrative. Use the channel at your site.

```bash
installer -y xng --modes "0=vor@113.2,1=ils@110.3"
installer -y xng --modes "0=aero-l@1545.075"
```

HackRF supports `rid-bt` (2402 MHz by default, also 2426 or 2480) and
`drone-rf` (2440 MHz by default). Use `@MHz` to change either.
FT8, FT4 and WSPR use xng's built-in HF plans and need an HF-capable radio.

### Satellite clients

Select **Satellites** in the app list. The seven source builds below use pinned
commits and default to manual launch. Budget extra build time and several GB of
free space, particularly for GNU Radio and Docker.

```bash
installer -y jaero sdrreceiver
installer -y iridium-sniffer iridium-toolkit
installer -y aero-cli gr-iridium inmarsat-sniffer
installer apps
```

- On a desktop, start `sdrreceiver -s /path/to/receiver.ini` and select its
  ZeroMQ output in `jaero`. SDRReceiver examples are in
  `/opt/airframes/sdrreceiver/sample_ini`. Copy one and review the frequencies
  and network bindings before use.
- For headless Aero setups see `aero-publish --help` and `aero-decode --help`.
- For Iridium see `iridium-sniffer --help` or `iridium-extractor --help`.
  Process recorded frames with `iridium-parser capture.bits | iridium-toolkit -m acars`.
  The standalone toolkit includes `iridium-acars-to-airframes`.

#### Start at boot

For `aero-cli`, `inmarsat-sniffer`, `iridium-sniffer` or `gr-iridium`, choose **local** to receive
at boot, or **feed** to also send decoded ACARS to Airframes. The installer
assigns a free radio with a unique serial. Both sniffers support RTL-SDR and HackRF. The other two services use RTL-SDR. Use `APP.SDR` to choose one by
serial or index. Each service uses a dedicated radio. The gr-iridium service
runs the toolkit pipeline automatically. The Iridium services listen to a
2 MHz portion of the band centered at 1622 MHz on RTL-SDR. With a HackRF, iridium-sniffer samples 10 MHz.

```bash
installer -y iridium-sniffer --set iridium-sniffer.RUN=local
installer -y inmarsat-sniffer --set inmarsat-sniffer.RUN=local --set inmarsat-sniffer.SAT=4F3
installer -y gr-iridium --set gr-iridium.RUN=feed --set gr-iridium.STATION=MY-STATION
installer -y aero-cli --set aero-cli.RUN=local --set aero-cli.SDR=00000002 \
  --set aero-cli.BAND=L --set aero-cli.MHZ=1545.075 --set aero-cli.RATE=1200
```

For [inmarsat-sniffer](https://github.com/alphafox02/inmarsat-sniffer), select the
satellite your antenna points at with `SAT`. The built-in plans are `4F3` (98°W),
`3F5` (54°W), `AF1` (25°E) and `F1` (83.5°E). The default `MODE=aero` supports
opt-in ACARS forwarding. For local reception, experimental `MODE=stdc` selects
maritime safety messages and `MODE=full` receives both signals on a HackRF.
F1 has no STD-C channel in the pinned release.

For aero-cli choose L or C and 600, 1200 or 10500 bps. The publisher binds
to loopback port 6004. Check reception with `journalctl -u airframes-aero-cli`
or `docker logs airframes-aero-cli`. Rerun with `RUN=manual` to stop automatic
startup. Use `installer uninstall <app>` to remove the app. System packages stay installed.

#### Docker

Use `--app-method docker` with the same selections. Docker builds images locally
on the target machine. Manual installs print the image tag. Run a manual client
with `docker run --rm -i IMAGE iridium-toolkit --help`, substituting the printed
tag. Automatic receivers need a Linux Docker host with local USB access.

For a desktop container on Linux, use an X11 session with a working Xauthority
file. Pass only the display socket and a read-only cookie file. For example,
set `IMAGE` to the JAERO image tag shown during installation and run

```bash
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp -e DISPLAY \
  -e XAUTHORITY=/tmp/xauth -v "${XAUTHORITY:-$HOME/.Xauthority}:/tmp/xauth:ro" \
  -v /tmp/.X11-unix:/tmp/.X11-unix:ro "$IMAGE" jaero
```

Configure audio or the receiver's ZeroMQ endpoint separately. A container has
its own loopback address. For SDRReceiver also provide the receiver INI file
and access to the selected RTL-SDR.

### Optional HFDL scheduler

`installer -y hfdl-autopilot` installs the archived ARM release and its
station table with SHA-256 verification. It needs a separate dumphfdl binary.
Start it manually with a free radio. See `hfdl-autopilot --help` and
`/opt/airframes/hfdl-autopilot/systable.json`.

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
  Check the signal catalog against [xng v0.42.0](https://github.com/airframesio/xng/blob/v0.42.0/crates/xng-types/src/mode.rs)
  and XNG_MODES_ALL, excluding the external decoder wrapper. Run
  `bash tests/satellite.sh` for offline channel and startup checks.
  Run the Satellite clients workflow to build, launch and remove each Docker
  image on a clean runner. Include `[test-satellite]` in a commit changing the
  installer or its live satellite test to run the workflow on push.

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
