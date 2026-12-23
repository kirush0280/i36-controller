# Tenda i36 Controller

[English version (README.md)](README.md)

Лёгкий self-hosted контроллер, единый REST API и веб-интерфейс для потолочных точек доступа **Tenda i36 (BE5010 Wi-Fi 7)**, написанный на **Rust**.

Позволяет управлять парком антенн Tenda i36 из одного окна — без SSH, Telnet, облачных аккаунтов и аппаратных контроллеров.

## Скриншоты

### Табличный вид и настройки RF (RU)
![Табличный вид и настройки RF](docs/screenshots/dashboard-ru-rf.png)

### Табличный вид и статистика трафика (EN)
![Табличный вид и трафик](docs/screenshots/dashboard-table-traffic.png)

### Карточный вид (EN)
![Карточный вид](docs/screenshots/dashboard-cards.png)

## Возможности

- **Единый дашборд** — все антенны на одном экране (Online/Offline, CPU, RAM, скорость порта LAN0, статус LED, количество клиентов, активные SSID).
- **Карточки / Таблица + свой порядок** — переключение между карточным и табличным видом, сортировка антенн перетаскиванием (Drag & Drop) или кнопками (порядок сохраняется в SQLite).
- **Общий поиск клиентов** — сводная таблица всех подключённых устройств по всем антеннам и диапазонам (`2.4G` / `5G`) с уровнем сигнала (dBm), скоростью TX/RX, аптаймом и кнопкой **Kick**.
- **Полное управление антеннами**:
  - **Трафик** — статистика RX/TX по каждому SSID с автоматической конвертацией в `MB` / `GB` / `TB`.
  - **SSID и безопасность** — управление всеми слотами SSID на `2.4G` и `5G`, шифрование WPA2/WPA3, Wi-Fi 7 MLO, изоляция клиентов, гостевая сеть.
  - **Радио / RF и RF-оптимизация** — канал, ширина, мощность, Beacon/DTIM/RTS/Fragment, мин./кик RSSI, приоритет 5 GHz, OFDMA, MU-MIMO, ATF, Wi-Fi 7 Preamble Puncturing.
  - **Сканер эфира** — поиск соседних Wi-Fi точек в `2.4G` и `5G`.
  - **Роуминг** — настройка `802.11k / 11v / 11r` и порогов RSSI (Band / AP Steering).
  - **MAC-фильтр** — чёрный и белый списки MAC-адресов по диапазонам.
  - **QVLAN** — включение QVLAN, PVID, Management VLAN и VLAN ID на каждый SSID (`2.4G` / `5G`).
  - **Балансировка и расписание Wi-Fi** — балансировка между AP/диапазонами и расписание работы по каждому SSID.
  - **Сеть** — LAN DHCP/Static IP, шлюз, DNS, имя устройства и Management IP.
  - **Инструменты** — потолочный LED, Ping-диагностика, скачивание бэкапа (`APCfm.cfg`), перезагрузка (одной или всех точек сразу), авто-перезагрузка по расписанию, Время/NTP, CloudFi, сброс к заводским и Syslog.
  - **Бейджи прошивки и автопроверка обновлений** — отображение текущей прошивки на каждой карточке/строке и автоматическая проверка новых версий.
- **Устойчивые сессии** — постоянная сессия и очередь запросов на каждую антенну с авто-перелогином, чтобы избегать `Session expired` на `GoAhead-http`.
- **Мультиязычность** — переключение языка в шапке (`Русский` / `English`) и вынесенные в отдельные JSON-файлы переводы.

## Быстрый старт

### Установка одной строкой (Linux / macOS)
```bash
curl -fsSL https://raw.githubusercontent.com/kirush0280/i36-controller/main/install.sh | bash
```
*(Скрипт сам проверит/поставит Rust, скачает или обновит репозиторий, соберёт release-бинарник, а на Linux под `root` автоматически создаст и запустит `systemd`-сервис.)*

### Docker / Контейнер для MikroTik (`linux/amd64` + `linux/arm64`)
Готовые мультиархитектурные образы автоматически собираются в GitHub Container Registry (`ghcr.io`):
```bash
docker run -d --name i36-controller \
  -p 8090:8090 \
  -v i36_data:/data \
  ghcr.io/kirush0280/i36-controller:latest
```

**Пример запуска на MikroTik RouterOS (`/container`, ARM64 / RB5009 / RouterOS 7.25+):**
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

### Ручная сборка и запуск
```bash
git clone https://github.com/kirush0280/i36-controller.git
cd i36-controller
cargo build --release
./target/release/i36-controller
```

По умолчанию сервер запускается на `http://127.0.0.1:8090` и хранит список антенн и пароли локально в SQLite (`i36_controller.db`).

### Переменные окружения
| Переменная | По умолчанию | Описание |
| :--- | :--- | :--- |
| `I36_BIND` | `127.0.0.1:8090` | Адрес и порт сервера (например `0.0.0.0:8090` или `192.168.100.28:8090`) |
| `I36_DB_PATH` | `i36_controller.db` | Путь к файлу базы данных SQLite |

Пример запуска по локальной сети:
```bash
I36_BIND=0.0.0.0:8090 ./target/release/i36-controller
```

## REST API

- `GET /api/aps` — список всех антенн с последними снапшотами
- `POST /api/aps` — добавить антенну (`{ name, description, host, password }`)
- `PATCH /api/aps/{id}` — изменить название, описание, IP или пароль
- `DELETE /api/aps/{id}` — удалить антенну
- `POST /api/aps/reorder` — сохранить порядок антенн (`{ ids: [1, 2, 3] }`)
- `POST /api/aps/{id}/refresh` — принудительно опросить антенну
- `GET /api/clients` — общий список клиентов со всех антенн
- `POST /api/aps/{id}/kick` — отключить клиента (`{ radio, ssid_index, mac }`)
- `GET / POST /api/aps/{id}/ssid` — получить/сохранить настройки SSID и безопасности
- `POST /api/aps/{id}/radio` — применить настройки RF
- `GET /api/aps/{id}/scan?radio=2.4G|5G` — сканировать соседние Wi-Fi сети
- `GET / POST /api/aps/{id}/roaming` — получить/сохранить настройки 802.11k/v/r
- `GET / POST /api/aps/{id}/mac-filter` — получить/сохранить MAC-фильтр
- `GET / POST /api/aps/{id}/network` — получить/сохранить настройки LAN и Management IP
- `POST /api/aps/{id}/led` — вкл/выкл LED (`{ on: true|false }`)
- `POST /api/aps/{id}/ping` — выполнить ping с антенны (`{ target: "8.8.8.8" }`)
- `POST /api/aps/{id}/reboot` — перезагрузить антенну
- `GET / DELETE /api/aps/{id}/logs` — загрузить или очистить Syslog
- `GET /api/aps/{id}/backup` — скачать бэкап конфигурации (`APCfm.cfg`)
- `GET /api/locales` и `GET /api/locales/{code}` — список и загрузка файлов локализации

## Как добавить или поправить перевод

Все переводы интерфейса лежат в папке [`web/locales/`](web/locales/) в виде обычных JSON-файлов (`ru.json`, `en.json`).

Чтобы добавить новый язык:
1. Скопируйте `web/locales/en.json` в `web/locales/<код>.json` (например `uk.json` или `de.json`).
2. Обновите `_meta.code` и `_meta.name` и переведите значения ключей.
3. Обновите страницу — контроллер автоматически подхватывает все `.json` файлы из `web/locales/` и добавляет их в переключатель языка в шапке.
4. Откройте Pull Request!

## Лицензия

MIT
