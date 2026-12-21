#!/usr/bin/env python3
"""Regenerate the installer's app catalog from the Airwaves OS catalog.

Usage: tools/gen-catalog.py /path/to/airwaves-os/armbian/userpatches/extensions/airwaves-os/config/catalog.json

Writes the block between the "catalog:begin" and "catalog:end" markers in
./installer, and tui/src/catalog.json for the TUI. The Airwaves OS catalog is
the source of truth for images, ports and settings; this script adapts it to a
machine without the Airwaves manager (container names and host names become
airframes-<id>, manager-only settings are dropped).
"""
import json
import os
import shlex
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Installed natively by the installer (and fed to Airframes), not from here.
SKIP = {"xng", "acarsdec", "dumpvdl2", "dumphfdl"}

# Settings only the Airwaves manager understands.
DROP_KEYS = {
    "AIRWAVES_FORWARD_TO_ACARSHUB", "ACARSDEC_COMMAND_EXTRA", "DUMP_HFDL_COMMAND_EXTRA",
    "ENABLE_LOCAL_ACARSDEC", "LOCAL_ACARSDEC_SDR", "LOCAL_ACARSDEC_FREQUENCIES",
    "LOCAL_ACARSDEC_FEED_ID", "ENABLE_LOCAL_DUMPVDL2", "LOCAL_DUMPVDL2_SDR",
    "LOCAL_DUMPVDL2_FREQUENCIES", "LOCAL_DUMPVDL2_FEED_ID",
}

GROUPS = [
    ("ADS-B", ["ultrafeeder", "readsb", "dump978", "tar1090", "plane-watch", "airplanes-live"]),
    ("Datalink", ["acarshub", "acars-router", "hfdl-observer", "acars-bridge"]),
    ("Maritime", ["ais-catcher", "shipfeeder"]),
    ("Voice and sensors", ["rtl-airband", "rtl-433", "radiosonde-auto-rx"]),
    ("Satellites", ["satdump", "jaero", "iridium-sniffer", "iridium-toolkit", "aero-cli", "sdrreceiver", "gr-iridium", "inmarsat-sniffer"]),
    ("Optional tools", ["hfdl-autopilot"]),
]


def field(key, kind, label, default="", required=False, options=(), help=""):
    return {"key": key, "kind": kind, "required": required, "default": default,
            "options": list(options), "label": label, "help": help}


def satellite(app_id, name, revision, description, launch):
    # Local Docker builds use the same pinned trees and launchers as native.
    fields = []
    wideband = app_id in ("inmarsat-sniffer", "iridium-sniffer")
    if wideband or app_id in ("gr-iridium", "aero-cli"):
        fields = [
            field("RUN", "select", "Startup", "manual", options=["manual", "local", "feed"],
                  help="Manual installs the tools. Local starts reception at boot. Feed also sends decoded ACARS to Airframes."),
            field("SDR", "sdr", "Radio for startup",
                  help="Choose an RTL-SDR or HackRF, or leave blank to assign a free one." if wideband else
                       "Leave blank to assign a free RTL-SDR when starting automatically."),
            field("STATION", "text", "Station ID for feeding", help="Required for feed unless a station ID was provided."),
        ]
        if app_id == "inmarsat-sniffer":
            fields.extend([
                field("SAT", "select", "Inmarsat satellite", "choose", options=["choose", "4F3", "3F5", "AF1", "F1"],
                      help="Match the antenna pointing. 4F3 at 98W, 3F5 at 54W, AF1 at 25E, F1 at 83.5E."),
                field("MODE", "select", "Signals", "aero", options=["aero", "stdc", "full"],
                      help="Aero supports feeding. Experimental STD-C is local only. Full receives both on a HackRF. F1 is Aero only."),
            ])
        if app_id == "aero-cli":
            fields.extend([
                field("BAND", "select", "Inmarsat band", "L", options=["L", "C"]),
                field("MHZ", "text", "Receiver MHz", help="For automatic startup. Use the downconverted frequency for C-band."),
                field("RATE", "select", "Bit rate", "1200", options=["600", "1200", "10500"]),
            ])
    return {
        "id": app_id, "name": name, "version": revision, "revision": revision,
        "image": f"airframes-local/{app_id}:{revision[:12]}",
        "description": description, "notes": [launch],
        "needs_sdr": False, "sdr_types": ["rtlsdr", "hackrf"] if wideband else (["rtlsdr"] if fields else []), "ports": [], "web_port": "",
        "env": {f["key"]: f["default"] for f in fields}, "fields": fields, "command": [], "tmpfs": [],
    }


# Apps the installer offers that the Airwaves OS catalog doesn't have. Their
# settings go into a config file the installer writes, not the environment.
OBSERVER_FIELDS = [
    field("SOURCE", "select", "HFDL source", "passive", options=["passive", "web888"],
          help="Passive listens for local JSON. Select xng HFDL to connect it automatically. Web-888 manages your network receiver."),
    field("HOST", "text", "Web-888 address", help="IP address or DNS name reachable from Docker. Required for Web-888."),
    field("PORT", "number", "Web-888 port", "8073"),
    field("RECEIVERS", "number", "Web-888 receiver slots", "1", help="Reserve 1 to 13 free slots on this Web-888."),
    field("RANKED", "text", "Preferred ground stations", help="Web-888 only. List HFDL ground station IDs in priority order, e.g. 1,2,9. Remaining stations follow."),
    field("AIRFRAMES", "select", "Send Web-888 data to Airframes", "false", options=["false", "true"],
          help="Uses the dumphfdl TCP feed. Avoid enabling if another tool already forwards this data."),
    field("STATION", "text", "Web-888 station ident", help="Required for an Airframes feed from Web-888."),
    field("HUB", "select", "Send Web-888 data to ACARS Hub", "false", options=["false", "true"],
          help="Select ACARS Hub too or use an existing managed Hub with its HFDL input enabled."),
]
BRIDGE_FIELDS = [
    field("AB_SOURCE", "text", "Decoder host", required=True, help="A decoder serving a TCP stream or a ZeroMQ publisher reachable from Docker."),
    field("AB_SOURCE_PORT", "number", "Decoder port", required=True),
    field("AB_SOURCE_PROTOCOL", "select", "Decoder protocol", "tcp", options=["tcp", "zmq"]),
    field("AB_DESTINATION", "text", "Receiver host", help="Blank counts messages in the log. Enter the receiving host to also forward them."),
    field("AB_DESTINATION_PORT", "number", "Receiver port", help="Required with a receiver host. For HFDL Observer use airframes-hfdl-observer and UDP 5542."),
    field("AB_DESTINATION_PROTOCOL", "select", "Receiver protocol", "udp", options=["udp", "tcp"]),
    field("AB_STAT_INTERVAL", "number", "Log interval (minutes)", "5", help="Print message counts every 1 to 1440 minutes."),
]

EXTRA = {
    "hfdl-observer": {
        "id": "hfdl-observer", "name": "HFDL Observer", "version": "0.1.4-b644e2cdd7b3",
        "image": "ghcr.io/sdr-enthusiasts/docker-hfdlobserver@sha256:419f7eb17ec7b77ebf20771198832c2b0d98d748528bc149d94102cd95cb1ab9",
        "description": "View HFDL traffic from xng or dumphfdl on a local heatmap, or manage a Web-888 receiver. Requires Docker on AMD64 or ARM64.",
        "notes": ["Open http://127.0.0.1:8765/ on the station for the heatmap. Read /display.json for scripts."],
        "needs_sdr": False, "sdr_types": [], "ports": ["127.0.0.1:5542:5542/udp", "127.0.0.1:8765:8765/tcp"], "web_port": "8765",
        "env": {f["key"]: f["default"] for f in OBSERVER_FIELDS}, "fields": OBSERVER_FIELDS, "command": [], "tmpfs": [],
    },
    "acars-bridge": {
        "id": "acars-bridge", "name": "ACARS Bridge", "version": "0.3.1-a08f02de9c0f",
        "image": "airframes-local/acars-bridge:a08f02de9c0f",
        "description": "Monitor decoder messages on a TCP or ZeroMQ stream. Optionally relay them to ACARS Hub, ACARS Router or HFDL Observer.",
        "notes": ["See docker logs -f airframes-acars-bridge for receive statistics."],
        "needs_sdr": False, "sdr_types": [], "ports": [], "web_port": "",
        "env": {f["key"]: f["default"] for f in BRIDGE_FIELDS}, "fields": BRIDGE_FIELDS, "command": [], "tmpfs": [],
    },
    "hfdl-autopilot": {
        "id": "hfdl-autopilot", "name": "hfdl-autopilot", "version": "0.2.0", "image": "",
        "description": "Archived ARM-only frequency scheduler for dumphfdl. Requires a separate dumphfdl installation.",
        "notes": ["Run hfdl-autopilot --help. The bundled station table is /opt/airframes/hfdl-autopilot/systable.json."],
        "needs_sdr": False, "sdr_types": [], "ports": [], "web_port": "",
        "env": {}, "fields": [], "command": [], "tmpfs": [],
    },
    "aero-cli": satellite("aero-cli", "aero-cli", "ec3d4a3a38d40f7a7c75dbd49175095462e97a04",
                          "Headless Inmarsat Aero L-band and C-band receiver and ACARS decoder.",
                          "Use aero-publish --help and aero-decode --help for manual reception."),
    "sdrreceiver": satellite("sdrreceiver", "SDRReceiver", "9697d369ddaa5601435f5794e7ee67149d959729",
                             "Multichannel RTL-SDR desktop receiver for JAERO.",
                             "Start sdrreceiver -s <file.ini> from a desktop. Sample configurations are in /opt/airframes/sdrreceiver/sample_ini."),
    "gr-iridium": satellite("gr-iridium", "gr-iridium", "a09b2546194a644bc756c6f25589ba8869c45433",
                            "GNU Radio Iridium demodulator with an ACARS pipeline using iridium-toolkit.",
                            "Run iridium-extractor --help for receiver options. This build includes a private copy of iridium-toolkit."),
    "jaero": satellite("jaero", "JAERO", "1d4e515921244aec1d85a03f5f38b4e7818fdbe6",
                       "Inmarsat Aero ACARS decoder for the Linux desktop.",
                       "Run jaero from a graphical session and select your receiver audio input."),
    "inmarsat-sniffer": satellite("inmarsat-sniffer", "inmarsat-sniffer", "38b642286d9031ae6d38244ea9f00b1ab20d88e8",
                                   "Multichannel Inmarsat L-band Aero and experimental STD-C/EGC receiver.",
                                   "Run inmarsat-sniffer --list-satellites to see the available channel plans."),
    "iridium-sniffer": satellite("iridium-sniffer", "iridium-sniffer", "404c8ce76cfb54aaa46bc098bbfe32a1849a199d",
                                  "Iridium L-band receiver and ACARS decoder for SDRs or IQ recordings.",
                                  "Run iridium-sniffer --help for SDR and recording options."),
    "iridium-toolkit": satellite("iridium-toolkit", "iridium-toolkit", "f32730ffb1efcf0f1a543602dafd38246d356016",
                                  "Iridium frame parser and ACARS reassembler for demodulated data.",
                                  "Run iridium-parser --help and iridium-toolkit --help for reassembly options."),
    "airplanes-live": {
        "id": "airplanes-live", "name": "Airplanes.Live Feeder", "version": "latest",
        "description": "Feeds ADS-B aircraft data to Airplanes.Live, an Airframes partner, from an ADS-B source "
                       "on this device (xng, readsb or Ultrafeeder), with MLAT when the antenna position is set.",
        # Airplanes.Live has no image of its own; its guide for containers is
        # Ultrafeeder, here with no radio: it only relays the Beast stream. Same id
        # and settings as the Airwaves OS catalog's entry (airwaves-os PR 163).
        "image": "ghcr.io/sdr-enthusiasts/docker-adsb-ultrafeeder:latest-build-845",
        "needs_sdr": False, "sdr_types": [],
        "ports": [], "web_port": "",
        "env": {"BEASTHOST": "", "BEASTPORT": "30005", "LAT": "", "LONG": "", "ALT": "", "MLAT_USER": "",
                "ENABLE_MLAT": "true", "UUID": "", "ULTRAFEEDER_CONFIG": "",
                "TAR1090_DISABLE": "true", "GRAPHS1090_DISABLE": "true", "TZ": "UTC"},
        "fields": [
            field("BEASTHOST", "text", "ADS-B source"),
            field("BEASTPORT", "number", "ADS-B source port", "30005"),
            field("LAT", "text", "Latitude"),
            field("LONG", "text", "Longitude"),
            field("ALT", "text", "Antenna altitude", help="Above sea level, with m or ft, for example 120m."),
            field("MLAT_USER", "text", "Name on the MLAT map"),
            field("ENABLE_MLAT", "select", "Enable MLAT", "true", options=["true", "false"],
                  help="Needs the antenna position."),
        ],
        "command": [], "tmpfs": ["/run:exec,size=256M", "/tmp:size=128M", "/var/log:size=32M"],
        "notes": ["Needs an ADS-B source: xng with a radio on ADS-B (recommended), readsb, Ultrafeeder, "
                  "or a receiver elsewhere on your network.",
                  "No account or key is needed. Check your feed at https://airplanes.live/myfeed."],
    },
    "radiosonde-auto-rx": {
        "id": "radiosonde-auto-rx", "name": "radiosonde_auto_rx", "version": "1.9.0",
        "description": "Finds and decodes weather balloons (radiosondes) on 400-406 MHz by itself, "
                       "shows them on its own web page and feeds SondeHub, an MQTT broker and other trackers.",
        "image": "ghcr.io/projecthorus/radiosonde_auto_rx:v1.9.0",
        "needs_sdr": True, "sdr_types": ["rtlsdr"],
        "ports": ["5000:5000/tcp"], "web_port": "5000",
        "network": "host",
        "volumes": ["/etc/radiosonde_auto_rx/station.cfg:/opt/auto_rx/station.cfg:ro",
                    "{{DIR}}/log:/opt/auto_rx/log"],
        "env": {"SONDE_SERIAL": "", "SONDE_CALLSIGN": "", "AIRFRAMES": "true", "AIRFRAMES_API_KEY": "", "LAT": "", "LONG": "", "ALT": "",
                "SONDEHUB": "true", "MQTT_HOST": "", "MQTT_PORT": "1883", "MQTT_USER": "",
                "MQTT_PASSWORD": "", "MQTT_TLS": "false", "MQTT_TOPIC": "sonde/", "UDP_HOST": "", "UDP_PORT": "55673"},
        "fields": [
            field("SONDE_SERIAL", "sdr", "SDR device", required=True),
            field("SONDE_CALLSIGN", "text", "Station ident (callsign)",
                  help="Credits your reception on Airframes and SondeHub, for example XX-KSEA-SONDE."),
            field("AIRFRAMES", "select", "Feed Airframes", "true", options=["true", "false"],
                  help="Over MQTT (mqtt.airframes.io, TLS), which carries every frame in full, "
                       "and the UDP summary to feed.airframes.io."),
            field("AIRFRAMES_API_KEY", "text", "Airframes API key (optional)",
                  help="Publishes for your own stations. Blank feeds anonymously."),
            field("LAT", "text", "Latitude"),
            field("LONG", "text", "Longitude"),
            field("ALT", "text", "Antenna altitude"),
            field("SONDEHUB", "select", "Upload to SondeHub", "true", options=["true", "false"]),
            field("MQTT_HOST", "text", "Own MQTT broker (instead of Airframes')",
                  help="Every decoded frame is published in full to sonde/<serial> on this broker. "
                       "The UDP summary carries only part of it. Blank for no MQTT; off turns it off again."),
            field("MQTT_PORT", "number", "MQTT port", "1883"),
            field("MQTT_USER", "text", "MQTT user"),
            field("MQTT_PASSWORD", "text", "MQTT password"),
            field("MQTT_TLS", "select", "MQTT over TLS", "false", options=["false", "true"]),
            field("MQTT_TOPIC", "text", "MQTT topic prefix", "sonde/"),
            field("UDP_HOST", "text", "UDP summary to (blank: automatic)"),
            field("UDP_PORT", "number", "UDP summary port", "55673"),
        ],
        "command": [], "tmpfs": [],
        "notes": ["Its settings are in /etc/radiosonde_auto_rx/station.cfg.",
                  "Use a 400 MHz antenna with a clear view of the sky."],
    },
}

# Short settings labels where the catalog's label is long.
SDR_NAMES = {"rtl_sdr": "rtlsdr", "airspy": "airspy", "airspy_hf": "airspyhf",
             "hack_rf": "hackrf", "sdr_play": "sdrplay"}


def host(s):
    return s.replace("airwaves-", "airframes-") if isinstance(s, str) else s


def notes(app):
    out = []
    for n in app.get("install_notes") or []:
        if "Airwaves" in n or "airwaves" in n or "wizard" in n or "Settings" in n:
            continue
        out.append(n)
    return out


def main():
    src = sys.argv[1]
    apps = {a["id"]: a for a in json.load(open(src))}
    order = [i for _, ids in GROUPS for i in ids]
    missing = [i for i in order if i not in apps and i not in EXTRA]
    if missing:
        sys.exit(f"not in the catalog: {missing}")
    new = sorted(set(apps) - set(order) - SKIP)
    if new:
        print(f"note: catalog apps not offered by the installer: {new}", file=sys.stderr)

    out_apps = []
    for group, ids in GROUPS:
        for i in ids:
            if i in EXTRA:
                out_apps.append(dict(EXTRA[i], group=group))
                continue
            a = apps[i]
            env = {k: host(v) for k, v in a["env"].items() if k not in DROP_KEYS}
            fields = []
            for f in a["config_fields"]:
                if f["key"] in DROP_KEYS or f["key"] == "TZ":
                    continue
                fields.append({
                    "key": f["key"], "kind": f["kind"],
                    "required": bool(f.get("required")),
                    "default": host(f.get("default") or ""),
                    "options": f.get("options") or [],
                    "label": f.get("label") or f["key"],
                    "help": host(f.get("help") or ""),
                })
            ports = []
            web = ""
            for p in a["ports"]:
                hp = p.get("host_port") or p["container_port"]
                ports.append(f'{hp}:{p["container_port"]}/{p["protocol"]}')
            for o in a.get("outputs") or []:
                if o.get("kind") in ("web", "audio") and o.get("port") and not web:
                    web = str(o["port"])
            extra = {}
            if i == "acarshub":
                # Hub receives each decoder's native JSON on its own port.
                env.update(ENABLE_HFDL="true", ALLOW_REMOTE_UPDATES="False")
                for item in fields:
                    if item["key"] == "ENABLE_HFDL":
                        item["default"] = "true"
                extra["volumes"] = ["{{DIR}}/data:/run/acars"]
                extra["notes"] = [
                    "Select xng, dumpvdl2 or dumphfdl together with ACARS Hub to send it a local copy.",
                    "For external decoders, send ACARS, VDL2 and HFDL JSON to UDP 5550, 5555 and 5556 respectively.",
                ]
            elif i == "acars-router":
                # Distinct host ports allow Hub and Router on one machine.
                ports = [f"{10000 + n}:{10000 + n}/tcp" for n in (5550, 5555, 5556)]
                ports += [f"{20000 + n}:{n}/udp" for n in (5550, 5555, 5556)]
                for key, label in [("AR_SEND_UDP_HFDL", "Send HFDL to (UDP host:port)"),
                                   ("AR_RECV_ZMQ_VDLM2", "Receive VDLM2 from (ZMQ host:port)")]:
                    env.setdefault(key, "")
                    if not any(f["key"] == key for f in fields):
                        fields.append(field(key, "text", label))
                for item in fields:
                    if item["key"].startswith("AR_SEND_UDP_"):
                        item["help"] = "Optional. Select ACARS Hub to connect it automatically. Separate other host:port targets with a semicolon."
                extra["notes"] = [
                    "Local UDP inputs are 25550 for ACARS, 25555 for VDL2 and 25556 for HFDL.",
                    "Use TCP 15550, 15555 or 15556 to subscribe to the corresponding stream.",
                ]
            out_apps.append({
                "id": i, "group": group, "name": a["name"], "version": a["version"],
                "description": host(a["description"]),
                "image": a["image"],
                "needs_sdr": bool(a["requires_sdr"]),
                "sdr_types": [SDR_NAMES.get(s, s) for s in a.get("sdr_types") or []],
                "ports": ports, "web_port": web, "env": env, "fields": fields,
                "command": a.get("command") or [], "tmpfs": a.get("tmpfs") or [],
                "notes": notes(a), **extra,
            })

    os.makedirs(os.path.join(ROOT, "tui", "src"), exist_ok=True)
    with open(os.path.join(ROOT, "tui", "src", "catalog.json"), "w") as fh:
        json.dump(out_apps, fh, indent=1)
        fh.write("\n")

    q = shlex.quote
    lines = ["# Generated by tools/gen-catalog.py from the Airwaves OS catalog. Do not edit.",
             "CATALOG_APPS=(" + " ".join(a["id"] for a in out_apps) + ")",
             "declare -A APP_NAME=() APP_GROUP=() APP_DESC=() APP_IMAGE=() APP_NEEDS_SDR=() APP_SDR_TYPES=()",
             "declare -A APP_PORTS=() APP_WEB_PORT=() APP_ENV=() APP_FIELDS=() APP_CMD=() APP_TMPFS=() APP_NOTES=()",
             "declare -A APP_VOLUMES=() APP_NETWORK=() APP_REVISION=()"]
    for a in out_apps:
        i = a["id"]
        def put(var, val):
            lines.append(f"{var}[{i}]={q(val)}")
        put("APP_NAME", a["name"])
        put("APP_GROUP", a["group"])
        put("APP_DESC", a["description"])
        put("APP_IMAGE", a["image"])
        if a.get("revision"):
            put("APP_REVISION", a["revision"])
        put("APP_NEEDS_SDR", "true" if a["needs_sdr"] else "false")
        put("APP_SDR_TYPES", " ".join(a["sdr_types"]))
        put("APP_PORTS", " ".join(a["ports"]))
        put("APP_WEB_PORT", a["web_port"])
        put("APP_ENV", "\n".join(f"{k}={v}" for k, v in a["env"].items()))
        # key|kind|required|default|options|label
        put("APP_FIELDS", "\n".join(
            "|".join([f["key"], f["kind"], "1" if f["required"] else "0", f["default"],
                      ",".join(f["options"]), f["label"].replace("|", "/")])
            for f in a["fields"]))
        put("APP_CMD", "\n".join(a["command"]))
        put("APP_TMPFS", "\n".join(a["tmpfs"]))
        put("APP_NOTES", "\n".join(a["notes"]))
        if a.get("volumes"):
            put("APP_VOLUMES", "\n".join(a["volumes"]))
        if a.get("network"):
            put("APP_NETWORK", a["network"])
    block = "\n".join(lines) + "\n"

    path = os.path.join(ROOT, "installer")
    text = open(path).read()
    b, e = "# catalog:begin\n", "# catalog:end\n"
    if b not in text or e not in text:
        sys.exit("installer has no catalog:begin / catalog:end markers")
    head, rest = text.split(b, 1)
    _, tail = rest.split(e, 1)
    open(path, "w").write(head + b + block + e + tail)
    print(f"{len(out_apps)} apps written")


if __name__ == "__main__":
    main()
