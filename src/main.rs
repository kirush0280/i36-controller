mod db;
mod tenda;

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Json, Response},
    routing::{get, patch, post},
    Router,
};
use chrono::Local;
use db::{ApPublic, ApRecord, CreateApInput, Database, DbError, UpdateApInput};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tenda::{
    ApSnapshot, ChannelLoadRow, CloudFiConfig, FirmwareUpdateInfo, LoadBalanceConfig,
    MacFilterConfig, NeighborAp, NetworkConfig, PingResult, QvlanConfig, RfOptimizeConfig,
    RoamingConfig, ScheduleRebootConfig, SysLogEntry, TendaError, TendaI36Client, TimeConfig,
    UpdateNetworkInput, UpdateRadioInput, UpdateSsidInput, WifiClient, WifiScheduleEntry,
};
use tokio::sync::{Mutex, RwLock};
use tracing::{error, info, warn};

const INDEX_HTML: &str = include_str!("../web/index.html");
const LOCALE_RU: &str = include_str!("../web/locales/ru.json");
const LOCALE_EN: &str = include_str!("../web/locales/en.json");

#[derive(Debug, Serialize)]
struct LocaleMeta {
    code: String,
    name: String,
    flag: String,
}

const TENDA_FW_HELP_URL: &str = "https://www.tendacn.com/product/help/i36";

#[derive(Debug, Clone, Serialize)]
struct OfficialFirmwareInfo {
    version: String,
    checked_at: String,
    download_url: String,
}

#[derive(Clone)]
struct AppState {
    db: Database,
    snapshots: Arc<RwLock<HashMap<i64, ApSnapshot>>>,
    clients: Arc<RwLock<HashMap<i64, Arc<Mutex<TendaI36Client>>>>>,
    official_fw: Arc<RwLock<Option<OfficialFirmwareInfo>>>,
}

impl AppState {
    async fn client_for(&self, ap: &ApRecord) -> Result<Arc<Mutex<TendaI36Client>>, TendaError> {
        {
            let map = self.clients.read().await;
            if let Some(c) = map.get(&ap.id) {
                return Ok(c.clone());
            }
        }
        let client = Arc::new(Mutex::new(TendaI36Client::new(&ap.host, &ap.password)?));
        let mut map = self.clients.write().await;
        Ok(map.entry(ap.id).or_insert_with(|| client.clone()).clone())
    }

    async fn drop_client(&self, id: i64) {
        self.clients.write().await.remove(&id);
    }
}

#[derive(Debug, Serialize)]
struct ApWithSnapshot {
    #[serde(flatten)]
    ap: ApPublic,
    snapshot: Option<ApSnapshot>,
}

#[derive(Debug, Serialize)]
struct GlobalClientRow {
    ap_id: i64,
    ap_name: String,
    ap_host: String,
    #[serde(flatten)]
    client: WifiClient,
}

#[derive(Debug, Deserialize)]
struct SsidQuery {
    radio: String,
    #[serde(default = "default_ssid_index")]
    ssid_index: String,
}

#[derive(Debug, Deserialize)]
struct RadioQuery {
    radio: String,
}

fn default_ssid_index() -> String {
    "0".to_string()
}

#[derive(Debug, Deserialize)]
struct KickInput {
    radio: String,
    #[serde(default = "default_ssid_index")]
    ssid_index: String,
    mac: String,
}

#[derive(Debug, Deserialize)]
struct LedInput {
    on: bool,
}

#[derive(Debug, Deserialize)]
struct PingInput {
    target: String,
}

#[derive(Debug, Deserialize)]
struct ReorderInput {
    ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
struct UpdateWifiScheduleInput {
    radio: String,
    #[serde(flatten)]
    entry: WifiScheduleEntry,
}

#[derive(Debug, Deserialize)]
struct ClientNoteInput {
    mac: String,
    description: String,
}

#[derive(Debug, Deserialize)]
struct BulkLedInput {
    ap_ids: Vec<i64>,
    on: bool,
}

#[derive(Debug, Deserialize)]
struct BulkSsidInput {
    ap_ids: Vec<i64>,
    #[serde(flatten)]
    ssid: UpdateSsidInput,
}

#[derive(Debug, Deserialize)]
struct BulkRoamingInput {
    ap_ids: Vec<i64>,
    #[serde(flatten)]
    roaming: RoamingConfig,
}

#[derive(Debug, Serialize)]
struct BulkResultRow {
    id: i64,
    name: String,
    ok: bool,
    error: Option<String>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "i36_controller=info".into()),
        )
        .init();

    let db_path = std::env::var("I36_DB_PATH").unwrap_or_else(|_| "i36_controller.db".to_string());
    let bind_addr =
        std::env::var("I36_BIND").unwrap_or_else(|_| "127.0.0.1:8090".to_string());

    let db = Database::open(&db_path).expect("failed to open SQLite database");
    let snapshots = Arc::new(RwLock::new(HashMap::new()));
    let clients = Arc::new(RwLock::new(HashMap::new()));
    let official_fw = Arc::new(RwLock::new(None));
    let state = AppState {
        db,
        snapshots,
        clients,
        official_fw,
    };

    // Background firmware checker (on startup + every 6 hours)
    let fw_state = state.clone();
    tokio::spawn(async move {
        refresh_official_firmware(&fw_state).await;
        let mut interval = tokio::time::interval(Duration::from_secs(6 * 3600));
        loop {
            interval.tick().await;
            refresh_official_firmware(&fw_state).await;
        }
    });

    let poller_state = state.clone();
    tokio::spawn(async move {
        poll_all_aps(&poller_state).await;
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        interval.tick().await;
        loop {
            interval.tick().await;
            poll_all_aps(&poller_state).await;
        }
    });

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/api/locales", get(list_locales))
        .route("/api/locales/{code}", get(get_locale))
        .route("/api/firmware/check", post(check_firmware_now))
        .route("/api/aps", get(list_aps).post(create_ap))
        .route("/api/aps/reorder", post(reorder_aps))
        .route("/api/aps/reboot-all", post(reboot_all_aps))
        .route("/api/aps/{id}", patch(update_ap).delete(delete_ap))
        .route("/api/aps/{id}/refresh", post(refresh_ap))
        .route("/api/aps/{id}/kick", post(kick_client))
        .route("/api/aps/{id}/ssid", get(get_ssid).post(update_ssid))
        .route("/api/aps/{id}/radio", post(update_radio))
        .route("/api/aps/{id}/rf-optimize", get(get_rf_optimize).post(update_rf_optimize))
        .route("/api/aps/{id}/qvlan", get(get_qvlan).post(update_qvlan))
        .route("/api/aps/{id}/load-balance", get(get_load_balance).post(update_load_balance))
        .route("/api/aps/{id}/wifi-schedule", get(get_wifi_schedule).post(update_wifi_schedule))
        .route("/api/aps/{id}/schedule-reboot", get(get_schedule_reboot).post(update_schedule_reboot))
        .route("/api/aps/{id}/time", get(get_time_info).post(update_time_info))
        .route("/api/aps/{id}/cloudfi", get(get_cloudfi).post(update_cloudfi))
        .route("/api/aps/{id}/network", get(get_network).post(update_network))
        .route("/api/aps/{id}/roaming", get(get_roaming).post(update_roaming))
        .route("/api/aps/{id}/mac-filter", get(get_mac_filter).post(update_mac_filter))
        .route("/api/aps/{id}/scan", get(scan_neighbors))
        .route("/api/aps/{id}/channel-analysis", get(channel_analysis))
        .route("/api/bulk/led", post(bulk_led))
        .route("/api/bulk/ssid", post(bulk_ssid))
        .route("/api/bulk/roaming", post(bulk_roaming))
        .route("/api/aps/{id}/led", post(set_led))
        .route("/api/aps/{id}/reboot", post(reboot_ap))
        .route("/api/aps/{id}/factory-reset", post(factory_reset_ap))
        .route("/api/aps/{id}/ping", post(ping_from_ap))
        .route("/api/aps/{id}/logs", get(get_logs).delete(clear_logs))
        .route("/api/aps/{id}/backup", get(download_backup))
        .route("/api/clients", get(list_all_clients))
        .route("/api/clients/description", post(set_client_description))
        .with_state(state);

    info!("i36-controller listening on http://{bind_addr}");
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("failed to bind address");
    axum::serve(listener, app).await.expect("server failed");
}

async fn poll_all_aps(state: &AppState) {
    let aps = match state.db.list_aps() {
        Ok(list) => list,
        Err(e) => {
            error!("Failed to list APs for polling: {e}");
            return;
        }
    };

    let mut handles = Vec::with_capacity(aps.len());
    for ap in aps {
        let state = state.clone();
        handles.push(tokio::spawn(async move {
            let snap = poll_single_ap(&state, &ap).await;
            state.snapshots.write().await.insert(ap.id, snap);
        }));
    }
    for h in handles {
        let _ = h.await;
    }
}

async fn poll_single_ap(state: &AppState, ap: &ApRecord) -> ApSnapshot {
    match state.client_for(ap).await {
        Ok(mutex) => {
            let client = mutex.lock().await;
            match client.fetch_snapshot().await {
                Ok(snap) => snap,
                Err(e) => {
                    warn!("Poll failed for {} ({}): {e}", ap.name, ap.host);
                    offline_snapshot(e.to_string())
                }
            }
        }
        Err(e) => offline_snapshot(e.to_string()),
    }
}

fn offline_snapshot(err: String) -> ApSnapshot {
    ApSnapshot {
        online: false,
        fetched_at: Local::now().to_rfc3339(),
        error: Some(err),
        sys: None,
        lan: None,
        manage_ip: None,
        led_on: None,
        ap_cloud_new_version: None,
        firmware_update: None,
        client_count: 0,
        radios: Vec::new(),
        clients: Vec::new(),
        traffic: Vec::new(),
    }
}

fn parse_fw_version(v: &str) -> Option<Vec<u64>> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in v.chars() {
        if ch.is_ascii_digit() {
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse::<u64>() {
                nums.push(n);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        if let Ok(n) = cur.parse::<u64>() {
            nums.push(n);
        }
    }
    if nums.len() >= 3 {
        Some(nums)
    } else {
        None
    }
}

fn is_newer_version(candidate: &str, current: &str) -> bool {
    match (parse_fw_version(candidate), parse_fw_version(current)) {
        (Some(cand), Some(curr)) => cand > curr,
        _ => false,
    }
}

fn extract_latest_tenda_version(html: &str) -> Option<String> {
    let bytes = html.as_bytes();
    let mut best: Option<(Vec<u64>, String)> = None;
    let mut i = 0;
    while i < bytes.len() {
        if (bytes[i] == b'V' || bytes[i] == b'v')
            && i + 1 < bytes.len()
            && bytes[i + 1].is_ascii_digit()
        {
            let start = i;
            let mut j = i + 1;
            let mut dots = 0;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                if bytes[j] == b'.' {
                    dots += 1;
                }
                j += 1;
            }
            if dots >= 2 && j < bytes.len() && bytes[j] == b'(' {
                let mut k = j + 1;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > j + 1 && k < bytes.len() && bytes[k] == b')' {
                    let raw = format!("V{}", &html[start + 1..=k]);
                    if let Some(parsed) = parse_fw_version(&raw) {
                        if best.as_ref().map(|(b, _)| parsed > *b).unwrap_or(true) {
                            best = Some((parsed, raw));
                        }
                    }
                    i = k + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    best.map(|(_, s)| s)
}

async fn refresh_official_firmware(state: &AppState) -> Option<OfficialFirmwareInfo> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;
    match client.get(TENDA_FW_HELP_URL).send().await {
        Ok(resp) => {
            if let Ok(html) = resp.text().await {
                if let Some(version) = extract_latest_tenda_version(&html) {
                    info!("Latest official Tenda i36 firmware on tendacn.com: {version}");
                    let info = OfficialFirmwareInfo {
                        version,
                        checked_at: Local::now().to_rfc3339(),
                        download_url: TENDA_FW_HELP_URL.to_string(),
                    };
                    *state.official_fw.write().await = Some(info.clone());
                    return Some(info);
                }
            }
        }
        Err(e) => warn!("Failed to check official Tenda firmware: {e}"),
    }
    state.official_fw.read().await.clone()
}

fn enrich_snapshot_with_fw(
    mut snap: ApSnapshot,
    official: &Option<OfficialFirmwareInfo>,
) -> ApSnapshot {
    let current = match snap.sys.as_ref().map(|s| s.software_version.as_str()) {
        Some(v) if !v.is_empty() => v,
        _ => return snap,
    };

    let mut latest: Option<String> = None;
    let mut source: Option<String> = None;
    let mut download_url: Option<String> = None;

    if let Some(off) = official {
        latest = Some(off.version.clone());
        source = Some("tendacn.com".to_string());
        download_url = Some(off.download_url.clone());
    }

    if let Some(cloud_v) = &snap.ap_cloud_new_version {
        let pick_cloud = latest
            .as_ref()
            .map(|l| is_newer_version(cloud_v, l))
            .unwrap_or(true);
        if pick_cloud {
            latest = Some(cloud_v.clone());
            source = Some("ap-cloud".to_string());
        }
    }

    let update_available = latest
        .as_ref()
        .map(|l| is_newer_version(l, current))
        .unwrap_or(false);

    snap.firmware_update = Some(FirmwareUpdateInfo {
        latest_version: latest,
        update_available,
        source,
        download_url,
    });
    snap
}

async fn check_firmware_now(
    State(state): State<AppState>,
) -> Json<Value> {
    let info = refresh_official_firmware(&state).await;
    Json(json!({ "official": info }))
}

async fn serve_index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn list_locales() -> Json<Vec<LocaleMeta>> {
    let mut map: HashMap<String, (String, String)> = HashMap::new();
    map.insert("ru".to_string(), ("Русский".to_string(), "🇷🇺".to_string()));
    map.insert("en".to_string(), ("English".to_string(), "🇬🇧".to_string()));

    if let Ok(entries) = std::fs::read_dir("web/locales") {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Ok(raw) = std::fs::read_to_string(&path) {
                        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                            let name = val
                                .get("_meta")
                                .and_then(|m| m.get("name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(stem)
                                .to_string();
                            let flag = val
                                .get("_meta")
                                .and_then(|m| m.get("flag"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("🌐")
                                .to_string();
                            map.insert(stem.to_string(), (name, flag));
                        }
                    }
                }
            }
        }
    }

    let mut list: Vec<LocaleMeta> = map
        .into_iter()
        .map(|(code, (name, flag))| LocaleMeta { code, name, flag })
        .collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    Json(list)
}

async fn get_locale(Path(code): Path<String>) -> Result<Json<Value>, ApiError> {
    if !code
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(ApiError::BadRequest("invalid locale code".into()));
    }

    let disk_path = format!("web/locales/{code}.json");
    if let Ok(raw) = std::fs::read_to_string(&disk_path) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            return Ok(Json(val));
        }
    }

    let embedded = match code.as_str() {
        "ru" => Some(LOCALE_RU),
        "en" => Some(LOCALE_EN),
        _ => None,
    };
    if let Some(raw) = embedded {
        let val: Value = serde_json::from_str(raw)
            .map_err(|e| ApiError::Internal(format!("locale parse error: {e}")))?;
        return Ok(Json(val));
    }

    Err(ApiError::NotFound)
}

async fn list_aps(State(state): State<AppState>) -> Result<Json<Vec<ApWithSnapshot>>, ApiError> {
    let aps = state.db.list_aps()?;
    let notes = state.db.list_client_notes().unwrap_or_default();
    let snaps = state.snapshots.read().await;
    let official = state.official_fw.read().await.clone();
    let out = aps
        .into_iter()
        .map(|ap| {
            let snap = snaps.get(&ap.id).cloned().map(|mut s| {
                for c in &mut s.clients {
                    if let Some(d) = notes.get(&c.mac.to_uppercase()) {
                        c.description = d.clone();
                    }
                }
                enrich_snapshot_with_fw(s, &official)
            });
            ApWithSnapshot {
                ap: ApPublic::from(&ap),
                snapshot: snap,
            }
        })
        .collect();
    Ok(Json(out))
}

async fn create_ap(
    State(state): State<AppState>,
    Json(input): Json<CreateApInput>,
) -> Result<(StatusCode, Json<ApWithSnapshot>), ApiError> {
    if input.name.trim().is_empty() || input.host.trim().is_empty() {
        return Err(ApiError::BadRequest("name and host are required".into()));
    }
    let ap = state.db.create_ap(input)?;
    let snap = poll_single_ap(&state, &ap).await;
    state.snapshots.write().await.insert(ap.id, snap.clone());
    Ok((
        StatusCode::CREATED,
        Json(ApWithSnapshot {
            ap: ApPublic::from(&ap),
            snapshot: Some(snap),
        }),
    ))
}

async fn update_ap(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateApInput>,
) -> Result<Json<ApWithSnapshot>, ApiError> {
    let ap = state.db.update_ap(id, input)?;
    state.drop_client(id).await;
    let snap = poll_single_ap(&state, &ap).await;
    state.snapshots.write().await.insert(ap.id, snap.clone());
    Ok(Json(ApWithSnapshot {
        ap: ApPublic::from(&ap),
        snapshot: Some(snap),
    }))
}

async fn delete_ap(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    state.db.delete_ap(id)?;
    state.drop_client(id).await;
    state.snapshots.write().await.remove(&id);
    Ok(StatusCode::NO_CONTENT)
}

async fn reorder_aps(
    State(state): State<AppState>,
    Json(input): Json<ReorderInput>,
) -> Result<StatusCode, ApiError> {
    state.db.reorder_aps(&input.ids)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn refresh_ap(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<ApWithSnapshot>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let snap = poll_single_ap(&state, &ap).await;
    state.snapshots.write().await.insert(ap.id, snap.clone());
    Ok(Json(ApWithSnapshot {
        ap: ApPublic::from(&ap),
        snapshot: Some(snap),
    }))
}

async fn kick_client(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<KickInput>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let res = {
        let client = mutex.lock().await;
        client
            .kick_client(&input.radio, &input.ssid_index, &input.mac)
            .await?
    };
    info!(
        "Kick {} on {} ({}): {}",
        input.mac, ap.name, input.radio, res
    );
    // Give the AP's Wi-Fi driver a moment to drop the STA before re-polling
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let snap = poll_single_ap(&state, &ap).await;
    state.snapshots.write().await.insert(ap.id, snap);
    Ok(Json(res))
}

async fn get_ssid(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<SsidQuery>,
) -> Result<Json<tenda::SsidDetail>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    let detail = client.get_ssid_detail(&q.radio, &q.ssid_index).await?;
    Ok(Json(detail))
}

async fn update_ssid(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateSsidInput>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let res = {
        let client = mutex.lock().await;
        client.update_ssid(&input).await?
    };
    let snap = poll_single_ap(&state, &ap).await;
    state.snapshots.write().await.insert(ap.id, snap);
    Ok(Json(res))
}

async fn update_radio(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateRadioInput>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let res = {
        let client = mutex.lock().await;
        client.update_radio(&input).await?
    };
    let snap = poll_single_ap(&state, &ap).await;
    state.snapshots.write().await.insert(ap.id, snap);
    Ok(Json(res))
}

async fn get_network(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<NetworkConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_network().await?))
}

async fn update_network(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateNetworkInput>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    let res = client.update_network(&input).await?;
    Ok(Json(res))
}

async fn get_roaming(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<RoamingConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_roaming().await?))
}

async fn update_roaming(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<RoamingConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_roaming(&input).await?))
}

async fn get_mac_filter(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<SsidQuery>,
) -> Result<Json<MacFilterConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_mac_filter(&q.radio, &q.ssid_index).await?))
}

async fn update_mac_filter(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<MacFilterConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_mac_filter(&input).await?))
}

async fn scan_neighbors(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<RadioQuery>,
) -> Result<Json<Vec<NeighborAp>>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.scan_neighbors(&q.radio).await?))
}

async fn channel_analysis(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<RadioQuery>,
) -> Result<Json<Vec<ChannelLoadRow>>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.analyze_channels(&q.radio).await?))
}

async fn bulk_led(
    State(state): State<AppState>,
    Json(input): Json<BulkLedInput>,
) -> Result<Json<Vec<BulkResultRow>>, ApiError> {
    let mut results = Vec::new();
    for id in input.ap_ids {
        match state.db.get_ap(id) {
            Ok(ap) => {
                let res = match state.client_for(&ap).await {
                    Ok(m) => {
                        let c = m.lock().await;
                        c.set_led(input.on).await
                    }
                    Err(e) => Err(e),
                };
                match res {
                    Ok(_) => {
                        let snap = poll_single_ap(&state, &ap).await;
                        state.snapshots.write().await.insert(ap.id, snap);
                        results.push(BulkResultRow {
                            id: ap.id,
                            name: ap.name,
                            ok: true,
                            error: None,
                        });
                    }
                    Err(e) => results.push(BulkResultRow {
                        id: ap.id,
                        name: ap.name,
                        ok: false,
                        error: Some(e.to_string()),
                    }),
                }
            }
            Err(e) => results.push(BulkResultRow {
                id,
                name: format!("#{id}"),
                ok: false,
                error: Some(e.to_string()),
            }),
        }
    }
    Ok(Json(results))
}

async fn bulk_ssid(
    State(state): State<AppState>,
    Json(input): Json<BulkSsidInput>,
) -> Result<Json<Vec<BulkResultRow>>, ApiError> {
    let mut results = Vec::new();
    for id in input.ap_ids {
        match state.db.get_ap(id) {
            Ok(ap) => {
                let res = match state.client_for(&ap).await {
                    Ok(m) => {
                        let c = m.lock().await;
                        c.update_ssid(&input.ssid).await
                    }
                    Err(e) => Err(e),
                };
                match res {
                    Ok(_) => {
                        let snap = poll_single_ap(&state, &ap).await;
                        state.snapshots.write().await.insert(ap.id, snap);
                        results.push(BulkResultRow {
                            id: ap.id,
                            name: ap.name,
                            ok: true,
                            error: None,
                        });
                    }
                    Err(e) => results.push(BulkResultRow {
                        id: ap.id,
                        name: ap.name,
                        ok: false,
                        error: Some(e.to_string()),
                    }),
                }
            }
            Err(e) => results.push(BulkResultRow {
                id,
                name: format!("#{id}"),
                ok: false,
                error: Some(e.to_string()),
            }),
        }
    }
    Ok(Json(results))
}

async fn bulk_roaming(
    State(state): State<AppState>,
    Json(input): Json<BulkRoamingInput>,
) -> Result<Json<Vec<BulkResultRow>>, ApiError> {
    let mut results = Vec::new();
    for id in input.ap_ids {
        match state.db.get_ap(id) {
            Ok(ap) => {
                let res = match state.client_for(&ap).await {
                    Ok(m) => {
                        let c = m.lock().await;
                        c.update_roaming(&input.roaming).await
                    }
                    Err(e) => Err(e),
                };
                match res {
                    Ok(_) => results.push(BulkResultRow {
                        id: ap.id,
                        name: ap.name,
                        ok: true,
                        error: None,
                    }),
                    Err(e) => results.push(BulkResultRow {
                        id: ap.id,
                        name: ap.name,
                        ok: false,
                        error: Some(e.to_string()),
                    }),
                }
            }
            Err(e) => results.push(BulkResultRow {
                id,
                name: format!("#{id}"),
                ok: false,
                error: Some(e.to_string()),
            }),
        }
    }
    Ok(Json(results))
}

async fn set_led(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<LedInput>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let res = {
        let client = mutex.lock().await;
        client.set_led(input.on).await?
    };
    let snap = poll_single_ap(&state, &ap).await;
    state.snapshots.write().await.insert(ap.id, snap);
    Ok(Json(res))
}

async fn reboot_ap(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.reboot().await?))
}

async fn reboot_all_aps(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let aps = state.db.list_aps()?;
    let mut results = Vec::new();
    for ap in aps {
        let ok = match state.client_for(&ap).await {
            Ok(mutex) => {
                let client = mutex.lock().await;
                client.reboot().await.is_ok()
            }
            Err(_) => false,
        };
        results.push(json!({ "id": ap.id, "name": ap.name, "ok": ok }));
    }
    Ok(Json(json!({ "results": results })))
}

async fn factory_reset_ap(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.factory_reset().await?))
}

async fn get_rf_optimize(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<RadioQuery>,
) -> Result<Json<RfOptimizeConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_rf_optimize(&q.radio).await?))
}

async fn update_rf_optimize(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<RfOptimizeConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_rf_optimize(&input).await?))
}

async fn get_qvlan(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<QvlanConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_qvlan().await?))
}

async fn update_qvlan(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<QvlanConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_qvlan(&input).await?))
}

async fn get_load_balance(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<LoadBalanceConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_load_balance().await?))
}

async fn update_load_balance(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<LoadBalanceConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_load_balance(&input).await?))
}

async fn get_wifi_schedule(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<RadioQuery>,
) -> Result<Json<Vec<WifiScheduleEntry>>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_wifi_schedule(&q.radio).await?))
}

async fn update_wifi_schedule(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateWifiScheduleInput>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_wifi_schedule(&input.radio, &input.entry).await?))
}

async fn get_schedule_reboot(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<ScheduleRebootConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_schedule_reboot().await?))
}

async fn update_schedule_reboot(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<ScheduleRebootConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_schedule_reboot(&input).await?))
}

async fn get_time_info(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<TimeConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_time_info().await?))
}

async fn update_time_info(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<TimeConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_time_info(&input).await?))
}

async fn get_cloudfi(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<CloudFiConfig>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_cloudfi().await?))
}

async fn update_cloudfi(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<CloudFiConfig>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.update_cloudfi(&input).await?))
}

async fn ping_from_ap(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<PingInput>,
) -> Result<Json<Vec<PingResult>>, ApiError> {
    if input.target.trim().is_empty() {
        return Err(ApiError::BadRequest("target is required".into()));
    }
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.ping(input.target.trim()).await?))
}

async fn get_logs(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<SysLogEntry>>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.get_logs().await?))
}

async fn clear_logs(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    Ok(Json(client.clear_logs().await?))
}

async fn download_backup(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let ap = state.db.get_ap(id)?;
    let mutex = state.client_for(&ap).await?;
    let client = mutex.lock().await;
    let bytes = client.download_backup().await?;
    let safe_name: String = ap
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let disp = format!("attachment; filename=\"i36_{safe_name}_APCfm.cfg\"");
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_DISPOSITION, disp),
        ],
        bytes,
    )
        .into_response())
}

async fn list_all_clients(
    State(state): State<AppState>,
) -> Result<Json<Vec<GlobalClientRow>>, ApiError> {
    let aps = state.db.list_aps()?;
    let notes = state.db.list_client_notes().unwrap_or_default();
    let snaps = state.snapshots.read().await;
    let mut rows = Vec::new();
    for ap in aps {
        if let Some(snap) = snaps.get(&ap.id) {
            for c in &snap.clients {
                let mut client = c.clone();
                if let Some(d) = notes.get(&client.mac.to_uppercase()) {
                    client.description = d.clone();
                }
                rows.push(GlobalClientRow {
                    ap_id: ap.id,
                    ap_name: ap.name.clone(),
                    ap_host: ap.host.clone(),
                    client,
                });
            }
        }
    }
    Ok(Json(rows))
}

async fn set_client_description(
    State(state): State<AppState>,
    Json(input): Json<ClientNoteInput>,
) -> Result<StatusCode, ApiError> {
    if input.mac.trim().is_empty() {
        return Err(ApiError::BadRequest("mac is required".into()));
    }
    state.db.set_client_note(&input.mac, &input.description)?;
    Ok(StatusCode::NO_CONTENT)
}

enum ApiError {
    NotFound,
    BadRequest(String),
    Internal(String),
}

impl From<DbError> for ApiError {
    fn from(e: DbError) -> Self {
        match e {
            DbError::NotFound => ApiError::NotFound,
            DbError::Sql(err) => ApiError::BadRequest(err.to_string()),
        }
    }
}

impl From<TendaError> for ApiError {
    fn from(e: TendaError) -> Self {
        match e {
            TendaError::AuthFailed => ApiError::BadRequest(e.to_string()),
            _ => ApiError::Internal(e.to_string()),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            ApiError::NotFound => (StatusCode::NOT_FOUND, "Not found".to_string()),
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            ApiError::Internal(m) => (StatusCode::BAD_GATEWAY, m),
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}
