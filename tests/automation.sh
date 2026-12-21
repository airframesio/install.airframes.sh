#!/usr/bin/env bash
# Exercise the public interface from a caller that has no tty and never runs
# setup. Actual apply/update/uninstall tests run in tests/e2e's isolated VM.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $(uname -s) == Darwin ]]; then
  # Apple's Bash 3 has to hand off a file, stream, or /dev/fd to modern Bash.
  expected=$(bash installer --version --json)
  [[ $(/bin/bash installer --version --json) == "$expected" ]]
  [[ $(/bin/bash -s -- --version --json < installer) == "$expected" ]]
  [[ $(/bin/bash <(cat installer) --version --json) == "$expected" ]]
fi
python3 - <<'PY'
import json, os, pathlib, subprocess, tempfile

with tempfile.TemporaryDirectory() as folder:
    base = pathlib.Path(folder)
    env = dict(os.environ, AIRFRAMES_COLOR="1", AIRFRAMES_SYSFS_USB=str(base / "usb"),
               XNG_CONFIG_DIR=str(base / "xng"), TMPDIR=folder)
    def run(*args, stdin="", code=0, pipe=False):
        argv = ["bash", "-s", "--"] if pipe else ["bash", "installer"]
        if pipe:
            stdin = pathlib.Path("installer").read_text()
        r = subprocess.run([*argv, *args, "--json"], input=stdin, env=env,
                           timeout=25, text=True, capture_output=True)
        assert not r.stderr and "\x1b" not in r.stdout, (args, r.stderr[:200])
        assert r.returncode == code, (args, r.returncode, r.stdout[:500])
        v = json.loads(r.stdout)
        assert v["exit_code"] == code and v["ok"] == (code == 0), (args, v)
        assert (v["error"] is not None) == bool(code)
        assert "sensitive-test-string" not in r.stdout
        return v

    for name in ["detect","apps","status","feeds","--version"]:
        d = run(name)["data"]
        assert d
    assert "airframes" in run("feeds")["data"]["networks"]
    print("ok query commands return one JSON document without terminal output")
    args = ["tar1090", "--app-method", "docker", "--set", "tar1090.TZ=UTC"]
    recipe = base / "site export.json"
    recipe.write_text(json.dumps(args))
    direct = run("plan", *args)["data"]
    assert direct["clients"][0]["settings"] == ["TZ"]
    assert direct == run("plan", "setup", "--config", str(recipe), pipe=True)["data"]
    assert direct == run("--dry-run", "--config=-", "--non-interactive", stdin=recipe.read_text())["data"]
    assert direct == run("plan", "TAR1090", "--app-method=docker", "--set=tar1090.TZ=UTC")["data"]
    assert not direct["applied"]
    assert run("plan", "AcarsHub", "--app-method=docker")["data"]["target"] == "acarshub"
    assert run("plan", "acars-hub", "--app-method=docker")["data"]["target"] == "acarshub"
    env["AIRFRAMES_SECRET_TZ"] = "UTC"
    assert direct == run("plan", "tar1090", "--app-method=docker",
                         "--set-env=tar1090.TZ=AIRFRAMES_SECRET_TZ")["data"]
    env["AIRFRAMES_SECRET_FEEDER"] = "57d0d635-68a8-4af2-b580-69e79a9be9a6"
    app = ["plane-watch", "--app-method=docker", "--set", "plane-watch.BEASTHOST=receiver.local"]
    args1 = app + ["--planewatch-key-env","AIRFRAMES_SECRET_FEEDER"]
    args2 = app + ["--set-env","plane-watch.API_KEY=AIRFRAMES_SECRET_FEEDER"]
    one = run("plan","--config","-",stdin=json.dumps(args1))
    assert one == run("plan", *args2)
    assert env["AIRFRAMES_SECRET_FEEDER"] not in json.dumps(one)
    for bad in ["PATH", "AIRFRAMES_SECRET_ABC[1]", "AIRFRAMES_SECRET_"]:
        run("plan", *app, "--planewatch-key-env", bad, code=2)
    run("plan", *app, "--planewatch-key-env", "AIRFRAMES_SECRET_NOT_DEFINED_123", code=3)
    run("plan", "xng", "--service", code=2)
    run("plan", "dumpvdl2", "--service", "--no-service", code=2)
    print("ok private references resolve on the receiver and reject missing and invalid names")
    print("ok identical planning from direct argv, local stdin and a piped installer with an argv file")

    manifest = json.loads(pathlib.Path("schema.json").read_text())
    for key, desc in manifest["options"].items():
        if desc["takes_value"]:
            for spelling in [key, *desc["aliases"]]:
                run("plan", spelling,code=2)
                run("plan", spelling + "=",code=2)
    print("ok every advertised value option rejects missing and empty arguments")
    for bad in ["{}", '["--config", "-"]', '[false]', '["--token","a\\u0000b"]',
                '["--set","a.KEY=x\\nB=2"]', "[]", "{", '["--config=other.json"]']:
        run("--config", "-", stdin=bad, code=2)
    for args in [["uninstall","dumpvdl2","--purge"],["update","adsb"],["update","xng","readsb"],
                 ["uninstall","xng","tar1090"],["uninstall","--modes","0=ais"],
                 ["status","uninstall"],["--set"],["--app-method"],["--xng-method"],
                 ["--token"],["plan","--purge","xng"],["--non-interactive"],
                 ["status","--lat","45"],["plan","--no-intro","--bogus"],["sign-in","--purge"]]:
        run(*args,code=2)
    for args in [["setup","tar1090"],["uninstall"],["update","xng"],["--non-interactive","sign-in"],
                 ["--non-interactive","xng","--sign-in"]]:
        run(*args,code=3)
    run("plan","--config","-",code=2,pipe=True)
    p = base / "must-not-exist"
    run("plan", "--config", "-", stdin=json.dumps(["tar1090", "--app-method", "docker", "--set",
        "tar1090.TZ=$(touch " + str(p) + ")"]))
    assert not p.exists()
    run("plan","--config","-",stdin=json.dumps(["plane-watch","--app-method","docker","--set",
        "plane-watch.API_KEY=sensitive-test-string","--set","plane-watch.BEASTHOST=receiver.local"]))
    assert not (base / "xng").exists()
    print("ok confirmation, malformed input, incompatible actions, literal argv and private settings")
PY
