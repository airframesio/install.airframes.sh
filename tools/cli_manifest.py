"""Describe the installer CLI for callers constructing argv without a shell.

Keep the protocol version separate from the installer version. Clients should
ignore new fields, options and client IDs within a supported protocol version.
"""
import re


def command(description, *, aliases=(), mutates=False, output="envelope", **fields):
    return dict(description=description, aliases=list(aliases), mutates=mutates,
                json=output is not None, output=output, **fields)


COMMANDS = {
    "help": command("Show usage or settings for a client. With --json return the CLI manifest.",
                    output="schema", targets=["client"]),
    "schema": command("Read this CLI manifest offline.", output="schema"),
    "catalog": command("List the bundled clients or compare with the published catalog.",
                       output="catalog", choices=["list", "check"], default="list",
                       outputs={"list": "catalog", "check": "catalog_check"}),
    "detect": command("Discover attached radios, running services and saved station settings."),
    "apps": command("List community apps and their installation state.", aliases=["list-apps"]),
    "feeds": command("List available sharing networks and requirements."),
    "status": command("Check the station, versions and reception.", aliases=["doctor"]),
    "plan": command("Validate setup or reconfiguration without applying it.",
                    targets=["client", "shortcut"], accepts=["reconfigure"]),
    "setup": command("Install clients. The command name can be omitted before a client.",
                     targets=["client", "shortcut"], mutates=True, implicit=True),
    "reconfigure": command("Edit an existing configuration.", targets=["client"],
                           default="xng", mutates=True),
    "update": command("Update one client using its saved profile.", aliases=["upgrade"],
                      targets=["client"], default="xng", max_targets=1, mutates=True),
    "uninstall": command("Remove xng or named community apps.", aliases=["remove"],
                         targets=["xng", "app"], default="xng", mutates=True),
    "sign-in": command("Associate this station with an account using the device code.",
                       aliases=["signin", "login"], options=["--station-id"], mutates=True, output=None),
    "auto-update": command("Manage the weekly xng systemd timer.", aliases=["autoupdate"],
                           choices=["on", "off"], value_aliases={"yes": "on", "no": "off"},
                           mutates=True),
    "fix": command("Check for problems and apply selected repairs.", aliases=["repair"], mutates=True),
    "restore-decoders": command("Stop xng and restore previously migrated services.",
                                aliases=["switch-back"], mutates=True),
}


def flag(description, *, aliases=(), **fields):
    return dict(type="flag", takes_value=False, description=description, aliases=list(aliases),
                required=False, sensitive=False, **fields)


def value(name, description, *, kind="string", aliases=(), sensitive=False, repeatable=False, **fields):
    return dict(type=kind, takes_value=True, value=name, description=description, aliases=list(aliases),
                required=False, sensitive=sensitive, repeatable=repeatable, **fields)


OPTIONS = {
    "--help": flag("Show usage. With --json return the CLI manifest.", aliases=["-h"], output="schema"),
    "--version": flag("Show the installer version.", aliases=["-v"], output="envelope"),
    "--json": flag("Write a single JSON document to stdout. Changes require --yes or --non-interactive."),
    "--no-color": flag("Disable terminal colors."),
    "--yes": flag("Accept confirmations. Explicit device-code sign-in still needs interaction.", aliases=["-y"]),
    "--non-interactive": flag("Accept confirmations and never prompt for login or sudo.",
                              implies=["--yes"], conflicts=["--sign-in"]),
    "--config": value("FILE", "Insert an ordered JSON argument array here. Use - for standard input.",
                      kind="path", format="argv"),
    "--dry-run": flag("Preview setup or reconfiguration without applying changes.", command="plan"),
    "--plain": flag("Ask setup questions one at a time.", aliases=["--no-tui"]),
    "--no-intro": flag("Skip the full-screen introduction."),
    "--token": value("TOKEN", "Use the web wizard station token.", sensitive=True,
                     conflicts=["--feeds", "--dry-run"]),
    "--station-id": value("IDENT", "Station name or classic feed ident.", sensitive=True),
    "--station-uuid": value("UUID", "Use a registered xng UUID, or legacy for per-mode names.",
                            format="uuid", literals=["legacy"], sensitive=True),
    "--transport": value("MODE", "Select the xng Airframes transport. QUIC skips TLS retry but allows direct fallback.",
                         choices=["auto", "quic", "ports"], value_aliases={"udp": "ports"}, default="auto"),
    "--sign-in": flag("Authenticate with a device code.", conflicts=["--no-sign-in", "--non-interactive"]),
    "--no-sign-in": flag("Skip device-code sign-in.", conflicts=["--sign-in"]),
    "--modes": value("ASSIGNMENTS", "Assign modes per receiver. Use off alone to reserve a radio for other tools.",
                     repeatable=True, format="receiver=mode[@MHz[+MHz...]][:mode...][,receiver=...]",
                     example="RX1=acars@131.55+131.725:vdl2@136.975,RX2=off", implies_client="xng"),
    "--airband": value("CHANNELS", "Use nearest or comma-separated MHz from the ATC directory.",
                       default="nearest", implies_client="xng"),
    "--xng-method": value("METHOD", "Select how xng runs.", choices=["native", "docker"], implies_client="xng"),
    "--xng-version": value("VERSION", "Pin an xng release such as 0.43.2.", format="release", implies_client="xng"),
    "--keep-old-decoders": flag("Keep existing decoders on their radios.", implies_client="xng"),
    "--auto-update": flag("Enable weekly xng updates.", conflicts=["--no-auto-update"]),
    "--no-auto-update": flag("Disable automatic xng updates.", conflicts=["--auto-update"]),
    "--method": value("METHOD", "Choose a classic decoder install method.", default="binary",
                      choices=["binary", "source", "docker"], value_aliases={"package": "source"}),
    "--region": value("REGION", "Select the classic decoder frequency plan.",
                      choices=["north_america", "europe", "asia_pacific", "global"]),
    "--sdr": value("TYPE", "Choose a classic decoder radio type.", choices=["rtlsdr", "airspy", "sdrplay"],
                   default="rtlsdr"),
    "--device": value("ID", "Choose an RTL-SDR serial, index or comma-separated client=serial pairs.",
                      example="acarsdec=RX1,dumpvdl2=RX2", sensitive=True),
    "--freq": value("FREQUENCIES", "Provide space-separated classic frequencies in one argument.",
                    example="136.65 136.975"),
    "--no-service": flag("Prepare classic clients for manual startup.", conflicts=["--service"]),
    "--service": flag("Start the classic decoder after setup or reconfiguration.", conflicts=["--no-service"]),
    "--app-method": value("METHOD", "Choose native, Docker or native where available with Docker fallback.",
                          aliases=["--apps-method"], choices=["native", "docker", "auto"], default="native"),
    "--set-env": value("APP.KEY=NAME", "Read an app setting from an AIRFRAMES_SECRET_* environment variable.",
                       repeatable=True, format="APP.KEY=AIRFRAMES_SECRET_NAME", sensitive=True),
    "--planewatch-key-env": value("NAME", "Read the feeder UUID from an AIRFRAMES_SECRET_* variable.",
                                 pattern=r"^AIRFRAMES_SECRET_[A-Z0-9_]+$", conflicts=["--planewatch-key"]),
    "--set": value("APP.KEY=VALUE", "Set a client setting. The last value for a key wins.",
                   repeatable=True, sensitive=True, example="tar1090.BEASTHOST=receiver.local"),
    "--feeds": value("IDS", "Enable comma-separated network IDs. Include airframes with xng or classic clients.",
                     separator=",", conflicts=["--token"], unique=True, literals=["none"],
                     clear_clients=["ais-catcher", "ultrafeeder"]),
    "--lat": value("DEGREES", "Antenna latitude.", kind="number", minimum=-90, maximum=90,
                   sensitive=True, requires=["--lon"]),
    "--lon": value("DEGREES", "Antenna longitude.", kind="number", minimum=-180, maximum=180,
                   sensitive=True, requires=["--lat"]),
    "--alt": value("HEIGHT", "Antenna height above sea level. Use m or ft.", example="120m", sensitive=True),
    "--mlat-name": value("NAME", "Name shown on the MLAT map.", sensitive=True),
    "--planewatch-key": value("KEY", "Use the Plane.Watch feeder UUID.", format="uuid", sensitive=True, conflicts=["--planewatch-key-env"]),
    "--adsb-device": value("ID", "Select a radio for a new ADS-B decoder.", sensitive=True),
    "--report": flag("Send an anonymous installation report.", conflicts=["--no-report"]),
    "--no-report": flag("Skip the installation report.", conflicts=["--report"]),
    "--purge": flag("Remove xng configuration and sign-in on uninstall.", commands=["uninstall"]),
}


AIS = {"marinetraffic": "MarineTraffic", "vesselfinder": "VesselFinder", "aishub": "AISHub"}


def networks(classic):
    routes = {
        "airframes": dict(name="Airframes", clients=["xng", *classic],
                          description="Supported xng and classic feeds, including AIS via xng. ADS-B goes to partners."),
    }
    for key, name in [("airplanes-live", "Airplanes.Live"), ("plane-watch", "Plane.Watch")]:
        routes[key] = dict(name=name, clients=[key], source_clients=["xng", "readsb", "ultrafeeder"],
                           source_setting=key + ".BEASTHOST", mlat_options=["--lat", "--lon", "--alt"],
                           mlat_methods=["docker"] if key == "plane-watch" else ["native", "docker"],
                           description="ADS-B from a Beast receiver, with optional MLAT using the antenna position.")
    routes["plane-watch"]["required_one_of"] = ["--planewatch-key", "--planewatch-key-env", "plane-watch.API_KEY"]
    for key, name in [("adsb-fi", "adsb.fi"), ("adsb-lol", "ADSB.lol"), ("theairtraffic", "TheAirTraffic")]:
        routes[key] = dict(name=name, clients=["ultrafeeder"], methods=["docker"],
                           description="1090 MHz ADS-B via Docker Ultrafeeder." + (" Data is published under CC0." if key == "adsb-lol" else ""))
    for key, name in AIS.items():
        routes[key] = dict(name=name, clients=["ais-catcher"], required_settings=["ais-catcher." + key.upper()],
                           description="AIS to a station-specific UDP destination assigned by the network.")
    return routes


def app_settings(app):
    """Keep low-level env options discoverable even without a dedicated form field."""
    fields = {f["key"]: f for f in app["fields"]}
    values = dict(app["env"])
    if app["id"] == "ais-catcher":
        values.update({key.upper(): "" for key in AIS})
    settings = {}
    for key, default in values.items():
        f = fields.get(key, {})
        kind = {"sdr": "sdr", "number": "number"}.get(f.get("kind"), "string")
        private = bool(re.search(r"KEY|SECRET|PASS|TOKEN|UUID|SERIAL|CALLSIGN|USER|STATION|HOST|URL|LAT$|LON$|LONG$|ALT$", key))
        field = dict(type=kind, default=f.get("default", default), required=f.get("required", False),
                     sensitive=private or kind == "sdr")
        if f.get("options"):
            field["choices"] = f["options"]
        if f.get("label"):
            field["label"] = f["label"]
        if f.get("help"):
            field["description"] = f["help"]
        if kind == "sdr":
            field["auto_assign"] = True
        if key == "STATION" and "RUN" in values:
            field.update(required_when={"RUN": ["feed"]}, alternative="--station-id")
        if key in ("SAT", "MHZ") and "RUN" in values:
            field.update(required_when={"RUN": ["local", "feed"]})
        if app["id"] == "plane-watch" and key == "API_KEY":
            field.update(alternative="--planewatch-key", format="uuid")
        if app["id"] == "ais-catcher" and key.lower() in AIS:
            field.update(sensitive=True, format="host:port", network=key.lower(),
                         label=AIS[key.lower()] + " UDP endpoint")
        if app["id"] == "hfdl-observer":
            if key == "STATION":
                field.update(required_when={"AIRFRAMES": ["true"]}, alternative="--station-id", pattern=r"^[a-zA-Z0-9_-]{2,40}$")
            elif key == "HOST":
                field.update(required_when={"SOURCE": ["web888"]})
            elif key == "RECEIVERS":
                field.update(type="number", minimum=1, maximum=13)
            elif key == "PORT":
                field.update(minimum=1, maximum=65535)
            elif key == "RANKED":
                field.update(separator=",", unique=True, item_choices=[*range(1, 12), *range(13, 18)])
            if key != "SOURCE":
                field["applicable_when"] = {"SOURCE": ["web888"]}
        if app["id"] == "acars-bridge":
            if key in ("AB_SOURCE", "AB_DESTINATION"):
                field.update(sensitive=True, format="host")
            if key in ("AB_SOURCE_PORT", "AB_DESTINATION_PORT"):
                field.update(minimum=1, maximum=65535)
            if key == "AB_STAT_INTERVAL":
                field.update(minimum=1, maximum=1440)
            if key == "AB_DESTINATION":
                field["requires"] = ["AB_DESTINATION_PORT"]
            if key == "AB_DESTINATION_PORT":
                field["requires"] = ["AB_DESTINATION"]
        settings[key] = field
    return settings


CLIENT_ALIASES = {"xng": ["station", "migrate"], "acarshub": ["acars-hub"],
                  "acars-router": ["acars_router"], "hfdl-observer": ["hfdlobserver"]}


def manifest(catalog, apps, classic):
    routes = networks(classic)
    routes["airframes"]["xng_ingest"] = catalog["xng_ingest"]
    clients = {}
    for item in catalog["clients"]:
        key = item["id"]
        c = dict(name=item["name"], methods=item["methods"], aliases=CLIENT_ALIASES.get(key, []), settings={})
        if key == "xng":
            c.update(kind="xng", conflicts=list(classic), needs_sdr=True,
                     options=["--modes", "--airband", "--xng-method", "--xng-version", "--keep-old-decoders",
                              "--auto-update", "--no-auto-update", "--station-id", "--station-uuid",
                              "--sign-in", "--no-sign-in", "--transport", "--feeds", "--lat", "--lon"],
                     dedicated_modes=["adsb", "uat", "drone-rf", "drone-link", "analog-video", "fpv", "rid-bt"],
                     requires_frequency=["aero-l", "aero-c", "dme", "vor", "ils"])
        elif key in classic:
            c.update(kind="classic", needs_sdr=True, conflicts=["xng"],
                     options=["--method", "--device", "--sdr", "--freq", "--region", "--no-service", "--service",
                              "--station-id", "--feeds"])
        else:
            app = apps[key]
            settings = app_settings(app)
            c.update(kind="app", needs_sdr=app["needs_sdr"], sdr_types=app["sdr_types"],
                     options=["--app-method"] + (["--set", "--set-env"] if settings else []), settings=settings)
            if app.get("ports"):
                c["ports"] = app["ports"]
            if key == "hfdl-observer":
                c.update(architectures=["amd64", "arm64"])
            if key == "acars-bridge":
                c.update(architectures=["amd64", "arm64", "armv7"])
            if key == "hfdl-autopilot":
                c.update(architectures=["arm64", "armhf"], requires=["dumphfdl"])
            if key in ("ultrafeeder", "ais-catcher", "plane-watch", "airplanes-live"):
                c["options"].append("--feeds")
            if key in ("airplanes-live", "plane-watch", "radiosonde-auto-rx", "readsb", "ultrafeeder", "tar1090", "acarshub"):
                c["options"].extend(["--lat", "--lon"])
            if key in ("airplanes-live", "plane-watch", "radiosonde-auto-rx"):
                c["options"].append("--alt")
            if key == "plane-watch":
                c["options"].extend(["--planewatch-key", "--planewatch-key-env"])
            if key == "airplanes-live":
                c["options"].append("--mlat-name")
            if "STATION" in settings or key == "radiosonde-auto-rx":
                c["options"].append("--station-id")
        clients[key] = c

    return dict(
        schema=1, installer=catalog["installer"],
        commands=COMMANDS, options=OPTIONS, clients=clients, networks=routes, modes=catalog["modes"],
        shortcuts={"all": {"clients": list(classic)}, "adsb": {"aliases": ["ads-b", "ADSB"],
                   "options": ["--lat", "--lon", "--alt", "--mlat-name", "--planewatch-key", "--planewatch-key-env", "--adsb-device"],
                   "conflicts": ["--feeds"]}},
        syntax=dict(case_sensitive_clients=False, value_forms=["--name VALUE", "--name=VALUE"],
                    repeat_policy="last", settings="--set APP.KEY=VALUE", client_arguments="positional",
                    omitted_command="setup", setting_defaults="Recipe defaults before discovery and saved settings."),
        config=dict(type="array", items={"type": "string"}, stdin="-", nested=False, expansion="in-place",
                    min_items=1, max_items=4096, max_bytes=262144, max_item_bytes=32768,
                    advice="Supply credentials through --config - or a private file to keep them out of process arguments."),
        output=dict(envelope=["schema", "installer", "command", "ok", "exit_code", "data", "error", "warnings"],
                    error=["code", "message", "step"], mutation_requires_one_of=["--yes", "--non-interactive"],
                    excludes=["sign-in"], forbidden_options_except_plan=["--sign-in"]),
        exit_codes={"0": "Success", "1": "Operation failed", "2": "Invalid arguments",
                    "3": "Additional input required", "4": "Activation unhealthy"},
        examples=[["detect", "--json"], ["plan", "xng", "--modes", "0=ais:vdes", "--json"],
                  ["catalog", "check", "--json"], ["update", "xng", "--non-interactive", "--json"]],
    )
