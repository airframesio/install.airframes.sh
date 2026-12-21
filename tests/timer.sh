#!/usr/bin/env bash
# Exercise generated weekly update commands in private directories. No root,
# network, host services or installed station required.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
units="$BUILD_DIR/units"
mkdir "$units"
XNG_UNIT="$units/xng-station.service"
XNG_CONFIG_DIR='/srv/xng 100% "A"'
timer="$units/$AUTO_UPDATE_UNIT.timer"
service="$units/$AUTO_UPDATE_UNIT.service"
fail=""
have_systemd() { [ "$fail" != systemd ]; }
systemctl() {
  [ "$1" != "$fail" ] || return 1
  case "$1" in
    daemon-reload|stop) ;;
    enable) touch "$units/enabled" "$units/active" ;;
    disable) rm -f "$units/enabled" "$units/active" ;;
    is-enabled) [ -e "$units/enabled" ] ;;
    is-active) [ -e "$units/active" ] ;;
    *) echo "unexpected systemctl command" >&2; exit 1 ;;
  esac
}
sudo() {
  [ "$1" != "$fail" ] || return 1
  case "$1" in
    systemctl) shift; systemctl "$@" ;;
    install|rm)
      local arg
      for arg in "$@"; do
        [[ "$arg" != /* || "$arg" == "$BUILD_DIR/"* ]] || exit 1
      done
      "$@" ;;
    *) echo "unexpected sudo command" >&2; exit 1 ;;
  esac
}
reject() {
  if "$@" > "$BUILD_DIR/log" 2>&1; then echo "unexpected success $* during $fail"; exit 1; fi
  if grep -Eq 'updates itself weekly|Automatic updates are off' "$BUILD_DIR/log"; then exit 1; fi
}
AUTO_UPDATE=yes
for fail in systemd install daemon-reload enable is-enabled is-active; do
  reject cmd_auto_update
done
fail=enable
reject setup_auto_update
fail=""
setup_auto_update > /dev/null
grep -Fxq 'OnCalendar=weekly' "$timer"
grep -Fxq 'Environment="XNG_CONFIG_DIR=/srv/xng 100%% \"A\""' "$service"
grep -Fxq 'RuntimeDirectoryMode=0700' "$service"
auto_update_enabled
echo "ok weekly timer reports installation, activation and systemd errors"

# Simulate systemd's ordered ExecStartPre / ExecStart processing. The stub
# transfers a file locally, including valid Bash on an interrupted transfer.
python3 - "$service" "$BUILD_DIR" <<'PY'
from pathlib import Path
import os, shlex, subprocess, sys

service, root = map(Path, sys.argv[1:])
runtime = root / "airframes-xng-update"
runtime.mkdir()
curl = root / "curl"
curl.write_text("""#!/bin/sh
while [ "$1" != -o ]; do shift || exit 1; done
cp "$fixture" "$2" || exit 1
exit "$code"
""")
curl.chmod(0o700)
steps = [(k, shlex.split(v)) for k, _, v in
         (line.partition("=") for line in service.read_text().splitlines())
         if k in ("ExecStartPre", "ExecStart")]
assert [k for k, _ in steps] == ["ExecStartPre"] * 4 + ["ExecStart"]
transfer = steps[0][1]
assert transfer[:3] == ["/usr/bin/env", "curl", "-q"]
assert transfer[-1] == "https://install.airframes.sh/installer"
assert all(transfer[transfer.index(flag) + 1] == "=https" for flag in ["--proto", "--proto-redir"])
assert all(int(transfer[transfer.index(flag) + 1]) > 0 for flag in ["--max-time", "--connect-timeout", "--max-filesize"])
fixture = root / "source"
marker = root / "argv"
script = '#!/usr/bin/env bash\nprintf "%s\\n" "$@" > "$marker"\n'
for body, code, expected in [(script, 18, 18), ("", 0, 1), ("exit 0", 0, 1),
                             (script + "if broken\n", 0, 2), (script, 0, 0),
                             (script + "exit 4\n", 0, 4)]:
    fixture.write_text(body)
    env = dict(os.environ, PATH=str(root) + ":" + os.environ["PATH"],
               code=str(code), fixture=str(fixture), marker=str(marker))
    for k, args in steps:
        p = subprocess.run([v.replace("%t/", str(root) + "/") for v in args],
                           env=env, timeout=10, capture_output=True)
        if p.returncode:
            break
    assert p.returncode == expected, (k, args, p.returncode, p.stderr[:200])
    if expected in (0, 4):
        assert marker.read_text().splitlines() == ["--non-interactive", "--no-tui", "--no-report", "update", "xng"]
        marker.unlink()
    else:
        assert not marker.exists()
print("ok interrupted, empty and malformed responses never execute, update exit code preserved")
PY
AUTO_UPDATE=no
for fail in disable stop rm; do
  reject cmd_auto_update
  [ -f "$service" ] && [ -f "$timer" ] || exit 1
done
fail=disable
reject setup_auto_update
fail=daemon-reload
reject cmd_auto_update
fail=""
AUTO_UPDATE=yes
cmd_auto_update > /dev/null
AUTO_UPDATE=no
cmd_auto_update > /dev/null
[ ! -e "$service" ] && [ ! -e "$timer" ] || exit 1
cmd_auto_update > /dev/null
echo "ok timer removal checks errors, is safe to retry and never reports a failed stop as success"
