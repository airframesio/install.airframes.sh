# Read your own messages in ACARS Hub

Run these examples on the receiver. Use `./installer` when running from
a checkout. ACARS Hub and ACARS Router run in Docker and share the
`airframes` network. Neither needs a separate SDR.

## Start with xng and the viewer

```bash
installer detect
installer plan xng acarshub --app-method docker --modes '0=acars,1=vdl2'
installer xng acarshub --app-method docker --modes '0=acars,1=vdl2'
```

Replace the indices with your radio serials. If you only have one RTL-SDR,
pick `0=acars` or `0=vdl2`. Add HFDL on an HF-capable receiver. In the
terminal UI, select **xng** and **ACARS Hub** together and review the
assignments before installing. To add Hub to an existing xng station run
`installer plan reconfigure xng acarshub --app-method docker` and then
remove `plan` to apply.

xng 0.36.0 or newer sends a local copy of each ACARS, VDL2 and HFDL
message. The Airframes target keeps its own QUIC and fallback policy.
The installer preserves existing per-mode station settings and stops if
a custom destination would conflict. Other modes keep their own outputs.

## Add routing and deduplication

```bash
installer plan xng acars-router acarshub --app-method docker --modes '0=acars'
installer plan acars-router acarshub --app-method docker \
  --set acars-router.AR_SEND_UDP_HFDL=receiver.local:5556
```

When selected together, Router forwards to Hub over the Docker network.
You can add other UDP targets with `AR_SEND_UDP_ACARS`,
`AR_SEND_UDP_VDLM2` or `AR_SEND_UDP_HFDL` under `--set acars-router.KEY=value`.
Quote multiple `host:port` pairs joined by a semicolon. Only add recipients
you intend to share with. Avoid sending a second copy to Airframes when
the decoder already feeds it directly.

| Signal | Hub UDP input | Router UDP input on this host | Router TCP stream |
| --- | ---: | ---: | ---: |
| ACARS | 5550 | 25550 | 15550 |
| VDL2 | 5555 | 25555 | 15555 |
| HFDL | 5556 | 25556 | 15556 |

For an existing external decoder, install Hub alone and direct its native
JSON to the receiver's Hub UDP port. Router input mappings use loopback.
Hub's web UI and UDP listeners and Router's TCP streams are published on
the receiver. Keep them on a trusted network. A standalone install cannot
rewrite a decoder on a different machine.

## Use a classic decoder

```bash
installer plan dumpvdl2 acarshub --app-method docker --device RX01
installer plan dumphfdl acarshub --app-method docker --device RX02
installer plan acarsdec acarshub --method docker --app-method docker --device RX01
installer plan acarsdec acars-router acarshub --app-method docker --device RX01
```

Native dumpvdl2 and dumphfdl each receive an extra `--output`. Docker
acarsdec, dumpvdl2 and dumphfdl use their decoder binaries directly with
two outputs, bypassing the images' default bridge and its health check.
Use `docker logs airframes-dumpvdl2`, for example, to inspect reception.

The native acarsdec build has one UDP destination. Select Router too,
as in the last example, to forward its ACARS input to Airframes and Hub.
That path depends on Router. To disconnect it, rerun acarsdec setup
with its original settings and omit the apps before removing Router.
For VDL2 with simultaneous outputs, choose dumpvdl2 over vdlm2dec.

## Check reception and update

Open `http://localhost:8900` on the receiver or use its hostname from
another machine. Check the Hub status page and look for recent messages.
Check `installer status` separately for Airframes reception. A running
container alone does not confirm either destination received a message.

```bash
installer apps
installer update acarshub
installer update acars-router
```

Hub keeps the database in `/opt/airframes/config/apps/acarshub/data`.
During an upgrade the installer copies data out of a previous managed
container if that directory is missing. Back up the directory before
uninstalling, which removes the app's settings and database.

See the upstream [ACARS Hub connection formats](https://github.com/sdr-enthusiasts/docker-acarshub#connection-descriptor-format),
[ACARS Router settings](https://github.com/sdr-enthusiasts/acars_router),
[xng station example](https://github.com/airframesio/xng/blob/v0.43.2/contrib/station.example.toml)
and [acarsdec 4.6 outputs](https://github.com/f00b4r0/acarsdec/tree/v4.6).
