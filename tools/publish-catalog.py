#!/usr/bin/env python3
"""Publish the same discovery data to the static site and the one-file installer."""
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
for path, body in outputs.items():
    current = path.read_text() if path.exists() else None
    if current == body:
        continue
    if "--check" in sys.argv:
        sys.exit(f"Run python3 tools/publish-catalog.py to refresh {path.name}")
    if path == script and current != source:
        sys.exit("The installer changed while generating its catalog. Run the generator again.")
    path.write_text(body)
