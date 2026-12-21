# Embed the Airframes Installer

Use a local copy of the installer on the **receiver**. Pin that copy for a rollout so the plan and the installation use the same recipes. Use Bash 4 or newer and Python 3. Run the installer as its own process and check its exit status.

If you distribute the standalone `airframes-installer-tui` executable, you can use it in place of `./installer` throughout this guide. It runs the embedded installer with the caller’s stdin, stdout, stderr and exit status. Bash and Python are still required. Running it without arguments in an interactive terminal opens guided setup.

## 1. Discover what the receiver supports

```sh
./installer schema --json
./installer detect --json
./installer apps --json
./installer feeds --json
./installer help hfdl-observer
```

The [CLI manifest](../schema.json) is available offline from `schema --json` or `--help --json`. Read `commands` to build a menu, `clients[client_id].options` to select switches and `clients[client_id].settings` to build the fields passed through `--set`. The manifest also describes modes, aliases, supported methods, networks, choices and sensitive values. Use the manifest from the version you will run. Check its `schema` number, tolerate new fields and use `plan` for validation on the actual receiver.

## 2. Build a plan

To start with the guided setup, choose clients, configure radios and feeds, then press **End → E**. Confirm the path with **Enter**. Press **Q** to exit and print commands or **Esc** to return to review. The default is `$HOME/airframes-station.json`. The installer uses a numbered filename if needed and creates the file with mode 0600. Exporting leaves services untouched. It omits approval and uses `--no-sign-in` for a new xng setup. Sign in separately for account features such as ATC.

A fresh xng export records the reviewed modes, channels and inactive radios by serial where possible. Check USB order if the export uses indexes. Review added hardware before replay. On a legacy station, unedited assignments may be inherited at replay. Keep is the default unless you explicitly select takeover. An exported reconfiguration changes the existing profile, so replay it on the same receiver.

### Replay the two-radio walkthrough

The [33-second walkthrough](../media/station-walkthrough.mp4) shows how to create the file. Press **Space** to select xng, ACARS Hub and HFDL Observer, using **Tab** to jump between groups and the arrows to move within a group. Press **Enter** for settings. The demo skips sign-in, sets the ident to `SAC-RX` and leaves the UUID automatic.

Open the RTL-SDR with **Enter**. Press **Tab** on ACARS to enter two channels, then repeat on VDL2. Leave the Airspy HF+ on HFDL. Press **End** to review, **E** to export and **Enter** to save. Use the suggested preview command to check the file. All example serials and frequencies belong to the demo. Replace them with the actual serials from `detect` and channels for your area.

```sh
./installer plan --config "$HOME/airframes-station.json" --json
```

The equivalent preview using explicit arguments is below. It leaves the existing decoders in place and does not register a station.

```sh
./installer plan xng acarshub hfdl-observer --app-method docker \
  --station-id SAC-RX --transport auto --feeds airframes \
  --modes 'VHF01=acars@135.55+135.725:vdl2@136.975,HF02=hfdl' \
  --keep-old-decoders --no-sign-in --no-report --json
```

Check that the first radio has two sessions, the second runs HFDL, `local_datalink` is `acarshub`, `observer_source` is `passive` and `applied` is false. Check reception separately after installation.

### Supply secrets separately

The export lists any credential variables needed for preview and apply. Supply them through the child process environment. A Plane.Watch feeder key can be referenced by name in a config or on the command line.

```sh
./installer plan plane-watch --app-method docker \
  --set plane-watch.BEASTHOST=receiver.local \
  --planewatch-key-env AIRFRAMES_SECRET_PLANEWATCH_KEY --json
```

The general form is `--set-env APP.KEY=AIRFRAMES_SECRET_NAME`. For example, `--set-env plane-watch.API_KEY=AIRFRAMES_SECRET_PLANEWATCH_KEY` supplies the same key. Use the literal variable name with no dollar sign. Names must match `AIRFRAMES_SECRET_[A-Z0-9_]+`. Invalid names exit with status 2. A missing or empty value exits with status 3. Keep the station file private even when you use environment variables.

### Write your own configuration

Download **station.json** from the website or create a JSON array of strings. This example subscribes to a decoder on the local network and sends a copy of its HFDL JSON to a local dashboard. Replace the example hostname with a reachable TCP publisher.

```json
[
  "hfdl-observer", "acars-bridge",
  "--app-method", "docker",
  "--set", "acars-bridge.AB_SOURCE=decoder.local",
  "--set", "acars-bridge.AB_SOURCE_PORT=15556",
  "--set", "acars-bridge.AB_DESTINATION=airframes-hfdl-observer",
  "--set", "acars-bridge.AB_DESTINATION_PORT=5542",
  "--no-report"
]
```

```sh
./installer plan --config station.json --json
```

For USB receivers, prefer the unique serials from `detect`. For example, replace `HF01` with the serial of your HF receiver.

```sh
./installer plan xng acarshub hfdl-observer --modes HF01=hfdl \
  --app-method=docker --station-id=FIELD-HF --transport auto --feeds airframes --json
```

Add `--station-uuid` with an existing station UUID when you have one. Keep the ident for the display name. Select partner feeds explicitly. Check `data.clients`, `data.radios`, `data.feeds`, `data.stop` and any warnings before allowing changes. A plan checks the requested configuration. It cannot prove that a remote source is reachable, the USB bus can sustain capture, or a feed is delivering messages.

Read `networks.airframes.xng_ingest` in `schema --json` to build a picker for all xng modes. This describes the available routes in the bundled xng release. For a particular receiver, compare `data.requested_feeds` with `data.feeds` to see which selected networks apply. Each `data.radios[].sessions[].airframes` explains the route for that mode.

| Value | Meaning |
| --- | --- |
| `gateway-or-direct` | The gateway is enabled and a direct port is available as a fallback. |
| `gateway` | The mode needs the gateway. Switching to `ports` leaves it local. |
| `direct` | xng can feed this mode over a direct port. |
| `partner-only` | ADS-B and UAT have no Airframes ingest. Configure a compatible partner for sharing. |
| `local` | The current settings have no Airframes route for the mode. |
| `opt-in` | Additional sharing permission is needed. Selecting the decoder alone does not enable sharing. |
| `atc` | Signed-in airband uses the ATC path. |

## 3. Apply the same inputs and verify

```sh
./installer --config station.json --non-interactive --json
./installer apps --json
./installer status --json
```

Use `apps` for community clients and `status` for xng. Check the actual outputs too. For the relay example, open [HFDL Observer](http://127.0.0.1:8765/) on the receiver and check for new messages.

- `--json` disables terminal prompts, color and human logs. Supply it on the command line so a malformed file also produces a JSON error.
- `--non-interactive` accepts changes and disables interactive input, including device sign-in and password prompts. Arrange the necessary privileges first. For a device code, run `./installer sign-in` separately in a terminal.
- `--yes` or `-y` accepts confirmations. With `--json` it also authorizes changes. Use `plan` or `--dry-run` when you only want a preview.
- For human-readable output without ANSI styling, use `--no-color` or set `NO_COLOR=1`.

## 4. Edit only the settings that changed

```sh
./installer plan reconfigure acars-bridge --set acars-bridge.AB_SOURCE=new.local --json
./installer reconfigure acars-bridge --set acars-bridge.AB_SOURCE=new.local --non-interactive --json
./installer catalog check --json
./installer update hfdl-observer --non-interactive --json
```

Reconfigure a managed app from its saved profile. Omit unchanged settings, including credentials. Update one client per invocation. If the profile predates the installer’s saved settings, run setup once with its existing values. A failed catalog check can mean the network is offline. Keep the installed client and retry later.

For a classic decoder, preview `./installer plan reconfigure dumpvdl2 --json`. If a v4 profile is missing the radio and the installer cannot recover it from its Compose file, include `--device SERIAL`. Set `--service` or `--no-service` to change boot behavior. Omit both to keep saved behavior. Old manual setups stay stopped.

## Calling from Python

Pass an argument list to the process directly. This example runs a preview from stdin by default. The caller can explicitly request installation after reviewing the result.

```python
import json
import subprocess

def station(arguments, *, apply=False):
    action = ["--non-interactive"] if apply else ["plan"]
    result = subprocess.run(
        ["./installer", *action, "--config", "-", "--json"],
        input=json.dumps(arguments), text=True, capture_output=True, check=False,
    )
    reply = json.loads(result.stdout)
    if reply.get("schema") != 1 or reply.get("exit_code") != result.returncode:
        raise RuntimeError("Unexpected installer response")
    if result.returncode or not reply["ok"]:
        error = reply["error"]
        raise RuntimeError(f"{error['step']} ({error['code']}): {error['message']}")
    return reply

args = ["tar1090", "--app-method", "docker", "--set", "tar1090.TZ=UTC"]
preview = station(args)
print(preview["data"]["clients"], preview["warnings"])
```

## Input and result contract

`--config FILE` expands the array in place. Each item is one literal argument. Spaces inside a value stay in that argument. Use `--name value` or `--name=value` and repeat `--set APP.KEY=value` for each setting. The input allows one file, up to 256 KiB, 1–4096 nonempty strings, at most 32 KiB per string, with no control characters or nested configs. For `--config -`, pipe JSON to a local installer. A shell reading the installer itself from stdin already owns that stream.

Treat configurations as trusted instructions. They can include commands, consent flags and feed destinations. Keep consent in the calling program and validate user-editable fields against an allowlist. Use private files with mode 0600 or stdin for credentials. Avoid logging raw input, station identifiers, location data or third-party installation output.

Most commands return one JSON object on stdout. Check the process status as well as `ok`. The object includes `schema`, `installer`, `command`, `exit_code`, `data`, `warnings` and `error`. On success, `error` is null. On failure it contains `code`, `step` and `message`. Treat incomplete or unparsable output as an error. Use `schema --json`, `help --json`, `catalog --json` and `catalog check --json` as standalone documents with their own formats.

| Exit status | Caller action |
| --- | --- |
| 0 | Read the result and any warnings. |
| 1 | Check the failing step, receiver state, permissions and network. |
| 2 | Fix the arguments or configuration file. |
| 3 | Supply missing secret variables, obtain consent or complete an interactive step separately. |
| 4 | Check the unhealthy xng activation before retrying. |

See [ACARS Hub and Router](acars-hub.md) and [HFDL Observer and ACARS Bridge](observer.md) for receiver-specific routes and verification.
