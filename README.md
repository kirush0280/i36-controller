# Tenda i36 Controller

[Русская версия (README.ru.md)](README.ru.md)

Lightweight, self-hosted controller, unified REST API, and dark-themed Web UI for **Tenda i36 (BE5010 Wi-Fi 7)** ceiling access points, written in **Rust**.

Manage multiple Tenda i36 access points from a single interface without needing SSH, Telnet, cloud accounts, or hardware controllers.

## Screenshots

### Table View & Traffic Statistics (EN)
![Table View and Traffic Statistics](docs/screenshots/dashboard-table-traffic.png)

### Card View (EN)
![Card View](docs/screenshots/dashboard-cards.png)

### Table View & RF Settings (RU)
![Russian UI and RF Settings](docs/screenshots/dashboard-ru-rf.png)

## Features

- **Single Pane of Glass** — monitor all access points in one place (Online/Offline, CPU, RAM, LAN link speed, LED status, client count, active SSIDs).
- **Card & Table Views + Custom Ordering** — switch between card grid and compact table views, reorder APs via drag-and-drop or buttons (persisted in SQLite).
- **Global Client Search** — view connected clients across all APs and bands (`2.4G` / `5G`) with signal strength (dBm), TX/RX rates, uptime, and one-click **Kick**.
- **Full AP Management**:
  - **Traffic Statistics** — per-SSID RX/TX counters with automatic MB/GB/TB formatting.
  - **SSID & Security** — manage all SSID slots on `2.4G` and `5G`, WPA2/WPA3, Wi-Fi 7 MLO, client isolation, guest mode.
  - **Radio / RF & RF Optimization** — channel, width, TX power, Beacon/DTIM/RTS/Fragment, min/kick RSSI, 5 GHz Priority, OFDMA, MU-MIMO, ATF, Wi-Fi 7 Preamble Puncturing.
  - **Spectrum Scan** — scan neighboring Wi-Fi networks on `2.4G` and `5G`.
  - **Seamless Roaming** — configure `802.11k / 11v / 11r` and RSSI steering thresholds.
  - **MAC Filter** — per-band allow/deny lists.
  - **QVLAN** — enable QVLAN, PVID, Management VLAN, and per-SSID VLAN IDs (`2.4G` / `5G`).
  - **Load Balance & Wi-Fi Schedule** — AP/Band load balancing and per-SSID operating schedules.
  - **Network Settings** — LAN DHCP/Static IP, gateway, DNS, device name, and Management IP.
  - **Tools & Maintenance** — ceiling LED on/off, Ping diagnostics, config backup (`APCfm.cfg`), Reboot (single & Reboot All), Scheduled Auto-Reboot, Time/NTP, CloudFi settings, Factory Reset, and Syslog viewer/clear.
  - **Firmware Version Badges & Auto-Update Check** — displays current firmware on every card/row and automatically checks both AP cloud and `tendacn.com` for newer versions.
- **Persistent Per-AP Sessions** — serialized per-AP requests with automatic re-login to prevent `Session expired` conflicts on GoAhead-http.
- **Multi-language UI** — live language switcher in the header (`EN` / `RU`) with external JSON translation files.

## Quick Start

### One-line Install (Linux / macOS)
```bash
curl -fsSL https://raw.githubusercontent.com/kirush0280/i36-controller/main/install.sh | bash
```
*(Installs Rust if missing, clones/updates the repo, builds the release binary, and on Linux under `root` automatically sets up and starts a `systemd` service.)*

### Docker / MikroTik Container (`linux/amd64` + `linux/arm64`)
Prebuilt multi-arch images are published automatically to GitHub Container Registry (`ghcr.io`):
```bash
docker run -d --name i36-controller \
  -p 8090:8090 \
  -v i36_data:/data \
  ghcr.io/kirush0280/i36-controller:latest
```

**MikroTik RouterOS (`/container`) example (ARM64 / RB5009 / RouterOS 7.25+):**
```routeros
/interface veth add name=veth-i36 address=172.18.0.4/24 gateway=172.18.0.1
/interface bridge port add bridge=bridge-oc interface=veth-i36
/ip firewall nat add chain=srcnat action=masquerade src-address=172.18.0.4 dst-address=192.168.100.0/24 comment="i36-controller to LAN"
/container add remote-image=ghcr.io/kirush0280/i36-controller:latest \
  interface=veth-i36 root-dir=/usb2/containers/i36-controller/image \
  mount=/usb2/containers/i36-controller/data:/data:rw \
  logging=yes start-on-boot=yes name=i36-controller
/container start [find name=i36-controller]
```

### Manual Build & Run
```bash
git clone https://github.com/kirush0280/i36-controller.git
cd i36-controller
cargo build --release
./target/release/i36-controller
```

By default, the server listens on `http://127.0.0.1:8090` and stores AP credentials locally in `i36_controller.db` (SQLite).

### Environment Variables
| Variable | Default | Description |
| :--- | :--- | :--- |
| `I36_BIND` | `127.0.0.1:8090` | Listen address and port (e.g. `0.0.0.0:8090` or `192.168.100.28:8090`) |
| `I36_DB_PATH` | `i36_controller.db` | Path to the SQLite database file |

Example:
```bash
I36_BIND=0.0.0.0:8090 ./target/release/i36-controller
```

## REST API Overview

- `GET /api/aps` — list all APs with latest cached snapshots
- `POST /api/aps` — add an AP (`{ name, description, host, password }`)
- `PATCH /api/aps/{id}` — update AP metadata/credentials
- `DELETE /api/aps/{id}` — remove an AP
- `POST /api/aps/reorder` — save AP display order (`{ ids: [1, 2, 3] }`)
- `POST /api/aps/{id}/refresh` — poll AP immediately
- `GET /api/clients` — list all clients across all APs
- `POST /api/aps/{id}/kick` — disconnect a client (`{ radio, ssid_index, mac }`)
- `GET / POST /api/aps/{id}/ssid` — get/update SSID & security
- `POST /api/aps/{id}/radio` — update RF settings
- `GET /api/aps/{id}/scan?radio=2.4G|5G` — scan neighboring Wi-Fi networks
- `GET / POST /api/aps/{id}/roaming` — get/update 802.11k/v/r roaming
- `GET / POST /api/aps/{id}/mac-filter` — get/update MAC filter
- `GET / POST /api/aps/{id}/network` — get/update LAN & Management IP
- `POST /api/aps/{id}/led` — toggle AP LED (`{ on: true|false }`)
- `POST /api/aps/{id}/ping` — run ping from the AP (`{ target: "8.8.8.8" }`)
- `POST /api/aps/{id}/reboot` — reboot the AP
- `GET / DELETE /api/aps/{id}/logs` — read or clear AP syslog
- `GET /api/aps/{id}/backup` — download AP config backup (`APCfm.cfg`)
- `GET /api/locales` & `GET /api/locales/{code}` — list and fetch UI translations

## Contributing Translations

UI translations live in [`web/locales/`](web/locales/) as plain JSON files (`en.json`, `ru.json`).

To add a new language:
1. Copy `web/locales/en.json` to `web/locales/<code>.json` (e.g. `de.json`).
2. Update `_meta.code` and `_meta.name`, then translate the string values.
3. Restart or reload — the controller automatically discovers any `.json` file in `web/locales/` and adds it to the header language switcher.
4. Open a Pull Request!

## License

MIT
