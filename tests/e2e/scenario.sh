#!/bin/bash
# One end-to-end scenario, inside a python:3.11-slim-bookworm container with
# the repository at /t. Prints the installer output, then "ASSERT ok|FAIL ..."
# lines that run.sh checks. Usage: scenario.sh <name>
set -u
T=/t/tests/e2e
export AIRFRAMES_APP_SETTLE=0 INSTALLER=/t/installer AIRFRAMES_SYSFS_USB=/tmp/usb AIRFRAMES_NO_TTY=1 TZ=America/Los_Angeles
mkdir -p /usr/local/bin /tmp/fake /tmp/usb /run/systemd/system
install -m 755 "$T/fakecurl.py" /usr/local/bin/curl

# Two RTL-SDRs by default. Scenarios with more radio owners add their own.
add_rtl() {
  local i="$1" d
  d=/tmp/usb/1-1.$i; mkdir -p $d
  echo 0bda > $d/idVendor; echo 2838 > $d/idProduct; echo "0000000$i" > $d/serial
}
add_rtl 1
add_rtl 2
# Stubs: packages, docker, systemd, logs, USB listing
printf '#!/bin/sh\necho "[stub] apt-get $*" >&2\n' > /usr/local/bin/apt-get
printf '#!/bin/sh\nexit 1\n' > /usr/local/bin/apt-cache
install -m 755 "$T/fakedocker.py" /usr/local/bin/docker
mkdir -p /tmp/fake/docker
cat > /usr/local/bin/systemctl <<'S'
#!/bin/sh
echo "$*" >> /tmp/fake/systemctl.log
q=false; [ "$2" = "--quiet" ] && q=true
[ "$q" = true ] && u="$3" || u="$2"
case "$1" in
  is-active)
    case "$u" in
      xng-station) st=$(cat /tmp/fake/svc 2>/dev/null || echo inactive) ;;
      *) [ -f "/tmp/fake/active-$u" ] && st=active || st=inactive ;;
    esac
    [ "$q" = true ] || echo "$st"; [ "$st" = active ] ;;
  is-enabled)
    [ -f "/tmp/fake/enabled-$u" ] && st=enabled || st=disabled
    [ "$q" = true ] || echo "$st"; [ "$st" = enabled ] ;;
  enable|disable)
    act="$1"; now=false; shift
    for u in "$@"; do
      case "$u" in --now) now=true; continue ;; -*) continue ;; esac
      if [ "$act" = enable ]; then touch "/tmp/fake/enabled-$u"; [ "$now" = true ] && touch "/tmp/fake/active-$u"
      else rm -f "/tmp/fake/enabled-$u"; [ "$now" = true ] && rm -f "/tmp/fake/active-$u"; fi
    done; true ;;
  start|restart) [ "$2" = xng-station ] && cp /tmp/fake/svc.next /tmp/fake/svc 2>/dev/null; touch "/tmp/fake/active-$2"; true ;;
  stop) rm -f "/tmp/fake/active-$2"; [ "$2" = xng-station ] && echo inactive > /tmp/fake/svc; true ;;
  is-failed) [ -f "/tmp/fake/failed-$u" ] ;;
  reset-failed) rm -f "/tmp/fake/failed-$2" ;;
  list-unit-files) exit 1 ;;
  *) true ;;
esac
S
printf '#!/bin/sh\ncat /tmp/fake/journal 2>/dev/null\n' > /usr/local/bin/journalctl
# timedatectl: NTP on unless /tmp/fake/ntp-off exists
cat > /usr/local/bin/timedatectl <<'S'
#!/bin/sh
echo "timedatectl $*" >> /tmp/fake/timedatectl.log
case "$1" in
  show) [ -f /tmp/fake/ntp-off ] && echo no || echo yes ;;
  set-ntp) [ "$2" = true ] && rm -f /tmp/fake/ntp-off ;;
esac
S
printf '#!/bin/sh\necho "Bus 001 Device 004: ID 0bda:2838 Realtek RTL2838"\n' > /usr/local/bin/lsusb
# qrencode stand-in (only installed by the qr scenarios): a 33-module code,
# "##" per module in ASCII, one cell per module and a marker otherwise
cat > /tmp/fake/qrencode <<'S'
#!/bin/sh
echo "$*" >> /tmp/fake/qrencode.log
for a in "$@"; do t="$a"; done
case " $* " in
  *" ASCII "*) i=0; while [ $i -lt 33 ]; do printf '%066d\n' 0 | tr 0 '#'; i=$((i+1)); done ;;
  *) echo "QRCODE-FOR $t"; printf '%033d\n' 0 | tr 0 '#' ;;
esac
S
chmod +x /tmp/fake/qrencode
chmod +x /usr/local/bin/*
echo active > /tmp/fake/svc.next
printf 'INFO xng station started\n' > /tmp/fake/journal
NOW=$(date +%s)
cat > /tmp/fake/state.json <<J
{"now":$NOW,"started":$((NOW-30)),"totals":{"acars":12},"last_seen":{"acars":$((NOW-4))},"sessions":[{"sdr":"driver=rtlsdr,serial=00000001","serial":"00000001","mode":"acars","channels":[1],"center_mhz":130.5}]}
J

# Fake xng release: a binary that only prints its version
fake_release() {
  local d=/tmp/rel/xng-v$1-x86_64-unknown-linux-gnu
  rm -rf /tmp/rel; mkdir -p "$d"
  if [ "${2:-ok}" = ok ]; then printf '#!/bin/sh\necho "xng %s"\n' "$1" > "$d/xng"; else printf '#!/bin/sh\nexit 1\n' > "$d/xng"; fi
  chmod +x "$d/xng"; tar czf /tmp/fake/xng.tgz -C /tmp/rel .
}
fake_release 0.23.1
export XNG_LATEST=v0.23.1

# These scenarios deliberately simulate a permanently failed service.
case "$1" in
  failed|report-not-running|migration-failure)
    printf '#!/bin/sh\nexit 0\n' > /usr/local/bin/sleep
    chmod +x /usr/local/bin/sleep ;;
esac

# Decoders set up the old way: systemd units like the old installer's, and
# containers like sdr-enthusiasts' and AIS-catcher's
old_unit() {  # old_unit <name> <ExecStart> [enabled|stopped]
  mkdir -p /etc/systemd/system
  printf '[Unit]\nDescription=Airframes decoder\n\n[Service]\nExecStart=%s\nRestart=always\n\n[Install]\nWantedBy=multi-user.target\n' "$2" > "/etc/systemd/system/$1.service"
  [ "${3:-enabled}" = enabled ] && touch "/tmp/fake/enabled-$1" "/tmp/fake/active-$1"
  return 0
}
old_container() {  # old_container <name> <image> <restart> <env json> <cmd json>
  cat > "/tmp/fake/docker/$1.json" <<J
{"Name": "/$1", "Config": {"Image": "$2", "Env": $4, "Cmd": $5, "Entrypoint": null},
 "State": {"Running": true}, "HostConfig": {"RestartPolicy": {"Name": "$3"}}}
J
}
OLDF=/opt/airframes/config/old-decoders.tsv

I='bash -s --'
run() { echo "\$ installer $*"; bash -s -- "$@" < "$INSTALLER" 2>&1; echo "EXIT=$?"; }
check() { if eval "$2"; then echo "ASSERT ok   $1"; else echo "ASSERT FAIL $1"; fi; }
TOML=/etc/xng/station.toml
TUI=${TUI_TEST_BIN:-/t/tui/target/x86_64-unknown-linux-musl/release/airframes-installer-tui}
REQ=/tmp/fakeapi/requests.log

case "$1" in
  unattended)
    out=$(run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "two sessions" '[ "$(grep -c "^\[\[session\]\]" $TOML)" = 2 ]'
    check "acars + vdl2" 'grep -q "mode = \"acars\"" $TOML && grep -q "mode = \"vdl2\"" $TOML'
    check "service unit" 'grep -q "^ExecStart=/usr/local/bin/xng station /etc/xng/station.toml" /etc/systemd/system/xng-station.service'
    check "station checked" 'echo "$out" | grep -q "xng is running"'
    check "no sign-in file" '[ ! -e /etc/xng/atc.json ]'
    check "nothing else stopped" '! echo "$out" | grep -q "Stopped airframes-"'
    check "no auto-update unasked" '[ ! -e /etc/systemd/system/airframes-xng-update.timer ]'
    ;;
  signin)
    fake_release 0.43.2
    export XNG_LATEST=v0.43.2 XNG_SUMS=good
    out=$(run -y xng --sign-in --lat 38.68 --lon -120.99 --modes 00000001=acars,00000002=airband --airband nearest); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "code shown" 'echo "$out" | grep -q "WDJB-MJHT"'
    check "atc.json 0600" '[ "$(stat -c %a /etc/xng/atc.json)" = 600 ]'
    check "refresh token saved" 'grep -q "ref-abc" /etc/xng/atc.json'
    check "station registered" 'grep -q "POST https://api.airframes.io/feeder/station .*Bearer acc-xyz" $REQ'
    check "server UUID bound to unsuffixed station" 'grep -q "^station-uuid = \"57d0d635-68a8-4af2-b580-69e79a9be9a6\"" $TOML && grep -q "^auto-suffix = false" $TOML'
    check "xng gateway" 'grep -q "^transport = \"quic\"" $TOML'
    check "native state persists" 'grep -q "^Environment=XNG_STATE_DIR=/etc/xng$" /etc/systemd/system/xng-station.service'
    check "airband atc output" 'grep -q "^\[outputs.airband.atc\]" $TOML'
    check "airband channels" 'grep -q "^\[\[session.airband.channel\]\]" $TOML'
    id=$(sed -n 's/^station-id *= *"\(.*\)"/\1/p' $TOML)
    check "station page linked" 'echo "$out" | grep -q "Its page: https://app.airframes.io/stations/$id$"'
    check "summary links page" 'echo "$out" | grep -q "On Airframes: .*https://app.airframes.io/stations/$id"'
    check "full link shown" 'echo "$out" | grep -q "https://app.airframes.io/device?user_code=WDJB-MJHT"'
    check "tried to install qrencode" 'echo "$out" | grep -q "Installing qrencode"'
    check "no QR without qrencode" '! echo "$out" | grep -q "scan this"'
    out=$(run status); echo "$out"
    check "status links page" 'echo "$out" | grep -q "Page:     https://app.airframes.io/stations/$id$"'
    check "status reports actual gateway transport" 'echo "$out" | grep -q "Gateway:  connected over TLS/TCP"'
    out=$(run -y sign-in --station-id SAME-STATION); echo "$out"
    check "sign-in rename preserves station UUID" 'echo "$out" | grep -qx "EXIT=0" && grep -q "^station-id = \"SAME-STATION\"" $TOML && grep -q "^station-uuid = \"57d0d635-68a8-4af2-b580-69e79a9be9a6\"" $TOML'
    ;;
  qr)
    cp /tmp/fake/qrencode /usr/local/bin/qrencode
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    out=$(AIRFRAMES_COLUMNS=100 LC_ALL=C.UTF-8 run sign-in); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "QR of the full link" 'echo "$out" | grep -q "^    QRCODE-FOR https://app.airframes.io/device?user_code=WDJB-MJHT"'
    check "half blocks with UTF-8" 'grep -q -- "-t ANSIUTF8" /tmp/fake/qrencode.log'
    check "link shown too" 'echo "$out" | grep -q "Or open this link"'
    check "no install attempt" '! echo "$out" | grep -q "Installing qrencode"'
    : > /tmp/fake/qrencode.log
    # 33 modules: 37 columns with half blocks, 70 without UTF-8
    out=$(AIRFRAMES_COLUMNS=60 LC_ALL=C LANG= run sign-in); echo "$out"
    check "narrow without UTF-8: link only" '! echo "$out" | grep -q QRCODE-FOR && echo "$out" | grep -q "user_code=WDJB-MJHT"'
    check "wider hint" 'echo "$out" | grep -q "Make the window wider"'
    out=$(AIRFRAMES_COLUMNS=36 LC_ALL=C.UTF-8 run sign-in); echo "$out"
    check "too narrow: link only" '! echo "$out" | grep -q QRCODE-FOR && echo "$out" | grep -q "Make the window wider"'
    out=$(AIRFRAMES_COLUMNS=80 LC_ALL=C LANG= run sign-in); echo "$out"
    check "plain ANSI without UTF-8" 'echo "$out" | grep -q QRCODE-FOR && grep -q -- "-t ANSI " /tmp/fake/qrencode.log'
    out=$(AIRFRAMES_NO_QR=1 AIRFRAMES_COLUMNS=100 run sign-in); echo "$out"
    check "AIRFRAMES_NO_QR" '! echo "$out" | grep -q QRCODE-FOR && ! echo "$out" | grep -q "Make the window wider"'
    ;;
  sign-in-later)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    out=$(run sign-in); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "atc.json written" 'grep -q "ref-abc" /etc/xng/atc.json'
    check "station registered" 'grep -q "/feeder/station" $REQ'
    check "airband hint" 'echo "$out" | grep -q "To add airband audio"'
    # A station that already has an airband job gets the ATC output
    printf '\n[[session]]\nsdr = "driver=rtlsdr,serial=00000003"\nmode = "airband"\n' >> $TOML
    out=$(run sign-in); echo "$out"
    check "airband atc added" 'grep -q "^\[outputs.airband.atc\]" $TOML'
    check "xng restarted" 'grep -q "restart xng-station" /tmp/fake/systemctl.log'
    out=$(run -y sign-in --station-id NEW-STATION); echo "$out"
    check "renamed with --station-id" 'grep -q "^station-id = \"NEW-STATION\"" $TOML'
    ;;
  port-taken)
    python3 -m http.server 8080 >/dev/null 2>&1 & sleep 1
    out=$(run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "dashboard moved to 8081" 'grep -q "^http = \"0.0.0.0:8081\"" $TOML'
    ;;
  failed)
    echo failed > /tmp/fake/svc.next; rm -f /tmp/fake/state.json
    printf 'usb_claim_interface error -6\nLIBUSB_ERROR_BUSY\n' > /tmp/fake/journal
    out=$(run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "failure reported" 'echo "$out" | grep -q "xng isn.t running"'
    check "busy hint" 'echo "$out" | grep -q "Another program has the SDR"'
    ;;
  status)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    printf 'INFO refresh_token="abc def" ok\n' > /tmp/fake/journal
    out=$(XNG_LATEST=v0.23.3 run status); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "version + newer" 'echo "$out" | grep -q "0.23.1 (native)" && echo "$out" | grep -q "0.23.3 is out"'
    check "token hidden" '! echo "$out" | grep -q "abc def"'
    check "claim hint" 'echo "$out" | grep -q "sign-in"'
    ;;
  update)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    out=$(run plan reconfigure --modes 0=ais:vdes,1=off); echo "$out"
    check "old version rejects shared modes in preview" 'echo "$out" | grep -q "requires xng 0.31.0"'
    fake_release 0.23.3
    out=$(XNG_LATEST=v0.23.3 run -y update); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "new binary" '[ "$(/usr/local/bin/xng --version)" = "xng 0.23.3" ]'
    ;;
  reconfigure)
    fake_release 0.43.2
    export XNG_LATEST=v0.43.2 XNG_SUMS=good
    uuid=9362aec0-fad4-4b3e-b14d-f8d56f93c45f
    out=$(run plan xng --station-id LAB --station-uuid "$uuid" --modes 0=ais:vdes,1=off --sign-in --report); echo "$out"
    check "plan does not install or sign in" 'echo "$out" | grep -qx "EXIT=0" && [ ! -e $TOML ] && [ ! -e /tmp/fakeapi/report.json ] && [ ! -e /etc/xng/atc.json ] && [ ! -e /usr/local/bin/xng ]'
    out=$(run -y xng --station-id LAB --station-uuid "$uuid" --modes 0=ais:vdes,1=off --transport quic); echo "$out"
    check "installed two modes on one SDR" 'echo "$out" | grep -qx "EXIT=0" && [ "$(grep -c "^sdr = .*serial=00000001" $TOML)" = 2 ]'
    echo 'gain = 17.0' >> "$TOML"
    chmod 600 "$TOML"
    cp "$TOML" /tmp/prior
    out=$(run -y reconfigure --modes 1=acars@131.55+131.725 --station-id RENAMED); echo "$out"
    check "configuration saved" 'echo "$out" | grep -qx "EXIT=0" && cmp /tmp/prior /opt/airframes/config/station.toml.previous'
    check "private permissions kept" '[ "$(stat -c %a $TOML)" = 600 ]'
    check "settings retained across rename" 'grep -q "$uuid" $TOML && grep -q RENAMED $TOML && grep -q quic-only $TOML && grep -q "gain = 17.0" $TOML && [ "$(grep -c "^sdr =" $TOML)" = 3 ]'
    out=$(run detect)
    check "recovered choices" 'echo "$out" | grep -qx "modes=00000001=ais:vdes,00000002=acars@131.55+131.725"'
    ;;
  update-fails)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    fake_release 0.23.3 broken
    out=$(XNG_LATEST=v0.23.3 DOCKER_FAILS=1 run -y update); echo "$out"
    check "exit 1" 'echo "$out" | grep -q "^EXIT=1"'
    check "old binary kept" '[ "$(/usr/local/bin/xng --version)" = "xng 0.23.1" ]'
    check "unit kept" '[ -f /etc/systemd/system/xng-station.service ]'
    check "old xng was never stopped" '! grep -q "^stop xng-station" /tmp/fake/systemctl.log && grep -qx active /tmp/fake/svc'
    ;;
  auto-update)
    out=$(run -y xng --no-sign-in --auto-update --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "timer written" 'grep -q "OnCalendar=weekly" /etc/systemd/system/airframes-xng-update.timer'
    check "timer enabled" '[ -f /tmp/fake/enabled-airframes-xng-update.timer ]'
    check "config dir kept" 'grep -q "^Environment=\"XNG_CONFIG_DIR=/etc/xng\"" /etc/systemd/system/airframes-xng-update.service'
    out=$(run auto-update off); echo "$out"
    check "timer removed" '[ ! -e /etc/systemd/system/airframes-xng-update.timer ]'
    ;;
  uninstall)
    run -y xng --no-sign-in --auto-update --modes 00000001=acars,00000002=vdl2 >/dev/null
    out=$(run -y uninstall); echo "$out"
    check "unit removed" '[ ! -e /etc/systemd/system/xng-station.service ]'
    check "binary removed" '[ ! -e /usr/local/bin/xng ]'
    check "timer removed" '[ ! -e /etc/systemd/system/airframes-xng-update.timer ]'
    check "config kept" '[ -f $TOML ]'
    ;;
  checksum)
    out=$(XNG_SUMS=good run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "tarball checked" 'echo "$out" | grep -q "Checked xng-v0.23.1-.*(SHA-256)"'
    check "native install" '[ "$(/usr/local/bin/xng --version)" = "xng 0.23.1" ]'
    ;;
  checksum-bad)
    out=$(XNG_SUMS=bad run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "mismatch reported" 'echo "$out" | grep -q "doesn.t match the release.s SHA256SUMS"'
    check "not installed" '[ ! -e /usr/local/bin/xng ]'
    ;;
  feed-check)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    id=$(sed -n 's/^station-id *= *"\(.*\)"/\1/p' $TOML)
    echo "{\"$id-ACARS\": 30, \"$id-VDL2\": 18000}" > /tmp/fake/stations.json
    out=$(run status); echo "$out"
    check "acars heard" 'echo "$out" | grep -q "$id-ACARS: last heard [0-9]* s ago$"'
    check "vdl2 quiet" 'echo "$out" | grep -q "$id-VDL2: last heard 5 h ago  <- nothing for a while"'
    rm /tmp/fake/stations.json
    out=$(run status); echo "$out"
    check "not seen yet" 'echo "$out" | grep -q "$id-ACARS: not seen yet"'
    ;;
  preflight)
    out=$(FAKE_DATE_OFFSET=900 run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "clock warning" 'echo "$out" | grep -q "clock is off by 15 minutes"'
    out=$(run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "no warning when right" '! echo "$out" | grep -q "clock is off"'
    ;;
  fix-healthy)
    run -y xng --no-sign-in --auto-update --modes 00000001=acars,00000002=vdl2 >/dev/null
    out=$(run fix); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "nothing to fix" 'echo "$out" | grep -q "Nothing to fix"'
    check "no restart" '! echo "$out" | grep -q "Restart xng"'
    ;;
  fix-service)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    echo failed > /tmp/fake/svc; : > /tmp/fake/systemctl.log
    printf 'LIBUSB_ERROR_BUSY\n' > /tmp/fake/journal
    out=$(run -y fix); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "problem explained" 'echo "$out" | grep -q "xng isn.t running (failed)"'
    check "reset-failed" 'grep -q "reset-failed xng-station" /tmp/fake/systemctl.log'
    check "restarted" 'grep -q "restart xng-station" /tmp/fake/systemctl.log'
    check "running again" 'echo "$out" | grep -q "xng is running"'
    check "summary" 'echo "$out" | grep -q "Fixed 1 of 1 problem."'
    ;;
  fix-ask)
    # No -y and no terminal: list the fixes, change nothing, exit 1
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    echo failed > /tmp/fake/svc; rm -f /etc/udev/rules.d/60-airframes-sdr.rules; : > /tmp/fake/systemctl.log
    out=$(run fix); echo "$out"
    check "exit 1" 'echo "$out" | grep -q "^EXIT=1"'
    check "says how to apply" 'echo "$out" | grep -q "Run with -y to apply"'
    check "rule not written" '[ ! -e /etc/udev/rules.d/60-airframes-sdr.rules ]'
    check "not restarted" '! grep -q "restart xng-station" /tmp/fake/systemctl.log'
    check "two left" 'echo "$out" | grep -q "2 of 2 problems left"'
    ;;
  fix-drivers)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    rm -f /etc/udev/rules.d/60-airframes-sdr.rules /etc/modprobe.d/airframes-rtlsdr.conf; : > /tmp/fake/systemctl.log
    out=$(run -y fix); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "udev rule back" 'grep -q 0bda /etc/udev/rules.d/60-airframes-sdr.rules'
    check "dvb blocked" 'grep -q "blacklist dvb_usb_rtl28xxu" /etc/modprobe.d/airframes-rtlsdr.conf'
    check "xng restarted" 'grep -q "restart xng-station" /tmp/fake/systemctl.log'
    ;;
  fix-serial)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    echo 00001090 > /tmp/usb/1-1.2/serial
    out=$(run -y fix); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "explained" 'echo "$out" | grep -q "serial 00000002, which isn.t plugged in"'
    check "new serial" 'grep -q "serial=00001090" $TOML && ! grep -q "serial=00000002" $TOML'
    check "other job kept" 'grep -q "serial=00000001" $TOML'
    check "backup kept" 'grep -q "serial=00000002" $TOML.bak'
    # Two SDRs could take the job: don't guess
    run -y xng --no-sign-in --modes 00000001=acars,00001090=vdl2 >/dev/null
    echo 00000007 > /tmp/usb/1-1.2/serial
    d=/tmp/usb/1-1.3; mkdir -p $d; echo 0bda > $d/idVendor; echo 2838 > $d/idProduct; echo 00000008 > $d/serial
    out=$(run -y fix); echo "$out"
    check "ambiguous: exit 1" 'echo "$out" | grep -q "^EXIT=1"'
    check "ambiguous: asks to rerun" 'echo "$out" | grep -q "pick which SDR does what"'
    check "ambiguous: unchanged" 'grep -q "serial=00001090" $TOML'
    ;;
  fix-clock)
    run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2 >/dev/null
    touch /tmp/fake/ntp-off
    out=$(run -y fix); echo "$out"
    check "ntp off found" 'echo "$out" | grep -q "Network time sync is off"'
    check "ntp turned on" 'grep -q "set-ntp true" /tmp/fake/timedatectl.log && [ ! -e /tmp/fake/ntp-off ]'
    : > /tmp/fake/timedatectl.log
    out=$(FAKE_DATE_OFFSET=900 run -y fix); echo "$out"
    check "skew found" 'echo "$out" | grep -q "clock is off by 15 minutes"'
    check "time sync on" 'grep -q "set-ntp true" /tmp/fake/timedatectl.log'
    ;;
  fix-auto-update)
    run -y xng --no-sign-in --auto-update --modes 00000001=acars,00000002=vdl2 >/dev/null
    rm -f /tmp/fake/enabled-airframes-xng-update.timer /etc/systemd/system/airframes-xng-update.service
    out=$(run -y fix); echo "$out"
    check "explained" 'echo "$out" | grep -q "weekly xng update is broken: one of its two systemd units is missing"'
    check "service back" 'grep -q "install.airframes.sh/installer" /etc/systemd/system/airframes-xng-update.service'
    check "timer enabled" '[ -f /tmp/fake/enabled-airframes-xng-update.timer ]'
    touch /tmp/fake/failed-airframes-xng-update.service
    out=$(run -y fix); echo "$out"
    check "failed run found" 'echo "$out" | grep -q "its last run failed"'
    check "failed state cleared" '[ ! -e /tmp/fake/failed-airframes-xng-update.service ]'
    ;;
  fix-none)
    out=$(run fix); echo "$out"
    check "exit 1" 'echo "$out" | grep -q "^EXIT=1"'
    check "no station" 'echo "$out" | grep -q "No xng station here yet"'
    ;;
  migration-failure)
    old_unit airframes-acarsdec "acarsdec -v -o 4 -g 42 -i KE-KSEA-ACARS1 -j feed.airframes.io:5550 -r 1 131.550 131.725 130.025"
    echo failed > /tmp/fake/svc.next; rm -f /tmp/fake/state.json
    out=$(run --non-interactive --json xng --no-sign-in --no-report); echo "$out"
    check "unhealthy activation exits with 4" 'echo "$out" | grep -qx "EXIT=4" && echo "$out" | grep -q "unhealthy"'
    check "stopped classic decoder was restored" 'grep -q "^disable --now airframes-acarsdec" /tmp/fake/systemctl.log && [ -e /tmp/fake/enabled-airframes-acarsdec ] && [ -e /tmp/fake/active-airframes-acarsdec ]'
    check "aborted migration leaves no stale state" '[ ! -e "$OLDF" ] && [ ! -e "$TOML" ]'
    ;;
  migrate-systemd)
    # The old installer's units: acarsdec on RTL-SDR 1 (by index), dumpvdl2 by serial
    old_unit airframes-acarsdec "acarsdec -v -o 4 -g 42 -i KE-KSEA-ACARS1 -j feed.airframes.io:5550 -r 1 131.550 131.725 130.025"
    old_unit airframes-dumpvdl2 "dumpvdl2 --rtlsdr 00000001 --station-id KE-KSEA-VDL2 --output decoded:json:udp:address=feed.airframes.io,port=5552 136650000 136975000"
    out=$(run -y xng --no-sign-in); echo "$out"; cat $TOML
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "found both" 'echo "$out" | grep -q "acarsdec (systemd airframes-acarsdec), running" && echo "$out" | grep -q "dumpvdl2 (systemd airframes-dumpvdl2), running"'
    check "station ID kept" 'grep -q "^station-id = \"KE-KSEA\"" $TOML'
    sess() { awk -v s="serial=$1" '/^\[\[session\]\]/{p=0} index($0,s){p=1} p' $TOML; }
    check "acars on its SDR" 'sess 00000002 | grep -q "mode = \"acars\""'
    check "acars gain" 'sess 00000002 | grep -q "^gain = 42.0"'
    check "acars channels" 'sess 00000002 | grep -q "^channels = \[\"130.025\", \"131.550\", \"131.725\"\]"'
    check "acars name kept" 'sess 00000002 | grep -q "^airframes-station-id = \"KE-KSEA-ACARS1\""'
    check "vdl2 on its SDR" 'sess 00000001 | grep -q "mode = \"vdl2\""'
    check "vdl2 channels" 'sess 00000001 | grep -q "^channels = \[\"136.650\", \"136.975\"\]"'
    check "vdl2 needs no override" '! sess 00000001 | grep -q airframes-station-id'
    check "units stopped" '[ ! -e /tmp/fake/enabled-airframes-acarsdec ] && [ ! -e /tmp/fake/active-airframes-dumpvdl2 ]'
    check "units kept" '[ -f /etc/systemd/system/airframes-acarsdec.service ] && [ -f /etc/systemd/system/airframes-dumpvdl2.service ]'
    check "recorded" 'grep -q "^systemd	airframes-acarsdec	yes	yes" $OLDF && grep -q "^systemd	airframes-dumpvdl2	yes	yes" $OLDF'
    check "way back shown" 'echo "$out" | grep -q "Switch back: .*restore-decoders"'
    check "names in summary" 'echo "$out" | grep -q "keep their names: KE-KSEA-VDL2, KE-KSEA-ACARS1"'
    echo '{"KE-KSEA-ACARS1": 30}' > /tmp/fake/stations.json
    out=$(run status); echo "$out"
    check "status checks the kept name" 'echo "$out" | grep -q "KE-KSEA-ACARS1: last heard [0-9]* s ago$" && echo "$out" | grep -q "KE-KSEA-VDL2: not seen yet"'
    out=$(run -y restore-decoders); echo "$out"
    check "restore exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "xng stopped" 'grep -q "disable --now xng-station" /tmp/fake/systemctl.log'
    check "units back" '[ -e /tmp/fake/enabled-airframes-acarsdec ] && [ -e /tmp/fake/active-airframes-acarsdec ] && [ -e /tmp/fake/active-airframes-dumpvdl2 ]'
    check "xng kept" '[ -x /usr/local/bin/xng ] && [ -f $TOML ]'
    check "record archived" '[ ! -e $OLDF ] && ls /opt/airframes/config/old-decoders.restored-*.tsv >/dev/null'
    ;;
  migrate-docker)
    old_container airframes-dumpvdl2 ghcr.io/sdr-enthusiasts/docker-dumpvdl2:latest unless-stopped \
      '["FEED_ID=XX-TEST-VDL2", "SERIAL=00000002", "FREQUENCIES=136650000;136975000", "GAIN=40"]' null
    old_container ais-catcher ghcr.io/jvde-github/ais-catcher:edge always '[]' \
      '["-d", "00000001", "-gr", "TUNER", "38.6", "-H", "https://ais.airframes.io/intake", "ID", "XX-TEST-AIS", "INTERVAL", "10"]'
    out=$(run -y xng --no-sign-in); echo "$out"; cat $TOML
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "station ID kept" 'grep -q "^station-id = \"XX-TEST\"" $TOML'
    sess() { awk -v s="serial=$1" '/^\[\[session\]\]/{p=0} index($0,s){p=1} p' $TOML; }
    check "vdl2 on its SDR" 'sess 00000002 | grep -q "mode = \"vdl2\"" && sess 00000002 | grep -q "^gain = 40.0"'
    check "ais on its SDR" 'sess 00000001 | grep -q "mode = \"ais\"" && sess 00000001 | grep -q "^gain = 38.6"'
    check "no overrides" '! grep -q airframes-station-id $TOML'
    check "containers stopped" 'grep -q "^stop airframes-dumpvdl2" /tmp/fake/docker.log && grep -q "^stop ais-catcher" /tmp/fake/docker.log'
    check "no restart at boot" 'grep -q "^update --restart=no ais-catcher" /tmp/fake/docker.log'
    check "containers kept" '! grep -q "^rm" /tmp/fake/docker.log && [ -f /tmp/fake/docker/ais-catcher.json ]'
    check "recorded" 'grep -q "^docker	ais-catcher		yes	always" $OLDF'
    out=$(run -y restore-decoders); echo "$out"
    check "policy back" 'grep -q "^update --restart=always ais-catcher" /tmp/fake/docker.log && grep -q "^update --restart=unless-stopped airframes-dumpvdl2" /tmp/fake/docker.log'
    check "started" 'grep -q "^start ais-catcher" /tmp/fake/docker.log && grep -q "^start airframes-dumpvdl2" /tmp/fake/docker.log'
    ;;
  migrate-compose)
    # A compose file from the old installer that was never started, plus a
    # wrapper-script unit (EnvironmentFile) for dumpvdl2
    mkdir -p /opt/airframes/config/acarsdec /etc/default /usr/local/share/dumpvdl2
    cat > /opt/airframes/config/acarsdec/docker-compose.yml <<'Y'
version: '3.8'
services:
  acarsdec:
    image: ghcr.io/sdr-enthusiasts/docker-acarsdec:latest
    container_name: airframes-acarsdec
    restart: unless-stopped
    environment:
      FEED_ID: "ZZ-HOME-ACARS"
      FREQUENCIES: "130.025 130.450 131.125 131.550"
      OUTPUT_SERVER: "feed.airframes.io"
      SERIAL: "00000001"
Y
    printf 'SERIAL=00000002\nOPTIONS="--station-id ZZ-HOME-VDL2 --gain 39.6"\n' > /etc/default/dumpvdl2
    printf '#!/bin/sh\n# start dumpvdl2\nexec /usr/local/bin/dumpvdl2 --rtlsdr $SERIAL $OPTIONS 136725000 136975000\n' > /usr/local/share/dumpvdl2/start.sh
    chmod +x /usr/local/share/dumpvdl2/start.sh
    old_unit dumpvdl2 "/usr/local/share/dumpvdl2/start.sh"
    sed -i 's/^\[Service\]/[Service]\nEnvironmentFile=\/etc\/default\/dumpvdl2/' /etc/systemd/system/dumpvdl2.service
    out=$(run -y xng --no-sign-in); echo "$out"; cat $TOML
    sess() { awk -v s="serial=$1" '/^\[\[session\]\]/{p=0} index($0,s){p=1} p' $TOML; }
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "compose found" 'echo "$out" | grep -q "compose file .*acarsdec/docker-compose.yml"'
    check "acars from compose" 'sess 00000001 | grep -q "mode = \"acars\"" && sess 00000001 | grep -q "\"130.450\""'
    check "vdl2 from script" 'sess 00000002 | grep -q "mode = \"vdl2\"" && sess 00000002 | grep -q "^gain = 39.6" && sess 00000002 | grep -q "\"136.725\""'
    check "station ID kept" 'grep -q "^station-id = \"ZZ-HOME\"" $TOML'
    check "only the unit recorded" '[ "$(grep -vc "^#" $OLDF)" = 1 ] && grep -q "^systemd	dumpvdl2	" $OLDF'
    check "compose file kept" '[ -f /opt/airframes/config/acarsdec/docker-compose.yml ]'
    ;;
  keep-old)
    old_unit airframes-acarsdec "acarsdec -v -o 4 -g 42 -i KE-KSEA-ACARS1 -j feed.airframes.io:5550 -r 00000001 131.550 131.725"
    out=$(run -y xng --no-sign-in --keep-old-decoders); echo "$out"; cat $TOML
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "left running" '[ -e /tmp/fake/active-airframes-acarsdec ] && [ -e /tmp/fake/enabled-airframes-acarsdec ]'
    check "its SDR left alone" '! grep -q "serial=00000001" $TOML && grep -q "serial=00000002" $TOML'
    check "nothing recorded" '[ ! -e $OLDF ]'
    out=$(run restore-decoders); echo "$out"
    check "nothing to restore" 'echo "$out" | grep -q "nothing to restore" && echo "$out" | grep -q "^EXIT=0"'
    ;;
  report)
    out=$(run -y xng --no-sign-in --report --modes 00000001=acars,00000002=vdl2); echo "$out"
    R=/tmp/fakeapi/report.json; cat $R
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "report sent" '[ "$(wc -l < $R)" = 1 ]'
    check "success" 'grep -q "\"outcome\":\"success\"" $R && grep -q "\"failed_step\":\"\"" $R'
    check "versions" 'grep -q "\"installer_version\":\"5.0.0\"" $R && grep -q "\"xng_version\":\"0.23.1\"" $R'
    expected_arch=$(dpkg --print-architecture)
    case "$expected_arch" in armhf|armel) expected_arch=armv7 ;; i386) expected_arch=386 ;; esac
    check "system" 'grep -q "\"os\":\"linux\",\"distro\":\"debian\",\"arch\":\"$expected_arch\"" $R'
    check "sdrs and modes" 'grep -q "\"sdrs\":\[\"rtlsdr\",\"rtlsdr\"\],\"modes\":\[\"acars\",\"vdl2\"\]" $R'
    id=$(sed -n 's/^station-id *= *"\(.*\)"/\1/p' $TOML)
    check "no station id, serial or host" '! grep -q -e "$id" -e 00000001 -e "$(hostname)" $R'
    check "thanks shown" 'echo "$out" | grep -q "Report sent"'
    ;;
  report-off)
    out=$(run -y xng --no-sign-in --modes 00000001=acars,00000002=vdl2); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "-y sends nothing" '[ ! -e /tmp/fakeapi/report.json ] && ! grep -q /installer/report $REQ'
    out=$(run -y xng --no-sign-in --no-report --modes 00000001=acars); echo "$out"
    check "--no-report sends nothing" '! grep -q /installer/report $REQ'
    ;;
  report-failed)
    rm -f /tmp/fake/xng.tgz
    out=$(run -y xng --no-sign-in --report --xng-method native --modes 00000001=acars,00000002=vdl2); echo "$out"
    R=/tmp/fakeapi/report.json; cat $R
    check "exit 1" 'echo "$out" | grep -q "^EXIT=1"'
    check "failed at native install" 'grep -q "\"outcome\":\"failed\",\"failed_step\":\"xng-install-native\",\"exit_code\":1" $R'
    ;;
  report-not-running)
    echo failed > /tmp/fake/svc.next; rm -f /tmp/fake/state.json
    out=$(REPORT_STATUS=503 run -y xng --no-sign-in --report --modes 00000001=acars,00000002=vdl2); echo "$out"
    R=/tmp/fakeapi/report.json; cat $R
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "not running" 'grep -q "\"outcome\":\"not_running\"" $R'
    check "send failure is quiet" 'echo "$out" | grep -q "couldn.t be sent (HTTP 503)"'
    ;;
  report-ask)
    # On a terminal (answer.py answers the prompts): install, no auto-update, then the report
    tty_run() { AIRFRAMES_NO_TTY= python3 -I $T/answer.py 'Install the xng station=y' 'up to date automatically=n' "Send it\\?=$1" -- \
      bash $INSTALLER xng --no-sign-in --station-id TEST-1 --lat 38.68 --lon -120.99 --modes 00000001=acars,00000002=vdl2; echo "EXIT=$?"; }
    out=$(tty_run ''); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "asks with a preview" 'echo "$out" | grep -q "send Airframes this anonymous report" && echo "$out" | grep -q "Modes:.*acars vdl2"'
    check "default is no" 'echo "$out" | grep -q "Send it? \[y/N\]" && [ ! -e /tmp/fakeapi/report.json ]'
    out=$(tty_run y); echo "$out"
    check "yes sends it" '[ "$(wc -l < /tmp/fakeapi/report.json)" = 1 ] && ! grep -q TEST-1 /tmp/fakeapi/report.json'
    out=$(AIRFRAMES_NO_TTY= python3 -I $T/answer.py 'Install the xng station=n' -- bash $INSTALLER xng --no-sign-in --station-id TEST-1 --lat 38.68 --lon -120.99 --modes 00000001=acars); echo "$out"
    check "not asked after no to the install" 'echo "$out" | grep -q "Aborted" && ! echo "$out" | grep -q "anonymous report"'
    ;;
  apps)
    out=$(run -y --app-method docker acarshub tar1090 --lat 38.68 --lon -120.99 --set acarshub.DB_SAVE_DAYS=14); echo "$out"
    L=/tmp/fake/docker.log; E=/opt/airframes/config/apps
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "both started on the airframes network" 'grep -q "^run -d --name airframes-acarshub .*--network airframes " $L && grep -q "^run -d --name airframes-tar1090 " $L'
    check "ports published" 'grep "name airframes-acarshub" $L | grep -q -- "-p 8900:80/tcp" && grep "name airframes-acarshub" $L | grep -q -- "-p 5550:5550/udp"'
    check "no usb for apps without an SDR" '! grep "name airframes-tar1090" $L | grep -q /dev/bus/usb'
    check "env file 0600" '[ "$(stat -c %a $E/tar1090/env)" = 600 ]'
    check "position filled in" 'grep -qx "LAT=38.68" $E/tar1090/env && grep -qx "LONG=-120.99" $E/tar1090/env'
    check "--set applied" 'grep -qx "DB_SAVE_DAYS=14" $E/acarshub/env'
    check "manager-only settings dropped" '! grep -q "LOCAL_ACARSDEC\|AIRWAVES" $E/acarshub/env'
    check "beast source is this host" 'grep -qx "BEASTHOST=host.docker.internal" $E/tar1090/env'
    check "links shown" 'echo "$out" | grep -q "ACARS Hub is running: .*:8900" && echo "$out" | grep -q "tar1090: http://.*:8082"'
    check "no xng installed" '[ ! -e $TOML ]'
    out=$(run apps); echo "$out"
    check "apps lists them running" 'echo "$out" | grep -q "tar1090 .*running" && echo "$out" | grep -q "acarshub .*running" && echo "$out" | grep -q "satdump "'
    out=$(run status); echo "$out"
    check "status lists apps" 'echo "$out" | grep -q "tar1090: running"'
    out=$(run detect); echo "$out"
    check "detect reports apps, not as decoders" 'echo "$out" | grep -qx "app=tar1090|running|docker|yes" && ! echo "$out" | grep -q "^adsb=.*tar1090"'
    out=$(run -y uninstall tar1090); echo "$out"
    check "removed" 'echo "$out" | grep -q "tar1090 removed" && [ ! -e $E/tar1090 ] && [ ! -e /tmp/fake/docker/airframes-tar1090.json ]'
    check "the other app stays" '[ -e /tmp/fake/docker/airframes-acarshub.json ]'
    ;;
  web-export)
    # Fixture exported by the browser planner (HFDL, dedicated ADS-B, local
    # datalink viewers, optional Airplanes.Live and a registered UUID).
    fake_release 0.43.2
    export XNG_LATEST=v0.43.2 XNG_SUMS=good
    echo 'RTL-SDR Blog V4' > /tmp/usb/1-1.1/product
    out=$(run plan --config "$T/website-station.json" --non-interactive --json); echo "$out"
    check "browser export validates" 'echo "$out" | grep -qx "EXIT=0" && [ ! -e "$TOML" ] && echo "$out" | grep -q "\"local_datalink\":\"acars-router\""'
    out=$(run --config "$T/website-station.json" --non-interactive --json); echo "$out"
    check "browser plan applied" 'echo "$out" | grep -qx "EXIT=0" && [ -e "$TOML" ]'
    check "dashboard and gateway" 'grep -q "feed.airframes.io:5556" "$TOML" && grep -q "127.0.0.1:25556" "$TOML" && grep -q "127.0.0.1:5542" "$TOML"'
    check "Router to Hub" 'grep -q airframes-acarshub:5556 /opt/airframes/config/apps/acars-router/env'
    check "independent clients" '[ -f /opt/airframes/config/apps/hfdl-observer/profile ] && [ -f /opt/airframes/config/apps/airplanes-live/profile ]'
    out=$(run --non-interactive reconfigure xng --station-id ELSEWHERE --json); echo "$out"
    check "rename keeps both readers" 'echo "$out" | grep -qx "EXIT=0" && grep -q ELSEWHERE "$TOML" && grep -q "127.0.0.1:25556" "$TOML" && grep -q "127.0.0.1:5542" "$TOML"'
    ;;
  legacy-profile)
    # A 4.1.1 profile has a runCommand but lacks device and service.
    folder=/opt/airframes/config
    mkdir -p "$folder/dumpvdl2"
    file=$folder/dumpvdl2.json
    cat > "$file" <<'PROFILE'
{"decoder":"dumpvdl2","stationIdent":"ARCHIVE","feedHost":"feed.airframes.io","feedPort":5552,"frequencies":"136.65 136.975","region":"europe","sdrType":"rtlsdr","installMethod":"docker","runCommand":"dumpvdl2 --rtlsdr 0 $(touch /tmp/never-run)","installerVersion":"4.1.1"}
PROFILE
    cp "$file" /tmp/prior-profile
    out=$(run --non-interactive --json update dumpvdl2); echo "$out"
    check "missing receiver has an actionable next step" 'echo "$out" | grep -q "plan reconfigure dumpvdl2 --device SERIAL" && cmp "$file" /tmp/prior-profile'
    printf 'services:\n  dumpvdl2:\n    container_name: airframes-dumpvdl2\n    environment:\n      SERIAL: "00000002"\n' > "$folder/dumpvdl2/docker-compose.yml"
    out=$(run --non-interactive --json update dumpvdl2); echo "$out"
    check "v4 serial is recovered from managed Compose" 'echo "$out" | grep -qx EXIT=0 && grep -q "\"device\": \"00000002\"" "$file"'
    check "no automatic start or evaluation" '[ ! -e /tmp/never-run ] && ! grep -q "compose up" /tmp/fake/docker.log && grep -q "\"service\": \"no\"" "$file"'
    out=$(run plan reconfigure dumpvdl2 --device 00000001 --service --json); echo "$out"
    check "plan explicitly starts and reassigns decoder" 'echo "$out" | grep -q "\"service\":true" && echo "$out" | grep -q "\"device\":\"00000001\"" && ! grep -q "compose up" /tmp/fake/docker.log'
    out=$(run --non-interactive reconfigure dumpvdl2 --device 00000001 --service --json); echo "$out"
    check "explicit service choice persists" 'echo "$out" | grep -qx EXIT=0 && grep -q "compose up" /tmp/fake/docker.log && grep -q "\"service\": \"yes\"" "$file" && grep -q "\"device\": \"00000001\"" "$file"'
    ;;
  policy-preview)
    fake_release 0.43.2
    export XNG_LATEST=v0.43.2 XNG_SUMS=good
    out=$(run plan xng --modes 0=adsb,1=off --feeds airframes,airplanes-live --app-method docker --json); echo "$out"
    check "ADS-B goes only to partner" 'echo "$out" | grep -q "\"feeds\":\\[\"airplanes-live\"\\]" && echo "$out" | grep -q "\"airframes\":\"partner-only\""'
    out=$(run plan xng --modes 0=ais:vdes,1=off --transport ports --json); echo "$out"
    check "direct supports AIS and keeps VDES local" 'echo "$out" | grep -q "\"airframes\":\"direct\"" && echo "$out" | grep -q "\"airframes\":\"local\""'
    out=$(run plan xng --modes 0=ais:vdes,1=off --transport auto --json); echo "$out"
    check "gateway accepts VDES and direct fallback remains for AIS" 'echo "$out" | grep -q "\"airframes\":\"gateway-or-direct\"" && echo "$out" | grep -q "\"airframes\":\"gateway\""'
    out=$(run plan xng --modes 0=adsb,1=off --json); echo "$out"
    check "ADS-B alone claims no delivery" 'echo "$out" | grep -q "\"feeds\":\\[\\]" && echo "$out" | grep -q "\"requested_feeds\":\\[\"airframes\"\\]"'
    ;;
  tui-walkthrough)
    # Reproduce the two-radio recording. The final Enter saves the JSON
    # from the preview button. Never confirm an installation in this flow.
    mkdir -p /tmp/home
    echo VHF01 > /tmp/usb/1-1.1/serial
    echo 'RTL-SDR Blog V4' > /tmp/usb/1-1.1/product
    mv /tmp/usb/1-1.2 /tmp/usb/2-1
    echo 03eb > /tmp/usb/2-1/idVendor
    echo 800c > /tmp/usb/2-1/idProduct
    echo HF02 > /tmp/usb/2-1/serial
    config=/tmp/home/airframes-station.json
    HOME=/tmp/home AIRFRAMES_NO_TTY= TERM=xterm-256color python3 -I "$T/tui_drive.py" \
      'Choose what to set up' space tab tab tab space down down space enter \
      '' down right down type:SAC-RX enter pgdn enter \
      '' tab delete type:135.55,135.725 enter down tab delete type:136.975 enter \
      enter down end up e 'Export for' enter '' q -- "$TUI" --no-intro >/tmp/tui-log
    rc=$?
    check 'walkthrough saves a private plan' '[ "$rc" = 0 ] && [ "$(stat -c %a "$config")" = 600 ]'
    if [ ! -f "$config" ]; then tail -c 500 /tmp/tui-log; exit 1; fi
    "$TUI" plan --config "$config" --json >/tmp/walkthrough || { cat /tmp/walkthrough; exit 1; }
    python3 - <<'PY' || exit 1
import json
result = json.load(open("/tmp/walkthrough"))
plan = result["data"]
assert result["ok"] and not plan["applied"] and not plan["stop"]
assert plan["station"]["ident"] == "SAC-RX" and plan["station"]["transport"] == "auto"
assert {r["serial"]: r["assignment"] for r in plan["radios"]} == {
    "VHF01": "acars@135.55+135.725:vdl2@136.975", "HF02": "hfdl"}
print("ASSERT ok   walkthrough CLI replay preserves both radios and all three channels")
assert {c["id"] for c in plan["clients"]} == {"xng", "acarshub", "hfdl-observer"}
assert plan["local_datalink"] == "acarshub" and plan["observer_source"] == "passive"
assert plan["feeds"] == ["airframes"]
print("ASSERT ok   walkthrough keeps local viewers and Airframes")
PY
    check 'walkthrough leaves services alone' '[ ! -e "$TOML" ] && [ ! -e /usr/local/bin/xng ]'
    ;;
  tui-export)
    mkdir -p /tmp/home
    out=$(HOME=/tmp/home AIRFRAMES_NO_TTY= TERM=xterm-256color python3 -I $T/tui_drive.py \
      'Choose what to set up' enter 'Sign in to Airframes' right 'Not now' end 'Install now' e 'Export for' enter '' q -- "$TUI" --no-intro; printf "\nEXIT=%s\n" "$?")
    echo "$out" | tail -8
    config=/tmp/home/airframes-station.json
    check "review exported privately" '[ "$(stat -c %a "$config")" = 600 ] && echo "$out" | grep -qx EXIT=0'
    check "no consent stored, no changes" '[ ! -e "$TOML" ] && ! grep -Eq "\"(-y|--yes|--non-interactive|--sign-in)\"" "$config" && grep -q -- "--no-sign-in" "$config"'
    check "pins both SDRs and preserves older decoders" 'grep -q -- "--keep-old-decoders" "$config" && grep -q "00000001=acars" "$config" && grep -q "00000002=vdl2" "$config"'
    check "SSH receipt shows preview command" 'echo "$out" | grep -Fq "./installer plan --config"'
    out=$(run plan --config "$config" --json); echo "$out"
    check "export plans in the normal CLI" 'echo "$out" | grep -qx EXIT=0 && echo "$out" | grep -q "\"applied\":false" && [ ! -e "$TOML" ]'
    ;;
  binary-cli)
    [ -x "$TUI" ] || { echo "ASSERT FAIL the TUI binary is built ($TUI)"; exit 0; }
    "$TUI" --help --json >/tmp/manifest
    bash "$INSTALLER" schema --json > /tmp/shell-schema
    check "standalone binary exposes the same CLI" 'cmp /tmp/manifest /tmp/shell-schema && grep -q "hfdl-observer" /tmp/manifest'
    echo '["tar1090","--app-method=docker","--set","tar1090.TZ=Europe/Paris"]' >/tmp/argv
    "$TUI" plan --config - --json </tmp/argv > /tmp/result 2>/tmp/err
    rc=$?
    bash "$INSTALLER" plan --config /tmp/argv --json >/tmp/shell-plan
    check "binary and shell plans match" '[ "$rc" = 0 ] && [ ! -s /tmp/err ] && cmp /tmp/result /tmp/shell-plan && grep -q tar1090 /tmp/result'
    "$TUI" --config - --json </tmp/argv > /tmp/result 2>/tmp/err
    rc=$?
    check "binary propagates consent error" '[ "$rc" = 3 ] && [ ! -s /tmp/err ] && grep -q input_required /tmp/result'
    "$TUI" --non-interactive --config - --json </tmp/argv > /tmp/result 2>/tmp/err
    rc=$?
    check "binary applies stdin config" '[ "$rc" = 0 ] && [ ! -s /tmp/err ] && grep -qx TZ=Europe/Paris /opt/airframes/config/apps/tar1090/env'
    check "no extracted script left behind" '! compgen -G "/tmp/airframes-tui-*"'
    ;;
  automation)
    fake_release 0.43.2
    export XNG_LATEST=v0.43.2 XNG_SUMS=good
    cat > /tmp/args.json <<'ARGS'
["xng","--station-id","ROOF","--station-uuid","9362aec0-fad4-4b3e-b14d-f8d56f93c45f","--modes","0=ais:vdes,1=off","--auto-update","--transport=quic","--feeds","airframes"]
ARGS
    # Real stdout, stderr and exit codes. No helper that folds the streams.
    json_call() {
      bash "$INSTALLER" --json "$@" > /tmp/result 2>/tmp/errors
      rc=$?
      cat /tmp/result
      [ ! -s /tmp/errors ] || { echo "ASSERT FAIL stderr"; cat /tmp/errors; }
      python3 -c 'import json,sys; r=json.load(open("/tmp/result")); assert r["exit_code"]==int(sys.argv[1]) and r["ok"]==(r["exit_code"]==0)' "$rc" || echo "ASSERT FAIL response status"
    }
    json_call plan --config - < /tmp/args.json
    check "profiled preview" '[ "$rc" = 0 ] && [ ! -e $TOML ] && grep -q "\"mode\":\"vdes\"" /tmp/result && grep -q "\"applied\":false" /tmp/result'
    json_call --config /tmp/args.json
    check "consent required" '[ "$rc" = 3 ] && [ ! -e $TOML ]'
    json_call setup --config=/tmp/args.json --non-interactive
    check "explicit apply" '[ "$rc" = 0 ] && grep -q "\"health\":\"ok\"" /tmp/result && [ -e $TOML ]'
    check "timer enabled" '[ -f /etc/systemd/system/airframes-xng-update.timer ]'
    cp "$TOML" /tmp/keep
    json_call --non-interactive uninstall dumpvdl2 --purge
    check "wrong target cannot purge xng" '[ "$rc" = 2 ] && cmp "$TOML" /tmp/keep'
    json_call status
    check "gateway differs from preference" '[ "$rc" = 0 ] && grep -q "\"transport\":\"tls\"" /tmp/result && grep -q "\"transport\":\"quic\"" /tmp/result'
    json_call --non-interactive reconfigure xng --no-auto-update --station-id NEW-NAME
    check "explicitly disables timer" '[ "$rc" = 0 ] && [ ! -e /etc/systemd/system/airframes-xng-update.timer ] && grep -q NEW-NAME "$TOML"'
    json_call --non-interactive update xng
    check "already current" '[ "$rc" = 0 ] && grep -q "0.43.2" /tmp/result'
    json_call --non-interactive tar1090 --app-method=docker --set=tar1090.TZ=Europe/Paris
    check "env-only setting applied" '[ "$rc" = 0 ] && grep -qx TZ=Europe/Paris /opt/airframes/config/apps/tar1090/env'
    json_call --non-interactive update tar1090
    check "provider profile remains reusable" '[ "$rc" = 0 ] && grep -qx TZ=Europe/Paris /opt/airframes/config/apps/tar1090/env'
    json_call --non-interactive reconfigure xng tar1090
    check "mixed edit cannot clear saved options" '[ "$rc" = 2 ] && grep -qx TZ=Europe/Paris /opt/airframes/config/apps/tar1090/env'
    ;;
  classic-upgrade)
    out=$(run -y dumpvdl2 --method docker --device 00000002 --station-id 'West "Gate"' --freq '136.65 136.975' --no-service); echo "$out"
    profile=/opt/airframes/config/dumpvdl2.json
    yml=/opt/airframes/config/dumpvdl2/docker-compose.yml
    check "manual setup" 'echo "$out" | grep -qx "EXIT=0" && [ -f "$profile" ] && [ -f "$yml" ]'
    cp "$yml" /tmp/old-compose
    out=$(run detect)
    check "saved profile discovered" 'echo "$out" | grep -qx "app_profile=dumpvdl2"'
    out=$(run -y update dumpvdl2); echo "$out"
    check "reapplies settings" 'echo "$out" | grep -qx "EXIT=0" && cmp /tmp/old-compose "$yml"'
    check "manual stays manual" '! grep -q "compose up" /tmp/fake/docker.log'
    check "serial and frequencies preserved" 'grep -q 00000002 "$yml" && grep -q "136650000 136975000" "$yml"'
    out=$(run -y reconfigure dumpvdl2 --freq 136.975); echo "$out"
    check "edits frequency" 'echo "$out" | grep -qx "EXIT=0" && grep -q 136975000 "$yml" && ! grep -q 136650000 "$yml"'
    ;;
  app-upgrade)
    E=/opt/airframes/config/apps/ais-catcher
    out=$(run -y --app-method docker ais-catcher --feeds aishub --set ais-catcher.AISHUB=receiver.example:10110); echo "$out"
    check "saved privately" 'echo "$out" | grep -qx "EXIT=0" && [ "$(stat -c %a "$E/profile")" = 600 ]'
    cp "$E/profile" /tmp/saved-profile
    out=$(run -y update ais-catcher); echo "$out"
    check "updated with existing routes" 'echo "$out" | grep -qx "EXIT=0" && grep "run -d --name airframes-ais-catcher " /tmp/fake/docker.log | tail -1 | grep -q -- "-u receiver.example 10110$"'
    out=$(DOCKER_RUN_STOPS=1 run -y reconfigure ais-catcher --feeds none); echo "$out"
    check "restored existing container on failure" 'echo "$out" | grep -qx "EXIT=1" && grep -qx "start airframes-ais-catcher" /tmp/fake/docker.log && cmp "$E/profile" /tmp/saved-profile'
    out=$(run -y reconfigure ais-catcher --feeds none); echo "$out"
    check "explicit removal" 'echo "$out" | grep -qx "EXIT=0" && ! grep -q receiver.example "$E/profile"'
    ;;
  apps-sdr)
    # The app gets the last SDR, xng leaves both app radios alone.
    add_rtl 3
    out=$(run -y --app-method docker xng --no-sign-in ais-catcher rtl-433 --set rtl-433.RTL_433_SERIAL=00000001); echo "$out"
    L=/tmp/fake/docker.log
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "rtl_433 on the named SDR" 'grep "name airframes-rtl-433" $L | grep -q -- "-d :00000001 -F json$"'
    check "AIS-Catcher on the other" 'grep "name airframes-ais-catcher" $L | grep -q -- "-d 00000003 -N 8100$"'
    check "usb passed through" 'grep "name airframes-ais-catcher" $L | grep -q -- "-v /dev/bus/usb:/dev/bus/usb --device-cgroup-rule c 189:\* rwm"'
    check "xng uses only the spare" '[ "$(grep -c "^\[\[session\]\]" $TOML)" = 1 ] && grep -q "serial=00000002" $TOML'
    check "plan says who has them" 'echo "$out" | grep -q "RTL-SDR 00000003: used by AIS-Catcher"'
    ;;
  apps-sonde)
    # radiosonde_auto_rx in Docker: a settings file, the host's network, and
    # Airframes fed over MQTT (the build that has it) plus the UDP summary
    C=/etc/radiosonde_auto_rx/station.cfg; L=/tmp/fake/docker.log; E=/opt/airframes/config/apps
    last() { grep "name airframes-radiosonde-auto-rx" $L | tail -1; }
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.LAT=38.68 --set radiosonde-auto-rx.LONG=-120.99 --set radiosonde-auto-rx.ALT=400ft --set radiosonde-auto-rx.SONDE_CALLSIGN=XX-KSEA-SONDE); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "altitude in plain metres" 'grep -qx "station_alt = 121.9" $C'
    check "the MQTT build, on the host network" 'last | grep -- "--network host" | grep -q "ghcr.io/projecthorus/radiosonde_auto_rx:testing$"'
    check "settings and logs mounted" 'last | grep -- "-v $C:/opt/auto_rx/station.cfg:ro" | grep -q -- "-v $E/radiosonde-auto-rx/log:/opt/auto_rx/log"'
    check "settings written, private" 'grep -qx "device_idx = 00000001" $C && grep -qx "station_lat = 38.68" $C && grep -qx "uploader_callsign = XX-KSEA-SONDE" $C && [ "$(stat -c %a $C)" = 600 ]'
    check "Airframes over MQTT, anonymous, TLS" 'grep -qx "mqtt_enabled = True" $C && grep -qx "mqtt_hostname = mqtt.airframes.io" $C && grep -qx "mqtt_port = 8883" $C && grep -qx "mqtt_use_ssl = True" $C && grep -qx "mqtt_topic_prefix = ingest/sonde/XX-KSEA-SONDE/" $C && grep -qx "mqtt_username = none" $C'
    check "and the UDP summary" 'grep -qx "payload_summary_host = feed.airframes.io" $C && grep -qx "payload_summary_port = 5573" $C'
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.SONDE_CALLSIGN=XX-KSEA-SONDE --set radiosonde-auto-rx.AIRFRAMES_API_KEY=key123); echo "$out"
    check "an API key signs in" 'grep -qx "mqtt_username = key123" $C && grep -qx "mqtt_password = key123" $C'
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.SONDE_CALLSIGN=XX-KSEA-SONDE); echo "$out"
    check "the key is kept on the next run" 'grep -qx "mqtt_username = key123" $C && grep -qx "mqtt_hostname = mqtt.airframes.io" $C'
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.MQTT_HOST=broker.lan --set radiosonde-auto-rx.MQTT_USER=feed --set radiosonde-auto-rx.MQTT_PASSWORD=pw); echo "$out"
    check "a broker of your own takes the MQTT place" 'grep -qx "mqtt_hostname = broker.lan" $C && grep -qx "mqtt_port = 1883" $C && grep -qx "mqtt_username = feed" $C && grep -qx "mqtt_password = pw" $C && grep -qx "payload_summary_host = feed.airframes.io" $C'
    out=$(run -y --app-method docker radiosonde-auto-rx); echo "$out"
    check "and is kept on the next run" 'grep -qx "mqtt_hostname = broker.lan" $C && grep -qx "mqtt_password = pw" $C && last | grep -q "radiosonde_auto_rx:testing$"'
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.MQTT_HOST=off); echo "$out"
    check "MQTT_HOST=off: the release, UDP only" '! grep -q "^mqtt_" $C && last | grep -q "radiosonde_auto_rx:v1.9.0$" && grep -qx "payload_summary_host = feed.airframes.io" $C'
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.AIRFRAMES=false --set radiosonde-auto-rx.MQTT_HOST=off); echo "$out"
    check "Airframes off" 'grep -qx "payload_summary_host = <broadcast>" $C && grep -qx "payload_summary_port = 55673" $C && ! grep -q airframes.io $C'
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.MQTT_HOST=broker.lan); echo "$out"
    sed -i 1d $C; echo "# mine" >> $C
    out=$(run -y --app-method docker radiosonde-auto-rx --set radiosonde-auto-rx.MQTT_HOST=off); echo "$out"
    check "hand-written settings kept, with the build they need" 'echo "$out" | grep -q "Kept the settings already in" && grep -qx "# mine" $C && grep -qx "mqtt_hostname = broker.lan" $C && last | grep -q "radiosonde_auto_rx:testing$"'
    out=$(run -y uninstall radiosonde-auto-rx); echo "$out"
    check "removed, own settings left" 'echo "$out" | grep -q "radiosonde_auto_rx removed" && [ ! -e $E/radiosonde-auto-rx ] && [ -e $C ]'
    ;;
  apps-clash)
    # Two apps can't be given the same SDR, and a named SDR isn't handed out twice
    out=$(run -y --app-method docker ais-catcher rtl-433 --set ais-catcher.AIS_SERIAL=00000001 --set rtl-433.RTL_433_SERIAL=00000001); echo "$out"
    check "same SDR for two apps refused" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "were both given the SDR 00000001" && ! grep -q "^run " /tmp/fake/docker.log 2>/dev/null'
    out=$(run -y --app-method docker ais-catcher rtl-433 --set rtl-433.RTL_433_SERIAL=00000002); echo "$out"
    check "the named SDR is kept for its app" 'echo "$out" | grep -q "^EXIT=0" && grep "name airframes-ais-catcher" /tmp/fake/docker.log | grep -q -- "-d 00000001 -N 8100$" && grep "name airframes-rtl-433" /tmp/fake/docker.log | grep -q -- "-d :00000002 -F json$"'
    out=$(run -y --app-method docker ultrafeeder); echo "$out"
    check "installed apps keep their radios" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "needs a free SDR" && ! grep -q "name airframes-ultrafeeder" /tmp/fake/docker.log'
    # xng's dashboard steps aside for an app that needs 8080
    add_rtl 3
    add_rtl 4
    out=$(run -y --app-method docker xng --no-sign-in ultrafeeder --lat 38.68 --lon -120.99); echo "$out"
    check "xng leaves 8080 to Ultrafeeder" 'echo "$out" | grep -q "^EXIT=0" && grep -q "8081" $TOML && grep -q "^run -d --name airframes-ultrafeeder .*-p 8080:80/tcp" /tmp/fake/docker.log'
    ;;
  apps-xng)
    # One SDR for the app, the other stays with xng
    out=$(run -y --app-method docker xng --no-sign-in dump978); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "dump978 on the last SDR" 'grep -qx "DUMP978_RTLSDR_DEVICE=00000002" /opt/airframes/config/apps/dump978/env'
    check "xng keeps the first" '[ "$(grep -c "^\[\[session\]\]" $TOML)" = 1 ] && grep -q "serial=00000001" $TOML'
    ;;
  apps-errors)
    out=$(run -y plane-watch); echo "$out"
    check "missing key stops it" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q -- "--set plane-watch.API_KEY=<value>"'
    check "nothing started" '! grep -q "^run " /tmp/fake/docker.log 2>/dev/null'
    out=$(run -y tar1090 --set tar1090.NOPE=1); echo "$out"
    check "unknown setting refused" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "no setting .NOPE."'
    out=$(DOCKER_RUN_STOPS=1 AIRFRAMES_APP_SETTLE=0 run -y --app-method docker tar1090); echo "$out"
    check "a container that exits is reported" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "started and then stopped" && echo "$out" | grep -q "tar1090: not installed"'
    out=$(DOCKER_PULL_FAILS=1 run -y --app-method docker tar1090); echo "$out"
    check "failed download is reported" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "Couldn.t download"'
    ;;
  apps-airplanes)
    # Airplanes.Live, an ADS-B partner: their feed client natively, Ultrafeeder
    # with no radio in Docker; MLAT only with an antenna position
    C=/etc/default/airplanes; L=/tmp/fake/docker.log; E=/opt/airframes/config/apps; U=/tmp/fake/upstream.log
    out=$(run -y airplanes-live --lat 38.68 --lon -120.99 --alt 120); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "their updater ran" 'grep -q "airplanes-live/feed/main/update.sh" $U'
    check "settings: source, position with a unit" 'grep -qx "INPUT=\"127.0.0.1:30005\"" $C && grep -qx "LATITUDE=\"38.68\"" $C && grep -qx "LONGITUDE=\"-120.99\"" $C && grep -qx "ALTITUDE=\"120m\"" $C'
    check "marked native, Docker untouched" '[ "$(cat $E/airplanes-live/method)" = native ] && ! grep -q "^run " $L 2>/dev/null'
    out=$(run -y airplanes-live --set airplanes-live.BEASTHOST=192.168.1.20 --set airplanes-live.ENABLE_MLAT=false); echo "$out"
    check "MLAT off: position 0, said so" 'grep -qx "LATITUDE=\"0\"" $C && grep -qx "INPUT=\"192.168.1.20:30005\"" $C && echo "$out" | grep -q "MLAT is off"'
    out=$(run -y uninstall airplanes-live); echo "$out"
    check "removed with its services and settings" 'echo "$out" | grep -q "Airplanes.Live Feeder removed" && grep -q "disable --now airplanes-feed" /tmp/fake/systemctl.log && grep -q "disable --now airplanes-mlat" /tmp/fake/systemctl.log && [ ! -e $C ]'
    # Settings somebody made themselves are kept
    printf 'INPUT="127.0.0.1:30005"\nUSER="mine"\n' > $C
    out=$(run -y airplanes-live --lat 38.68 --lon -120.99 --alt 120m); echo "$out"
    check "own settings kept" 'echo "$out" | grep -q "Keeping the Airplanes.Live settings" && grep -qx "USER=\"mine\"" $C'
    out=$(run -y uninstall airplanes-live); echo "$out"
    check "and survive removal" 'grep -qx "USER=\"mine\"" $C'
    # Docker: Ultrafeeder relaying the Beast stream, no radio, no ports
    last() { grep "name airframes-airplanes-live" $L | tail -1; }
    out=$(run -y --app-method docker airplanes-live --lat 38.68 --lon -120.99 --alt 400ft); echo "$out"
    check "docker exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "Ultrafeeder image, no radio, no ports" 'last | grep -q "docker-adsb-ultrafeeder" && ! last | grep -q -- "/dev/bus/usb\| -p "'
    check "feeds Beast and MLAT" 'grep -qx "ULTRAFEEDER_CONFIG=adsb,feed.airplanes.live,30004,beast_reduce_plus_out;mlat,feed.airplanes.live,31090,39003" $E/airplanes-live/env && grep -qx "ALT=400ft" $E/airplanes-live/env && grep -qx "BEASTHOST=host.docker.internal" $E/airplanes-live/env'
    id=$(grep ^UUID= $E/airplanes-live/env)
    out=$(run -y --app-method docker airplanes-live); echo "$out"
    check "feeder id made once and kept" 'grep -Eqx "UUID=[0-9a-f-]{36}" $E/airplanes-live/env && [ "$(grep ^UUID= $E/airplanes-live/env)" = "$id" ]'
    check "no position: Beast only" 'grep -qx "ULTRAFEEDER_CONFIG=adsb,feed.airplanes.live,30004,beast_reduce_plus_out" $E/airplanes-live/env'
    ;;
  apps-native)
    # Native is what -y means for the apps: services on this machine, no Docker
    add_rtl 3
    L=/tmp/fake/docker.log; E=/opt/airframes/config/apps; U=/tmp/fake/upstream.log
    out=$(run -y rtl-433 ais-catcher ultrafeeder --lat 38.68 --lon -120.99 --set rtl-433.RTL_433_SERIAL=00000001 --set ultrafeeder.READSB_RTLSDR_DEVICE=00000003); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "Docker never touched" '! grep -q "^run \|^pull " $L 2>/dev/null'
    check "rtl_433 service on the named SDR" 'grep -q "^ExecStart=.*rtl_433 -d :00000001 -F json$" /etc/systemd/system/airframes-rtl-433.service'
    check "service doesn.t run as root" 'grep -qx "DynamicUser=yes" /etc/systemd/system/airframes-rtl-433.service'
    check "AIS-Catcher from its own installer, on its own SDR" 'grep -q "aiscatcher-install --package" $U && grep -qx -- "-d 00000002" /etc/AIS-catcher/config.cmd && grep -qx -- "-N 8100" /etc/AIS-catcher/config.cmd'
    check "Ultrafeeder is readsb, the map and the graphs" 'grep -q "readsb-install.sh" $U && grep -q "graphs1090" $U && grep -q "38.68 -120.99" /tmp/fake/readsb-location'
    check "marked native" '[ "$(cat $E/rtl-433/method)" = native ] && [ "$(cat $E/ultrafeeder/method)" = native ]'
    check "readsb has a dedicated serial" 'grep -qx 00000003 "$E/ultrafeeder/serial"'
    check "links shown" 'echo "$out" | grep -q "AIS-Catcher is running: http://.*:8100" && echo "$out" | grep -q "Ultrafeeder is running: http://.*/tar1090"'
    out=$(run apps); echo "$out"
    check "apps says how they run" 'echo "$out" | grep -q "rtl-433 .*running.*(native)" && echo "$out" | grep -q "acarshub .*Docker only"'
    out=$(run detect); echo "$out"
    check "detect reports the method" 'echo "$out" | grep -qx "app=rtl-433|running|native|yes" && echo "$out" | grep -qx "app=satdump|none||yes" && echo "$out" | grep -qx "app=radiosonde-auto-rx|none||yes" && echo "$out" | grep -qx "app=acarshub|none||no" && echo "$out" | grep -qx "native=true"'
    # A container-only app is refused rather than bringing Docker in
    out=$(run -y acarshub rtl-433); echo "$out"
    check "container-only app refused" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "ACARS Hub: only published as Docker containers" && ! grep -q "^run " $L 2>/dev/null'
    out=$(run -y --app-method auto acarshub rtl-433); echo "$out"
    check "auto: Docker for just that one" 'echo "$out" | grep -q "^EXIT=0" && grep -q "^run -d --name airframes-acarshub " $L && ! grep -q "name airframes-rtl-433" $L'
    # Changing the method replaces the old install
    out=$(run -y --app-method docker rtl-433 --set rtl-433.RTL_433_SERIAL=00000001); echo "$out"
    check "switched to Docker" 'echo "$out" | grep -q "was installed with native; replacing it" && [ ! -e /etc/systemd/system/airframes-rtl-433.service ] && grep -q "^run -d --name airframes-rtl-433 " $L'
    out=$(run -y uninstall ais-catcher); echo "$out"
    check "native app removed" 'echo "$out" | grep -q "AIS-Catcher removed" && [ ! -e $E/ais-catcher ] && grep -q "disable --now ais-catcher" /tmp/fake/systemctl.log'
    out=$(UPSTREAM_FAILS=1 run -y tar1090); echo "$out"
    check "a failed upstream script is reported" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "upstream script broke" && echo "$out" | grep -q "tar1090: not installed"'
    ;;
  apps-satellite)
    apps=(jaero iridium-sniffer iridium-toolkit)
    out=$(run apps); echo "$out"
    for a in "${apps[@]}"; do
      check "$a offers both methods" 'echo "$out" | grep -q " $a .*native or local Docker build"'
    done
    out=$(run -y --app-method docker jaero); echo "$out"
    check "local Docker image, no pull or automatic GUI" 'echo "$out" | grep -q "^EXIT=0" && grep -q "^build -t airframes-local/jaero:" /tmp/fake/docker.log && ! grep -q "^pull\\|^run " /tmp/fake/docker.log'
    out=$(run -y uninstall jaero); echo "$out"
    check "Docker image removed" 'grep -q "^image rm airframes-local/jaero:" /tmp/fake/docker.log'
    # Fake just the source checkout and build tools. Exercise real staging,
    # command links, permissions, method selection and removal.
    cat >/usr/local/bin/git <<'G'
#!/bin/bash
case "$1" in
  init) mkdir -p "$3" ;;
  -C)
    case "$3" in
      fetch) [[ "${!#}" =~ ^[0-9a-f]{40}$ ]] && [ -z "${FAIL_SOURCE:-}" ] ;;
      checkout)
        mkdir -p "$2/iridiumtk" "$2/JAERO"
        touch "$2/JAERO/JAERO.pro"
        for f in iridium-parser reassembler iridium-acars-to-airframes; do
          printf '#!/usr/bin/python3\nprint("toolkit")\n' > "$2/$f.py"
          chmod +x "$2/$f.py"
        done ;;
    esac ;;
esac
G
    cat >/usr/local/bin/cmake <<'C'
#!/bin/bash
mkdir -p build deps/lib
touch deps/lib/fake.so
printf '#!/bin/sh\necho sniffer\n' >build/iridium-sniffer
C
    cat >/usr/local/bin/make <<'M'
#!/bin/bash
printf '#!/bin/sh\necho jaero\n' >JAERO
M
    chmod +x /usr/local/bin/{git,cmake,make}
    ln -s /bin/true /usr/local/bin/qmake
    ln -s /bin/true /usr/local/bin/g++
    [ -x /usr/bin/python3 ] || ln -s "$(command -v python3)" /usr/bin/python3
    out=$(AIRFRAMES_NO_TTY= TERM=xterm python3 -I $T/answer.py 'Select \[1-4=4' 'Select: =choose:JAERO' 'Select \[1-2=1' 'Proceed with installation=y' 'Send it=n' -- bash $INSTALLER --plain; echo "EXIT=$?"); echo "$out"
    check "plain menu installs native JAERO" 'echo "$out" | grep -q "^EXIT=0" && [ "$(jaero)" = jaero ]'
    out=$(run -y --app-method auto "${apps[@]}" acarshub); echo "$out"
    check "native clients plus Docker viewer" 'echo "$out" | grep -q "^EXIT=0" && grep -q "^run .*airframes-acarshub " /tmp/fake/docker.log'
    out=$(run detect); echo "$out"
    for a in "${apps[@]}"; do
      check "$a installed without a service" 'echo "$out" | grep -qx "app=$a|installed|native|yes" && [ -x "/usr/local/bin/$a" ]'
    done
    check "toolkit launchers" '[ "$(iridium-parser)" = toolkit ] && [ "$(iridium-acars-to-airframes)" = toolkit ]'
    out=$(FAIL_SOURCE=1 run -y iridium-sniffer); echo "$out"
    check "source failure preserves working client" 'echo "$out" | grep -q "^EXIT=1" && [ "$(iridium-sniffer)" = sniffer ]'
    out=$(AIRFRAMES_APP_SETTLE=0 run -y iridium-sniffer --set iridium-sniffer.RUN=local); echo "$out"
    check "systemd local receiver" 'echo "$out" | grep -q "^EXIT=0" && grep -q "^ExecStart=/bin/bash .*iridium-sniffer/start" /etc/systemd/system/airframes-iridium-sniffer.service'
    out=$(run detect)
    check "running status" 'echo "$out" | grep -qx "app=iridium-sniffer|running|native|yes"'
    ln -sfn /bin/true /usr/local/bin/iridium-parser
    out=$(run -y uninstall "${apps[@]}"); echo "$out"
    check "only owned files removed" '[ "$(readlink /usr/local/bin/iridium-parser)" = /bin/true ] && [ ! -L /usr/local/bin/iridium-acars-to-airframes ]'
    for a in "${apps[@]}"; do
      check "$a removed" '[ ! -L "/usr/local/bin/$a" ] && [ ! -e "/opt/airframes/$a" ] && [ ! -e "/opt/airframes/config/apps/$a" ]'
    done
    out=$(run -y iridium-toolkit); echo "$out"
    check "existing launcher protected" 'echo "$out" | grep -q "^EXIT=1" && [ "$(readlink /usr/local/bin/iridium-parser)" = /bin/true ]'
    rmdir /run/systemd/system
    out=$(run -y --app-method native iridium-toolkit); echo "$out"
    check "native still needs systemd" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "Debian-family"'
    ;;
  apps-ask)
    # On a terminal the question is asked: native, and the container-only app left out
    out=$(AIRFRAMES_NO_TTY= TERM=xterm python3 -I $T/answer.py 'Select \[1-4=4' 'Select: =choose:tar1090,ACARS Hub' 'Select \[1-2=1' 'Install those with Docker=n' 'Proceed with installation=y' 'Send it=n' -- bash $INSTALLER --plain; echo "EXIT=$?"); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "asked how the apps run" 'echo "$out" | grep -q "How should the apps run" && echo "$out" | grep -q "Native: installed straight onto this machine"'
    check "tar1090 native, ACARS Hub left out" 'echo "$out" | grep -q "Left out: ACARS Hub" && [ "$(cat /opt/airframes/config/apps/tar1090/method)" = native ] && ! grep -q "^run " /tmp/fake/docker.log 2>/dev/null'
    ;;
  modes)
    out=$(run -y xng --no-sign-in --modes 00000001=meshtastic,00000002=pocsag); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "new modes written" 'grep -q "mode = \"meshtastic\"" $TOML && grep -q "mode = \"pocsag\"" $TOML'
    out=$(run -y xng --no-sign-in --modes 00000001=nonsense); echo "$out"
    check "unknown mode refused" 'echo "$out" | grep -q "^EXIT=1" && echo "$out" | grep -q "unknown mode .nonsense."'
    ;;
  plain)
    # --plain on a terminal: the numbered questions, apps only
    out=$(AIRFRAMES_NO_TTY= TERM=xterm python3 -I $T/answer.py 'Select \[1-4=4' 'Select: =choose:tar1090' 'Select \[1-2=2' 'Proceed with installation=y' 'Send it=n' -- bash $INSTALLER --plain; echo "EXIT=$?"); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "no TUI download tried" '! grep -q "installer-v" $REQ 2>/dev/null'
    check "tar1090 installed" 'grep -q "^run -d --name airframes-tar1090 " /tmp/fake/docker.log'
    ;;
  tui-fallback)
    # No TUI build to download (or a bad checksum): the plain questions take over
    out=$(AIRFRAMES_NO_TTY= TERM=xterm python3 -I $T/answer.py 'Select \[1-4=4' 'Select: =choose:tar1090' 'Select \[1-2=2' 'Proceed with installation=y' 'Send it=n' -- bash $INSTALLER; echo "EXIT=$?"); echo "$out"
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "says why" 'echo "$out" | grep -q "full-screen installer isn.t available here"'
    check "tar1090 installed" 'grep -q "^run -d --name airframes-tar1090 " /tmp/fake/docker.log'
    if [ -x "$TUI" ]; then
      rm -f /tmp/fake/docker.log
      out=$(AIRFRAMES_NO_TTY= TERM=xterm TUI_BIN_SRC=$TUI TUI_SUMS=bad python3 -I $T/answer.py 'Select \[1-4=4' 'Select: =choose:tar1090' 'Select \[1-2=2' 'Proceed with installation=y' 'Send it=n' -- bash $INSTALLER; echo "EXIT=$?"); echo "$out"
      check "bad checksum isn't run" 'echo "$out" | grep -q "doesn.t match its checksum" && echo "$out" | grep -q "^EXIT=0"'
    fi
    ;;
  tui)
    # The full-screen TUI, downloaded like a release and checked, driving a
    # whole xng install: untick sign-in, go to Install, wait for the end.
    [ -x "$TUI" ] || { echo "ASSERT FAIL the TUI binary is built ($TUI)"; exit 0; }
    out=$(AIRFRAMES_NO_TTY= TERM=xterm-256color TUI_BIN_SRC=$TUI python3 -I $T/tui_drive.py \
      'Choose what to set up' enter 'Sign in to Airframes' right 'Not now' end 'Install now' enter 'Finished' q -- bash $INSTALLER --no-intro; printf "\nEXIT=%s\n" $?)
    echo "$out" | tail -5
    check "exit 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "TUI downloaded and checked" 'grep -Eq "installer-v.*/airframes-installer-tui-linux-(amd64|arm64)" $REQ && grep -q "installer-v.*/SHA256SUMS" $REQ'
    check "machine shown" 'echo "$out" | grep -q "RTL-SDR 00000002"'
    check "station written" '[ "$(grep -c "^\[\[session\]\]" $TOML)" = 2 ]'
    check "no sign-in" '[ ! -e /etc/xng/atc.json ]'
    check "auto-update on by default" '[ -e /etc/systemd/system/airframes-xng-update.timer ]'
    check "service started" 'grep -q "xng-station" /tmp/fake/systemctl.log'
    check "log saved" 'ls /tmp/airframes-installer-*.log >/dev/null 2>&1 && grep -q "xng is running" /tmp/airframes-installer-*.log'
    # And an app through the TUI: search by ID and install only tar1090
    rm -f /tmp/fake/docker.log
    out=$(AIRFRAMES_NO_TTY= TERM=xterm-256color AIRFRAMES_TUI_BIN=$TUI python3 -I $T/tui_drive.py \
      'Choose what to set up' find:tar1090 space 'with 1' enter 'Install now' end '' enter 'Finished' q -- bash $INSTALLER --no-intro; printf "\nEXIT=%s\n" $?)
    echo "$out" | tail -3
    check "app run exits 0" 'echo "$out" | grep -q "^EXIT=0"'
    check "tar1090 installed natively from the TUI" '[ "$(cat /opt/airframes/config/apps/tar1090/method 2>/dev/null)" = native ] && ! grep -q "^run " /tmp/fake/docker.log 2>/dev/null'
    ;;
  *) echo "unknown scenario $1"; exit 2 ;;
esac
