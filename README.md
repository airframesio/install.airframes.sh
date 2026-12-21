# install.airframes.sh

The Airframes Installer and the page that serves it at <https://install.airframes.sh>.

```bash
curl -sSL https://install.airframes.sh/installer | bash
```

It sets up an Airframes station (xng), the classic decoders, ADS-B feeding for
Airframes' partners, satellite clients and community apps.

[Watch the 10-second startup](media/installer-startup.mp4) · [Set up two radios in 33 seconds](media/station-walkthrough.mp4)

Both clips show the v5 terminal running on ARM64 Linux with simulated radios.
The walkthrough selects xng, ACARS Hub and HFDL Observer, then exports a
private plan without installing software. The [automation guide](docs/automation.md#replay-the-two-radio-walkthrough)
shows how to check the same plan from a script.

## Three ways to run it

| How | What you get |
| --- | --- |
| `installer` on a terminal | Search clients, assign radios, select feeds, preview the plan and watch the live install log |
| `installer --plain` | The same choices as numbered questions, one at a time (`--no-tui` works too) |
| `installer plan --config station.json --json` | Check the plan in a script, then replace `plan` with `--non-interactive` to apply |

`--no-intro` skips the opening animation. If the full-screen program can't be
fetched for a machine, the installer says so and carries on with the plain questions.

## Plan a station

Run the installer on the receiver. The website can prepare a command in your
browser or save the same choices to a JSON file. Only the receiver can check
USB devices and existing services. In the examples below, use `./installer` from this checkout or put the arguments
after `curl -sSL https://install.airframes.sh/installer | bash -s --` once released.

| In the terminal | Keys |
| --- | --- |
| Choose clients | `/` searches and `Tab` jumps to a group. Press `Enter` for one client, or mark several with `Space` and continue with `Enter`. |
| Check hardware | `F5` rescans attached radios |
| Configure a radio | `Enter` opens its modes, `Space` selects multiple modes, `Tab` edits the highlighted mode’s channels in MHz |
| Adjust settings | `F2` reveals advanced options. Use `Esc` to go back. |
| Check the plan | `End` jumps to review, `PgUp` and `PgDn` scroll, `P` previews without installing. Return to the settings to make changes or choose Install. Press `Y` when asked to confirm changes to existing services. |
| Save for a script | At review, press `E`, check the path, then press `Enter` to save. `Q` exits and prints the preview and apply commands. `Esc` goes back. |
| Manage a station | `S` shows status, `C` compares catalogs, `R` edits the highlighted managed client, `U` updates it with its saved settings |

```bash
installer detect
installer plan xng --station-id SAC-RX --modes '0=ais:vdes,1=off'
installer plan acarsdec dumpvdl2 --device acarsdec=RX1,dumpvdl2=RX2 --station-id SAC-RX
```

Selecting an app on its own leaves xng out. For example, choose only ACARS Hub
to view messages from an existing decoder, or select xng with ACARS Hub to
set up both. When editing a saved app, leave a field blank to keep its value.

**From a terminal to a script** — press `End` then `E` to export without
installing. The suggested file is `$HOME/airframes-station.json` (mode
0600). Existing files are never overwritten. Treat the file as private.
It can include a station name, UUID, location and feed destinations.
The export leaves approval to the caller and references credentials by
environment variable. [Replay a saved setup](docs/automation.md#2-build-a-plan).

Replace indices and serials with those from `detect`. `plan` (also
`--dry-run`) checks the setup without installing, signing in, registering a
station or restarting services. Private saved settings may need administrator
access. Linux exposes USB topology, serials and link speeds through sysfs.
Bus and CPU warnings are estimates. Check actual sample loss after startup.

### Use the installer from another tool

Start with [the automation guide](docs/automation.md) for stdin, exit codes,
error handling and a Python example. Keep the same arguments from preview
through setup. Use a private file for credentials.

The standalone `airframes-installer-tui` executable accepts these arguments
too. Run it without arguments in a terminal for guided setup, or substitute
it for `./installer` below. It includes the Bash installer from the same build.

```bash
./installer schema --json
./installer help hfdl-observer
./installer detect --json
./installer plan --config station.json --json
# After reviewing the plan on the receiver
./installer --config station.json --non-interactive --json
./installer status --json
```

### Station name, UUID and transport

On a new signed-in station, the installer uses the UUID returned by Airframes
for a supported xng feed. Keep the human-readable name in `--station-id`.
If the station already has a UUID, supply it with `--station-uuid` or leave
the saved value alone when renaming. Conflicting registration IDs stop setup.

```bash
installer plan xng --station-id SAC-RX --station-uuid "$STATION_UUID" --transport auto
installer plan reconfigure xng --station-id SAC-ROOF
installer status
```

Use `--station-uuid legacy` for older per-mode naming. Existing suffixed and
individually named feeds retain their identities. Classic clients keep sending
their ident on their own ports. xng needs 0.28+ for a configured UUID, 0.29+
for the gateway and 0.31+ for shared radios. When switching between native
and Docker, each installation keeps its own local xng state. Record any
xng-managed station IDs before switching.

| xng transport | Connection behavior |
| --- | --- |
| `auto` (default) | Try QUIC, allow TLS retry and fall back to direct feeds where supported |
| `quic` | Skip TLS retry. Direct feed fallback is still possible |
| `ports` | Use direct ingest ports, bypassing the gateway |

### Check for updates and make changes

```bash
installer catalog --json
installer catalog check
installer update xng
installer reconfigure xng --modes 'RX1=acars@131.55+131.725'
installer update dumpvdl2
installer update ais-catcher
installer reconfigure tar1090 --set tar1090.BEASTHOST=receiver.local
```

`catalog` lists the 29 bundled clients offline. `catalog check --json`
compares known versions with the catalog on install.airframes.sh, GitHub
main, installer.airframes.io and the latest GitHub release, in that order.
It skips invalid catalogs and those from older installer versions. It also
checks the xng release on GitHub. If all catalogs fail, the result reports
offline with a nonzero exit status.
Only version data comes from the remote catalog. Use the latest installer to
get updated recipes. A catalog version records the recipe for managed apps.
A floating image tag or an upstream package may change independently.

`update` defaults to xng and keeps the existing configuration and installation
method. A managed xng replacement stages the release before stopping the
service and restores the prior installation on a failed activation.
`reconfigure` reuses saved settings and maps radios by serial. It keeps
unlisted radios on their previous assignments and saves the previous TOML
at `/opt/airframes/config/station.toml.previous`. If the installer cannot
safely merge a custom file, it stops for review. Before activating a pinned
xng version, the installer checks the merged configuration for features that
version cannot handle.

On systemd receivers, `installer auto-update on` schedules weekly xng
updates. The service downloads the installer to a private runtime directory
and checks the download and Bash syntax before running it. Use
`installer auto-update off` to disable it. On other systems, run
`installer update xng` manually.

For a classic decoder, start with `installer plan reconfigure dumpvdl2`.
If an old profile has no saved device, the installer looks for its managed
Compose settings. If it still needs the serial, pass `--device SERIAL`.
Choose `--service` to run it at boot or `--no-service` for manual use.
A manual setup stays manual by default.

Update one client at a time. Managed app profiles are private and include
the feed settings needed for a restart. An app installed before profiles
were introduced needs one setup with its existing settings first. Standard
managed Docker app replacements can restart the old container if the new
one fails to start. Third-party native installers, package changes and
special satellite launchers have their own recovery procedures. Verify
reception and feed delivery after an update.

## Community apps on Linux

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
| ACARS Hub, ACARS Router, Ship Feeder | no | yes |
| HFDL Observer | no | passive monitoring or Web-888 receivers, AMD64 and ARM64 |
| ACARS Bridge | no | TCP or ZeroMQ subscriber, UDP or TCP relay |

Native installs need Debian, Ubuntu or Raspberry Pi OS with systemd. Satellite tools and hfdl-autopilot default to manual launch. Other native apps run as services.
Unattended: `--app-method native` (the default with `-y`), `docker`, or `auto`
(native where there is one, Docker for the container-only apps).

### View and route datalink traffic

- For searchable message history, [add ACARS Hub](docs/acars-hub.md). Add ACARS Router for deduplication or forwarding. Native acarsdec needs Router to feed both Hub and Airframes. For simultaneous VDL2 outputs, use dumpvdl2.
- For live HFDL activity, [set up HFDL Observer](docs/observer.md). Select it with xng or dumphfdl to mirror messages from the same SDR. It can also control Web-888 slots or receive JSON through ACARS Bridge.
- A local copy uses a separate destination. The xng Airframes output keeps its own transport policy. Assign the SDR to the decoder once.

```bash
installer plan xng acarshub --app-method docker --modes '0=acars'
installer plan xng hfdl-observer acars-router acarshub --app-method docker --modes '0=hfdl'
installer help acars-bridge
```

### Radio channels in xng

The installer offers all 43 built-in modes from xng v0.43.2 on compatible radios.
Choose a receiver in the terminal interface, select its modes and enter any
specific channels in MHz. Most modes have an automatic plan. xng opens a
shared radio once and gives the same samples to all its sessions.

Use `installer detect` to find a radio's serial or zero-based index. Prefer
the serial so USB device order can change. Give each radio a unique serial.
Use `installer plan xng` to review the assignments before installation.

```bash
# A marine receiver on an RTL-SDR, using the automatic channel plans
installer plan xng --modes "0=ais:vdes"

# One Airspy R2 sharing four channels between two modes, plus a marine radio
installer plan xng --modes "0=acars@131.55+131.725:vdl2@136.65+136.975,1=ais:vdes"

# Keep the second radio free for another program
installer plan xng --modes "0=acars@131.55+131.725,1=off"
```

In `--modes`, separate receivers with `,`, modes on the same receiver with
`:` and channels after `@` with `+`. Use `off` by itself. A fresh setup assigns
defaults to unlisted radios. Reconfiguration retains their saved assignments.
To apply a reviewed plan unattended, use `installer -y xng` with the same flags.

All channels on one radio must fit in a single capture. The example with
ACARS and VDL2 needs the R2's 10 MS/s capture. An RTL-SDR or Airspy Mini
needs separate radios for those channels. ADS-B and UAT each require
a dedicated receiver. The installer checks known limits and conflicts.
xng determines the exact gain, sample rate and automatic channel selection
at startup. If samples drop, reduce the number of channels or move wideband
receivers onto separate USB buses.

For voice, use `--modes "0=airband" --airband nearest` with a position, or
specify channels on each receiver with `--modes "0=airband@121.5+121.8"`.
Signed-in ATC feeds check new voice channels against the nearby directory.
Reconfiguring a saved channel keeps its label even offline.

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

### Choose your feed networks

Start with **Airframes** for supported xng and classic decoder data. For
Airframes AIS, select the AIS mode in xng. Airframes does not ingest ADS-B.
Choose a partner to share 1090 MHz traffic, or leave it local. Run
`installer feeds` for the available routes and `installer plan` with your
setup choices to review them before installing.

```bash
installer plan xng --modes RX01=ais --feeds airframes
installer plan xng --modes RX01=acars,RX02=adsb --feeds airframes,airplanes-live
installer plan readsb --feeds airplanes-live --lat 38.68001 --lon -120.99436 --alt 120m
installer plan --feeds airplanes-live --set airplanes-live.BEASTHOST=receiver.local
installer plan ultrafeeder --app-method docker --feeds adsb-fi,adsb-lol,theairtraffic
```

Substitute your serials and measured antenna position. Remove `plan` to
apply. An explicit `--feeds` list must include `airframes` when using xng
or classic decoders. Use `readsb` or xng ADS-B with that list instead of
combining it with the older `adsb` shortcut.

| Feed ID | Setup and what leaves the receiver |
| --- | --- |
| `airframes` | Supported xng or classic data. No ADS-B. |
| `airplanes-live` | ADS-B from a Beast receiver, plus MLAT when an accurate position and altitude are provided. [Check reception](https://airplanes.live/myfeed). |
| `plane-watch` | ADS-B from a Beast receiver. Enter the [feeder UUID key](https://atc.plane.watch) in the TUI or pass `--planewatch-key-env AIRFRAMES_SECRET_PLANEWATCH_KEY`. MLAT requires the Docker client. |
| `adsb-fi`, `adsb-lol`, `theairtraffic` | 1090 MHz only through [Docker Ultrafeeder](https://github.com/sdr-enthusiasts/docker-adsb-ultrafeeder). Each network gets a separate, persistent identifier. Sending to adsb.lol contributes data under [CC0](https://www.adsb.lol/docs/privacy-license). |
| `marinetraffic`, `vesselfinder`, `aishub` | Raw NMEA over UDP from [AIS-Catcher](https://jvde-github.github.io/AIS-catcher-docs/configuration/output/UDP/) to your assigned destinations. |

**MLAT shares the antenna position** with the selected network. Use the
antenna height above sea level in metres (`120m`) or feet (`394ft`).
Omit altitude for ADS-B only, or turn MLAT off separately with
`--set airplanes-live.ENABLE_MLAT=false` or `--set plane-watch.ENABLE_MLAT=false`.
The Plane.Watch key is separate from your Airframes station UUID. Prefer
the TUI on shared machines to avoid recording the key in shell history.

**Marine networks** assign addresses per station. Register with
[MarineTraffic](https://support.marinetraffic.com/en/articles/9552981-how-to-add-your-ais-station-and-share-data),
[VesselFinder](https://stations.vesselfinder.com/become-partner) or
[AISHub](https://www.aishub.net/join-us) first. Use their UDP host and
port in place of each example below.

```bash
installer plan ais-catcher --feeds marinetraffic,vesselfinder,aishub \
  --set ais-catcher.MARINETRAFFIC=first.example:10110 \
  --set ais-catcher.VESSELFINDER=second.example:10120 \
  --set ais-catcher.AISHUB=third.example:10130
```

`installer update ais-catcher` reuses the saved routes. To replace them,
run `installer reconfigure ais-catcher` with the new list and each assigned
endpoint. Use `--feeds none` with `reconfigure ais-catcher` or
`reconfigure ultrafeeder` to clear that app's managed routes. Separate
feeder apps remain installed until removed with `installer uninstall APP`.
A running local service does not establish network receipt. Check the
station page provided by each network.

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
- `tools/publish-catalog.py` builds `catalog.json`, `schema.json` and their embedded copies using the app metadata, classic build configuration, xng settings and `tools/cli_manifest.py`.
- `tools/tui-shot.py`: drives the TUI on a pseudo-terminal and saves PNG screenshots.
- `tests/e2e/`: end-to-end scenarios in containers with a stubbed API, Docker and systemd.
- `index.html`, `style.css`, `site.js`: the static installer page. Run `python3 tools/publish-catalog.py` after CSS or JS edits to refresh the asset URLs in `index.html`. Preview it with
  `python3 -m http.server 8000 --bind 127.0.0.1` at <http://127.0.0.1:8000>.
  The copy buttons read the displayed commands. Keep them in sync with `installer --help`.
  Check the signal catalog against [xng v0.43.2](https://github.com/airframesio/xng/blob/v0.43.2/crates/xng-types/src/mode.rs)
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
python3 tools/publish-catalog.py --check
for suite in satellite sdr identity radio-plan feeds lifecycle schema automation acars-hub observer migration-safety timer docker-profiles; do bash "tests/$suite.sh"; done
python3 tests/site_metadata_test.py
node tests/site_dom_test.cjs     # needs jsdom
(cd tui && cargo test --locked)
# The TUI scenarios drive the static build
pip install ziglang cargo-zigbuild
(cd tui && cargo zigbuild --release --target x86_64-unknown-linux-musl)
tests/e2e/run.sh                 # all scenarios (needs Docker)
# Set E2E_TUI_BIN to the absolute path of a Linux build for a different host architecture.
tests/e2e/run.sh apps-native tui # just some
tests/e2e/run.sh tui-walkthrough # repeat the video keystrokes, export and check the CLI plan
bash tests/live/replay.sh        # fetch catalog xng, then replay silent IQ with networking off

# Try the TUI against your working copy
(cd tui && cargo run --locked -- --engine ../installer)
```

## Releasing

Bump `VERSION` in `installer` and `version` in `tui/Cargo.toml` together.
Refresh `tui/Cargo.lock` with `(cd tui && cargo check)`, then run
`python3 tools/publish-catalog.py`. Include the generated catalog, schema and offline routing table in `site.js` alongside the embedded copies.
On `main`, the TUI release workflow publishes the six binaries, `installer`,
`schema.json`, `catalog.json` and `SHA256SUMS` as `installer-v<VERSION>`. The installer downloads and checks
the matching binary. Until that release exists, the one-liner falls back
to plain questions.

The release workflow verifies each new version published from main.
To repeat this check from a clean checkout of the release commit, run
`python3 tools/verify-release.py --commit "$(git rev-parse HEAD)" --attempts 12`.
This compares the live site and demo videos byte for byte with the checkout,
checks the release tag and validates all six binaries and the three shared
files against GitHub metadata and SHA256SUMS. Use `--output-dir <new-directory>`
to retain the verified release assets. Before merging, run
`python3 tools/verify-release.py --site-only --site https://<preview>.pages.dev`
against the Pages preview.
