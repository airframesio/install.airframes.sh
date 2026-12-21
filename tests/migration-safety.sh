#!/usr/bin/env bash
# Exercise the migration journal with no service manager or Docker daemon.
set -euo pipefail
cd "$(dirname "$0")/.."
source <(sed '/^# Entry point\./,$d' installer)
trap 'echo "FAIL line $LINENO" >&2' ERR
CONFIG_DIR="$BUILD_DIR/config"
OLD_DECODERS_FILE="$CONFIG_DIR/old-decoders.tsv"
trace="$BUILD_DIR/actions"
mkdir -p "$CONFIG_DIR"
systemctl() {
  case "$1:$2" in
    is-enabled:legacy) echo enabled-runtime ;;
    is-active:legacy) echo active ;;
    is-enabled:idle) echo disabled; return 1 ;;
    is-active:idle) echo inactive; return 3 ;;
    is-enabled:*|is-active:*) echo unknown; return 1 ;;
    *) echo "systemctl $*" >> "$trace" ;;
  esac
}
docker() {
  case "$1:${3:-}" in
    inspect:*MaximumRetryCount*) echo 3 ;;
    inspect:*RestartPolicy.Name*) echo on-failure ;;
    inspect:*Running*) echo true ;;
    inspect:*) return 1 ;;
    *) echo "docker $*" >> "$trace"
       if [ "$1" = stop ] && [ -n "$FAIL_STOP" ]; then return 1; fi ;;
  esac
}
sudo() {
  local v
  for v in "$@"; do [[ "$v" != /* || "$v" == "$BUILD_DIR/"* ]] || exit 1; done
  case "$1" in
    systemctl|docker|mkdir|cp|mktemp|install|mv|rm|cmp|cat) "$@" ;;
    *) exit 1 ;;
  esac
}
FAIL_STOP=""
OLD_UNITS=($'systemd\tlegacy' $'systemd\tmissing')
if stop_old_decoders 2>/dev/null; then exit 1; fi
[ ! -e "$trace" ] && [ ! -e "$OLD_DECODERS_FILE" ] || exit 1
echo "ok incomplete inventory leaves every service untouched"

OLD_UNITS=($'systemd\tlegacy' $'systemd\tidle' $'docker\tacars')
printf '# original journal\nsystemd\tprior\tyes\tyes\t\t2026-01-01\n' > "$OLD_DECODERS_FILE"
cp "$OLD_DECODERS_FILE" "$BUILD_DIR/expected"
FAIL_STOP=1
if stop_old_decoders > /dev/null; then exit 1; fi
rollback_migration >/dev/null 2>&1
cmp "$OLD_DECODERS_FILE" "$BUILD_DIR/expected"
grep -Fxq 'systemctl disable --runtime --now legacy' "$trace"
grep -Fxq 'systemctl enable --runtime legacy' "$trace"
grep -Fxq 'systemctl start legacy' "$trace"
grep -Fxq 'docker update --restart=on-failure:3 acars' "$trace"
grep -Fxq 'docker start acars' "$trace"
if grep -q 'idle' "$trace"; then exit 1; fi
echo "ok partial failure restores runtime unit, Docker retry count and prior journal"

FAIL_STOP=""
rm "$OLD_DECODERS_FILE"
stop_old_decoders >/dev/null
rollback_migration >/dev/null 2>&1
[ ! -e "$OLD_DECODERS_FILE" ]
stop_old_decoders >/dev/null
echo '# concurrent change' >> "$OLD_DECODERS_FILE"
if rollback_migration >/dev/null 2>&1; then exit 1; fi
grep -Fxq '# concurrent change' "$OLD_DECODERS_FILE"
[ "$KEEP_BUILD_DIR" = true ] && [ -s "$BUILD_DIR/decoder-states.tsv" ] || exit 1
echo "ok fresh rollback cleans up and never clobbers concurrent edits"
