#!/usr/bin/env python3
"""Publish the same discovery data to the static site and the one-file installer."""
import json
import re
import sys
from pathlib import Path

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
for app in json.loads((root / "tui/src/catalog.json").read_text()):
    entry = {k: app[k] for k in ("id", "name", "description", "version", "group")}
    entry["methods"] = (["native"] if app["id"] in native or app["id"] == "hfdl-autopilot" else []) + (["docker"] if app["image"] else [])
    clients.append(entry)
catalog = dict(schema=1, installer=setting("VERSION"), clients=clients,
               modes=setting("XNG_MODES_ALL").split())
compact = json.dumps(catalog, separators=(",", ":"))
marker = "CATALOG_JSON"
start = source.index("  cat <<'" + marker + "'\n") + len("  cat <<'" + marker + "'\n")
end = source.index("\n" + marker + "\n", start)
outputs = {root / "catalog.json": json.dumps(catalog, indent=2, ensure_ascii=False) + "\n",
           script: source[:start] + compact + source[end:]}
for path, body in outputs.items():
    if "--check" in sys.argv:
        if not path.exists() or path.read_text() != body:
            sys.exit(f"Run python3 tools/publish-catalog.py to refresh {path.name}")
    else:
        path.write_text(body)
