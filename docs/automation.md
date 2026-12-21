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
| 3 | Obtain consent or complete an interactive step separately. |
| 4 | Check the unhealthy xng activation before retrying. |

See [ACARS Hub and Router](acars-hub.md) and [HFDL Observer and ACARS Bridge](observer.md) for receiver-specific routes and verification.
