#!/usr/bin/env python3
# Stand-in for curl in the end-to-end tests: serves the installer, GitHub
# release info, a fake Airframes API (device sign-in, station registration,
# ATC directory) and a fake xng dashboard (/tmp/fake/state.json).
import json, os, sys, shutil, time, email.utils
args = sys.argv[1:]
url = None; out = None; wfmt = None; data = None; method = "GET"; hdrs = []; head = False
i = 0
while i < len(args):
    a = args[i]
    if a in ("-o",): out = args[i+1]; i += 2; continue
    if a in ("-w",): wfmt = args[i+1]; i += 2; continue
    if a in ("-X",): method = args[i+1]; i += 2; continue
    if a in ("--data", "-d"): data = args[i+1]; i += 2; continue
    if a in ("-H",): hdrs.append(args[i+1]); i += 2; continue
    if a in ("-m", "--max-time"): i += 2; continue
    if a in ("-I", "--head"): head = True
    if a.startswith("http"): url = a
    i += 1
state = "/tmp/fakeapi"; os.makedirs(state, exist_ok=True)
log = open(state + "/requests.log", "a")
log.write("%s %s %s %s\n" % (method, url, data or "", " ".join(h for h in hdrs if h.startswith("Authorization"))))
def reply(code, body):
    if head:
        # FAKE_DATE_OFFSET: how far the server's clock is ahead of ours
        when = time.time() + int(os.environ.get("FAKE_DATE_OFFSET", "0"))
        sys.stdout.write("HTTP/2 %d\r\ndate: %s\r\n\r\n" % (code, email.utils.formatdate(when, usegmt=True)))
        sys.exit(0)
    s = body if isinstance(body, str) else json.dumps(body)
    if out:
        open(out, "w").write(s)
    else:
        sys.stdout.write(s)
    if wfmt:
        sys.stdout.write(wfmt.replace("\\n", "\n").replace("%{http_code}", str(code)))
    sys.exit(0 if code < 400 or wfmt else 22)
if url and url.startswith("http://127.0.0.1") and "/api/state" in url:
    if os.path.exists("/tmp/fake/state.json"):
        sys.stdout.write(open("/tmp/fake/state.json").read()); sys.exit(0)
    sys.exit(7)
if url and url.startswith("http://127.0.0.1") and "/api/airframes" in url:
    reply(200, {"enabled": True, "connected": True, "transport": "tcp",
                "feeds": [{"mode": "acars", "state": "open"}]})
if url == "https://install.airframes.sh/installer":
    sys.stdout.write(open(os.environ.get("INSTALLER", "/t/installer")).read()); sys.exit(0)
if url and "api.github.com/repos/airframesio/xng/releases/latest" in url:
    reply(200, {"tag_name": os.environ.get("XNG_LATEST", "v0.23.1")})
if url and "github.com/airframesio/xng/releases/download" in url and url.endswith("/SHA256SUMS"):
    # XNG_SUMS: "good" lists the tarball's real hash, "bad" a wrong one, unset: no file
    mode = os.environ.get("XNG_SUMS", "")
    if not mode: sys.stderr.write("curl: (22) 404\n"); sys.exit(22)
    import hashlib, glob
    src = os.environ.get("XNG_TARBALL", "/tmp/fake/xng.tgz")
    h = hashlib.sha256(open(src, "rb").read()).hexdigest() if mode == "good" else "0" * 64
    name = os.environ.get("XNG_TARBALL_NAME", "")
    lines = "%s  %s\n" % (h, name) if name else ""
    if not name:
        ver = url.split("/download/")[1].split("/")[0]
        for arch in ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "armv7-unknown-linux-gnueabihf"):
            lines += "%s  xng-%s-%s.tar.gz\n" % (h, ver, arch)
    open(out, "w").write(lines); sys.exit(0)
if url and "github.com/airframesio/xng/releases/download" in url:
    src = os.environ.get("XNG_TARBALL", "/tmp/fake/xng.tgz")
    if not os.path.exists(src): sys.stderr.write("curl: (22) 404\n"); sys.exit(22)
    shutil.copy(src, out); sys.exit(0)
if url and "github.com/airframesio/install.airframes.sh/releases/download/installer-v" in url:
    # TUI_BIN_SRC: the TUI binary to serve; TUI_SUMS=bad lists a wrong hash
    src = os.environ.get("TUI_BIN_SRC", "")
    if not src or not os.path.exists(src): sys.stderr.write("curl: (22) 404\n"); sys.exit(22)
    if url.endswith("/SHA256SUMS"):
        import hashlib
        h = hashlib.sha256(open(src, "rb").read()).hexdigest() if os.environ.get("TUI_SUMS") != "bad" else "0" * 64
        open(out, "w").writelines("%s  airframes-installer-tui-linux-%s\n" % (h, arch) for arch in ("amd64", "arm64"))
        sys.exit(0)
    shutil.copy(src, out); sys.exit(0)
if url and url.endswith("/auto_rx/station.cfg.example") and out:
    # radiosonde_auto_rx's example settings; only its testing branch has MQTT
    cfg = ("[sdr_1]\ndevice_idx = 0\n[location]\nstation_lat = 0.0\nstation_lon = 0.0\nstation_alt = 0.0\n"
           "[habitat]\nuploader_callsign = CHANGEME\n[sondehub]\nsondehub_enabled = True\n"
           "[oziplotter]\npayload_summary_host = <broadcast>\npayload_summary_port = 55673\n")
    if "/v1.9.0/" not in url:
        cfg += ("[mqtt]\nmqtt_enabled = False\nmqtt_hostname = localhost\nmqtt_port = 1883\nmqtt_use_ssl = False\n"
                "mqtt_username = autorx\nmqtt_password = autorx\nmqtt_topic_prefix = sonde/\n")
    open(out, "w").write(cfg); sys.exit(0)
if url and url.startswith("https://raw.githubusercontent.com/") and out:
    # Upstream install scripts for the native apps: a stand-in that records
    # how it was run and leaves behind the files the installer goes on to edit
    open(out, "w").write("""#!/bin/bash
echo "%s $*" >> /tmp/fake/upstream.log
case "%s" in
  *readsb-install.sh)
    printf 'RECEIVER_OPTIONS="--device 0 --device-type rtlsdr --gain auto --ppm 0"\nDECODER_OPTIONS="--max-range 450"\nNET_OPTIONS="--net --net-bo-port 30005"\n' > /etc/default/readsb
    printf '#!/bin/sh\necho "$@" > /tmp/fake/readsb-location\n' > /usr/local/bin/readsb-set-location; chmod +x /usr/local/bin/readsb-set-location ;;
  *aiscatcher-install)
    mkdir -p /etc/AIS-catcher; printf '# AIS-catcher configuration\n\n' > /etc/AIS-catcher/config.cmd ;;
esac
[ -z "$UPSTREAM_FAILS" ] || { echo "upstream script broke"; exit 1; }
""" % (url, url))
    sys.exit(0)
api = "https://api.airframes.io"
if url and url.startswith(api):
    path = url[len(api):]
    if path == "/auth/device/code":
        reply(200, {"device_code": "dev-123", "user_code": "WDJB-MJHT", "verification_uri": "https://app.airframes.io/device",
                    "verification_uri_complete": "https://app.airframes.io/device?user_code=WDJB-MJHT", "expires_in": 900, "interval": 1})
    if path == "/auth/token":
        n = int(open(state + "/polls").read()) if os.path.exists(state + "/polls") else 0
        open(state + "/polls", "w").write(str(n + 1))
        if n < int(os.environ.get("PENDING_POLLS", "2")):
            reply(400, {"error": "authorization_pending"})
        reply(200, {"access_token": "acc-xyz", "refresh_token": "ref-abc", "token_type": "Bearer", "expires_in": 3600,
                    "user": {"id": 4242, "username": "semicolons"}})
    if path == "/feeder/station":
        body = json.loads(data)
        if body.get("source_type") not in ("acars", "vdl", "hfdl", "ais", "aero-acars", "iridium-acars"):
            reply(400, {"error": "invalid_source_type"})
        if body["ident"] in os.environ.get("TAKEN", "").split(","):
            reply(409, {"error": "station_ident_taken"})
        reply(201, {"created": True, "claimed": False, "station": {
            "ident": body["ident"], "uuid": body.get("uuid", "57d0d635-68a8-4af2-b580-69e79a9be9a6")}})
    if path == "/installer/report":
        json.loads(data)
        open(state + "/report.json", "a").write(data + "\n")
        reply(int(os.environ.get("REPORT_STATUS", "202")), {"ok": True})
    if path.startswith("/stations/ident/"):
        # /tmp/fake/stations.json: {"IDENT-ACARS": seconds since last report, ...}
        known = json.load(open("/tmp/fake/stations.json")) if os.path.exists("/tmp/fake/stations.json") else {}
        ident = path[len("/stations/ident/"):]
        if ident not in known: reply(200, "")
        at = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(time.time() - known[ident]))
        reply(200, {"ident": ident, "status": "active", "lastReportAt": at})
    if path.startswith("/v1/atc/frequencies"):
        rows = [
            (120.500, "KMHR", "TWR", 9), (127.400, "KMHR", "GND", 9), (119.100, "KMCC", "TWR", 18),
            (121.200, "KSAC", "TWR", 21), (125.700, "KSMF", "TWR", 26), (121.700, "KSMF", "GND", 26),
            (125.250, "NCT", "APP", 22), (126.000, "KSAC", "ATIS", 21), (118.000, "KSMF", "CLNC", 26),
        ]
        reply(200, {"data": [{"id": n, "frequencyMhz": f, "frequencyHz": int(f*1e6), "service": s, "name": "%s %s" % (i_, s),
                              "facility": {"ident": i_, "type": "airport"}, "streamable": True, "distanceNm": d}
                             for n, (f, i_, s, d) in enumerate(rows)]})
    reply(404, {"error": "not_found"})
sys.stderr.write("curl stub: no network in this test (%s)\n" % url); sys.exit(22)
