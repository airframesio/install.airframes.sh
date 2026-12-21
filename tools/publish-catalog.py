#!/usr/bin/env python3
"""Publish the same discovery data to the static site and the one-file installer."""
import hashlib
import json
import re
import sys
from pathlib import Path

from cli_manifest import manifest

root = Path(__file__).resolve().parents[1]
script = root / "installer"
source = script.read_text()


def setting(name):
    return re.search(r'^' + name + r'="([^"]+)"', source, re.M)[1]


clients = [dict(id="xng", name="xng", group="Airframes", version=setting("XNG_VERSION_FALLBACK"),
                methods=["native", "docker"],
                description="Run multiple compatible modes and channels on each radio. Feed Airframes and serve a local dashboard.")]
classic = {"acarsdec": "ACARS on VHF", "dumpvdl2": "VDL Mode 2",
           "dumphfdl": "HF Data Link", "vdlm2dec": "Alternative VDL Mode 2 decoder"}
for key, data in json.loads((root / "build-config.json").read_text())["decoders"].items():
    clients.append(dict(id=key, name=key, group="Classic", version=data["version"],
                        methods=["binary", "source", "docker"], description=classic[key]))
native = re.search(r"^NATIVE_APPS=\(([^)]+)\)", source, re.M)[1].split()
apps = {a["id"]: a for a in json.loads((root / "tui/src/catalog.json").read_text())}
for app in apps.values():
    entry = {k: app[k] for k in ("id", "name", "description", "version", "group")}
    entry["methods"] = (["native"] if app["id"] in native or app["id"] == "hfdl-autopilot" else []) + (["docker"] if app["image"] else [])
    clients.append(entry)
catalog = dict(schema=1, installer=setting("VERSION"), clients=clients,
               modes=setting("XNG_MODES_ALL").split())
ingest = {}
for policy in ("gateway-or-direct", "gateway", "local", "atc", "partner-only", "opt-in"):
    for mode in setting("XNG_INGEST_" + policy.upper().replace("-", "_")).split():
        if mode in ingest:
            sys.exit(f"Duplicate ingest policy for {mode}")
        ingest[mode] = policy
if set(ingest) != set(catalog["modes"]):
    sys.exit(f"Check xng ingest policies for {sorted(set(ingest) ^ set(catalog['modes']))}")
catalog["xng_ingest"] = {m: ingest[m] for m in catalog["modes"]}
schema = manifest(catalog, apps, classic)


def embed(text, marker, data):
    # Compact single-line JSON inside a quoted heredoc. Neither Bash nor the
    # generator interpolates content from descriptions or app defaults.
    header = "  cat <<'" + marker + "'\n"
    start = text.index(header) + len(header)
    end = text.index("\n" + marker + "\n", start)
    return text[:start] + json.dumps(data, separators=(",", ":")) + text[end:]


def pretty(data):
    return json.dumps(data, indent=2, ensure_ascii=False) + "\n"


engine = embed(source, "CATALOG_JSON", catalog)
engine = embed(engine, "SCHEMA_JSON", schema)
outputs = {root / "catalog.json": pretty(catalog), root / "schema.json": pretty(schema), script: engine}
site = root / "site.js"
js = site.read_text()
start = js.index("  const ingest = ") + len("  const ingest = ")
end = js.index(";\n  // End generated ingest", start)
outputs[site] = js[:start] + pretty(catalog["xng_ingest"]).strip().replace("\n", "\n  ") + js[end:]

# Pages can cache JS and CSS longer than HTML. Stamp the actual generated
# bytes so returning browsers pick up a matching pair on every release.
index = root / "index.html"
original_html = html = index.read_text()
for asset in (site, root / "style.css"):
    data = outputs[asset].encode() if asset in outputs else asset.read_bytes()
    version = hashlib.sha256(data).hexdigest()[:12]
    html, count = re.subn(r'"' + re.escape(asset.name) + r'(?:\?v=[a-f0-9]+)?"',
                          f'"{asset.name}?v={version}"', html)
    if count != 1:
        sys.exit(f"Expected one reference to {asset.name} in index.html")
outputs[index] = html
originals = {script: source, site: js, index: original_html}

for path, body in outputs.items():
    current = path.read_text() if path.exists() else None
    if current == body:
        continue
    if "--check" in sys.argv:
        sys.exit(f"Run python3 tools/publish-catalog.py to refresh {path.name}")
    if path in originals and current != originals[path]:
        sys.exit(f"{path.name} changed while generating the catalog. Run the generator again.")
    path.write_text(body)
