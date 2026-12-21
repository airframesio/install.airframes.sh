#!/usr/bin/env bash
# Check the CLI contract without opening USB devices, contacting services or
# installing anything. Run from a checkout with bash 4+ and Python 3.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 tools/publish-catalog.py --check
source <(sed '/^# Entry point\./,$d' installer)
bundled_schema > "$BUILD_DIR/manifest"
bundled_catalog > "$BUILD_DIR/catalog"
# Keep offline discovery and generated review screens in sync with Bash for
# every mode, both transports, and receivers without an Airframes sign-in.
(
  for mode in $XNG_MODES_ALL; do
    AF_USERNAME=test
    XNG_CAN_GATEWAY=true
    FEED_TRANSPORT=auto
    printf '%s %s ' "$mode" "$(xng_feed_policy "$mode")"
    FEED_TRANSPORT=ports
    printf '%s ' "$(xng_feed_policy "$mode")"
    FEED_TRANSPORT=auto
    XNG_CAN_GATEWAY=false
    printf '%s ' "$(xng_feed_policy "$mode")"
    XNG_CAN_GATEWAY=true
    AF_USERNAME=""
    xng_feed_policy "$mode"
  done
) > "$BUILD_DIR/ingest"
{
  for client in "${CATALOG_APPS[@]}"; do
    echo "[$client]"
    printf '%s\n' "${APP_ENV[$client]}"
  done
} > "$BUILD_DIR/environment"
python3 - "$BUILD_DIR" <<'PY'
import json
import re
import sys
from pathlib import Path

base = Path(sys.argv[1])
doc = json.loads((base / "manifest").read_text())
catalog = json.loads((base / "catalog").read_text())
assert doc == json.loads(Path("schema.json").read_text())
assert doc["installer"] == catalog["installer"]
assert doc["schema"] == 1
assert doc["modes"] == catalog["modes"]
policy = doc["networks"]["airframes"]["xng_ingest"]
assert policy == catalog["xng_ingest"] and set(policy) == set(doc["modes"])
for row in (base / "ingest").read_text().splitlines():
    mode, auto, ports, legacy, unsigned = row.split()
    assert auto == policy[mode], row
    assert ports == legacy == {"gateway": "local", "gateway-or-direct": "direct"}.get(auto, auto), row
    assert unsigned == ("local" if auto == "atc" else auto), row
print("ok all xng routes with gateway, direct, legacy and signed-out stations")
assert set(doc["exit_codes"]) == set("01234")
assert doc["config"]["items"] == {"type": "string"}
print("ok published CLI manifest matches embedded schema and catalog")

# Fail CI if new switches appear in parse_args but aren't discoverable.
options = doc["options"]
spelling = set(options)
for name, spec in options.items():
    assert name.startswith("--") and spec["description"], name
    assert type(spec["takes_value"]) is bool and type(spec["sensitive"]) is bool, name
    assert spec["takes_value"] == ("value" in spec), name
    assert not spelling.intersection(spec["aliases"]), name
    spelling.update(spec["aliases"])
    for link in ("conflicts", "requires", "implies"):
        assert set(spec.get(link, ())) <= options.keys(), (name, link)
    if "choices" in spec and "default" in spec:
        assert spec["default"] in spec["choices"], name
parser = Path("installer").read_text().split("\nparse_args() {", 1)[1].split("\n}", 1)[0]
labels = re.findall(r"^\s*([A-Za-z0-9_-]+(?:\|[A-Za-z0-9_-]+)*)\)", parser, re.M)
switches = {key for group in labels for key in group.split("|") if key.startswith("-")}
assert switches and switches <= spelling, sorted(switches - spelling)
assert "-y" in options["--yes"]["aliases"]
assert options["--non-interactive"]["implies"] == ["--yes"]
assert options["--set"]["repeatable"] and options["--modes"]["repeatable"]
assert options["--station-uuid"]["literals"] == ["legacy"]
assert options["--transport"]["choices"] == ["auto", "quic", "ports"]
assert options["--token"]["sensitive"] and options["--planewatch-key"]["sensitive"]
assert not doc["commands"]["plan"]["mutates"]
assert doc["commands"]["update"]["mutates"]
assert doc["commands"]["schema"]["output"] == doc["commands"]["help"]["output"] == "schema"
assert doc["commands"]["sign-in"]["options"] == ["--station-id"]
print("ok CLI switch coverage, aliases, value types and relationships")

# Compare every --set key and recipe default to what the shell actually loads.
environment = {}
for line in (base / "environment").read_text().splitlines():
    if line.startswith("["):
        entries = environment[line[1:-1]] = {}
    elif line:
        key, value = line.split("=", 1)
        entries[key] = value
clients = doc["clients"]
assert {c["id"] for c in catalog["clients"]} == clients.keys()
assert environment.keys() == {key for key, c in clients.items() if c["kind"] == "app"}
for client in catalog["clients"]:
    key = client["id"]
    spec = clients[key]
    assert spec["methods"] == client["methods"] and spec["methods"], key
    assert set(spec["options"]) <= options.keys(), key
    fields = spec["settings"]
    assert fields.keys() == environment.get(key, {}).keys(), (key, fields.keys(), environment.get(key, {}).keys())
    for name, field in fields.items():
        assert field["default"] == environment[key][name], (key, name)
        assert type(field["required"]) is bool and type(field["sensitive"]) is bool, (key, name)
        if any(word in name for word in ("PASSWORD", "API_KEY", "TOKEN", "SECRET")):
            assert field["sensitive"] and not field["default"], (key, name)
        if field.get("choices") and field["default"]:
            assert field["default"] in field["choices"], (key, name)
observer = clients["hfdl-observer"]["settings"]
assert observer["RANKED"]["applicable_when"] == {"SOURCE": ["web888"]}
assert 12 not in observer["RANKED"]["item_choices"] and observer["RECEIVERS"]["maximum"] == 13
bridge = clients["acars-bridge"]["settings"]
assert bridge["AB_DESTINATION"]["requires"] == ["AB_DESTINATION_PORT"]
assert bridge["AB_DESTINATION_PORT"]["maximum"] == 65535 and bridge["AB_SOURCE"]["sensitive"]
assert clients["plane-watch"]["settings"]["API_KEY"]["required"]
assert clients["readsb"]["settings"]["READSB_RTLSDR_DEVICE"]["auto_assign"]
assert "acars-hub" in clients["acarshub"]["aliases"]
assert set(clients["xng"]["dedicated_modes"]) <= set(doc["modes"])
for key, network in doc["networks"].items():
    assert set(network["clients"]) <= clients.keys(), key
    for path in network.get("required_settings", []):
        app, setting = path.split(".")
        assert clients[app]["settings"][setting]["network"] == key
assert next(iter(doc["networks"])) == "airframes"
print("ok methods, required inputs, networks and settings for %s clients" % len(clients))
PY

# Work without the checkout, including a piped installer.
export AIRFRAMES_NO_TTY=1
./installer schema --json > "$BUILD_DIR/local"
bash -s -- schema --json < installer > "$BUILD_DIR/piped"
./installer --help --json > "$BUILD_DIR/help"
python3 - "$BUILD_DIR" <<'PY'
import json
from pathlib import Path
import sys
base = Path(sys.argv[1])
for output in ["local", "piped", "help"]:
    assert json.loads((base / output).read_text()) == json.loads((base / "manifest").read_text()), output
print("ok offline schema discovery from the installer, piped script and JSON help")
PY
