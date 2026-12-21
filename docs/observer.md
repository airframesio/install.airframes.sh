# HFDL Observer and ACARS Bridge

Choose **HFDL Observer** under **Datalink** to watch HFDL traffic. Pick the source that matches your equipment.

| Equipment | Choice | What happens |
| --- | --- | --- |
| A local HF-capable SDR | xng with HFDL + passive Observer | xng makes a local copy and keeps feeding Airframes. |
| A local dumphfdl installation | dumphfdl + passive Observer | dumphfdl sends a second output to the dashboard. |
| Another decoder serving a TCP or ZeroMQ stream | ACARS Bridge + passive Observer | Bridge subscribes and forwards the decoder's HFDL JSON. |
| A Web-888 on your network | Observer with Web-888 | Observer tunes free receiver slots and starts its own dumphfdl processes. |

Observer requires Docker on AMD64 or ARM64. These tools need no USB access. For a local SDR, assign it to the decoder only. Run examples with `plan` first. Replace `plan` with `setup` to apply. For scripts, add `--non-interactive --json` and check the exit status.

## Local SDR

Use `installer detect --json` to find your radio and substitute its serial for `HF01`. The station name and optional UUID belong to xng. Set `--station-uuid` to your existing station UUID when available.

```sh
installer plan xng hfdl-observer --app-method docker \
  --modes HF01=hfdl --station-id TEST-HF --transport auto
```

xng 0.38.0 or newer supports the separate `hfdl-output` used here. Airframes transport selection stays independent. Include `acarshub` or `acars-router` in the same command to give them a local copy too. Do not forward the same traffic through Bridge a second time.

For a classic receiver, select `dumphfdl hfdl-observer` together with your usual device and frequency settings. The installer adds a local JSON output for native and Docker dumphfdl. Use `installer update dumphfdl` to retain that destination on upgrade.

## Existing receiver or relay

Install passive Observer alone if you already have a local source. Send one dumphfdl JSON message per line to `127.0.0.1:5542` over UDP. Other containers on the installer's `airframes` network can use `airframes-hfdl-observer:5542`.

To subscribe to a remote TCP stream instead, replace the example host and port with the decoder or ACARS Router publisher.

```sh
installer plan hfdl-observer acars-bridge --app-method docker \
  --set acars-bridge.AB_SOURCE=decoder.local \
  --set acars-bridge.AB_SOURCE_PORT=15556 \
  --set acars-bridge.AB_DESTINATION=airframes-hfdl-observer \
  --set acars-bridge.AB_DESTINATION_PORT=5542
```

Bridge initiates the connection. Use `AB_SOURCE_PROTOCOL=zmq` for a ZeroMQ publisher. Its default output is UDP. Set `AB_DESTINATION_PROTOCOL=tcp` if your receiver listens for TCP. For statistics alone, omit both destination fields. `docker logs -f airframes-acars-bridge` prints counts every five minutes by default. Set `AB_STAT_INTERVAL` to a number of minutes from 1 through 1440.

Bridge relays messages unchanged. Match the input format to the receiving application. The available TCP and UDP connections are unencrypted. Use trusted networks and avoid routing messages back to their source. Inside Docker, use `host.docker.internal` for a host service reachable from the Docker network. A host service bound solely to loopback cannot accept those connections on typical Linux hosts.

The [upstream Bridge artifact](https://github.com/sdr-enthusiasts/acars-bridge) contains a dynamically linked binary. The installer builds a local image from the pinned artifact and Debian's ZeroMQ runtime, then runs it as an unprivileged user. This requires Docker with BuildKit, access to the registries and Debian package servers, and AMD64, ARM64 or ARMv7.

## Web-888

Enter your receiver's LAN address and start with one free receiver slot. The default port is 8073. Reserve up to 13 slots as available. An optional list of preferred HFDL ground station IDs determines tuning order. Remaining stations follow automatically.

```sh
installer plan hfdl-observer acarshub --app-method docker \
  --set hfdl-observer.SOURCE=web888 \
  --set hfdl-observer.HOST=192.0.2.55 \
  --set hfdl-observer.RECEIVERS=2 \
  --set hfdl-observer.RANKED=9,1 \
  --set hfdl-observer.STATION=TEST-HF \
  --set hfdl-observer.AIRFRAMES=true \
  --set hfdl-observer.HUB=true
```

Both Web-888 outputs default to off. The example opts in to both. The [Observer container](https://github.com/sdr-enthusiasts/docker-hfdlobserver) uses dumphfdl's legacy station ident and Airframes TCP port 5556. For station UUIDs and QUIC use xng with a supported radio. Hub receives UDP on port 5556. Observer also checks HFDL frequency availability and NOAA space weather over HTTPS.

## Check and change a station

Open [the local dashboard](http://127.0.0.1:8765/) on the station. For a remote station, forward it with `ssh -L 8765:127.0.0.1:8765 user@station`, then open that link locally. The Docker host publishes both Observer ports on loopback only.

```sh
curl -fsS http://127.0.0.1:8765/display.json
curl -fsS http://127.0.0.1:8765/messages.json
docker logs --tail 50 airframes-hfdl-observer
installer plan reconfigure hfdl-observer --set hfdl-observer.RECEIVERS=3
installer update hfdl-observer --non-interactive --json
```

The receiver-count example applies to a saved Web-888 configuration. Set `hfdl-observer.SOURCE=passive` to stop Web-888 tuning and its outgoing feeds. The saved profile preserves settings. Container replacement starts a fresh activity display. Use ACARS Hub if you need stored message history.
