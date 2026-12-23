use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::Local;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TendaError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Authentication failed (wrong password or locked out)")]
    AuthFailed,
    #[error("Session expired")]
    SessionExpired,
    #[error("Unexpected response from AP: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirmwareUpdateInfo {
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub source: Option<String>,
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApSnapshot {
    pub online: bool,
    pub fetched_at: String,
    pub error: Option<String>,
    pub sys: Option<SysStatus>,
    pub lan: Option<LanStatus>,
    pub manage_ip: Option<String>,
    pub led_on: Option<bool>,
    pub ap_cloud_new_version: Option<String>,
    pub firmware_update: Option<FirmwareUpdateInfo>,
    pub client_count: usize,
    pub radios: Vec<RadioSnapshot>,
    pub clients: Vec<WifiClient>,
    pub traffic: Vec<TrafficRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysStatus {
    pub device_name: String,
    pub model: String,
    pub hardware_version: String,
    pub software_version: String,
    pub serial_number: String,
    pub mode: String,
    pub cpu: String,
    pub ram: String,
    pub running_time_sec: u64,
    pub sys_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanStatus {
    pub lan_ip: String,
    pub lan_mask: String,
    pub lan_gw: String,
    pub lan_mac: String,
    pub pre_dns: String,
    pub alt_dns: String,
    pub lan0_speed: String,
    pub lan1_speed: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadioSnapshot {
    pub radio: String, // "2.4G" or "5G"
    pub enabled: bool,
    pub channel: String,
    pub bandwidth: String,
    pub net_mode: String,
    pub net_mode_cfg: String,
    pub current_power: String,
    pub min_power: String,
    pub max_power: String,
    pub country_code: String,
    pub lock_channel: bool,
    pub lock_power: bool,
    pub ssids: Vec<SsidSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsidSummary {
    pub index: usize,
    pub ssid: String,
    pub enabled: bool,
    pub security: String,
    pub mac: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiClient {
    pub radio: String,
    pub ssid_index: String,
    #[serde(default)]
    pub ssid: String,
    pub ip: String,
    pub mac: String,
    #[serde(default)]
    pub description: String,
    pub connect_time_sec: u64,
    pub tx_rate: String,
    pub rx_rate: String,
    pub signal_dbm: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficRow {
    pub radio: String,
    pub ssid: String,
    pub rx_mb: String,
    pub rx_packets: String,
    pub tx_mb: String,
    pub tx_packets: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsidDetail {
    pub radio: String,
    pub ssid_index: String,
    pub ssid: String,
    pub ssid_en: bool,
    pub broadcast_ssid: bool,
    pub mlo_en: bool,
    pub mlo_support: bool,
    pub sta_isolate: bool,
    pub ssid_isolate: bool,
    pub wmf: bool,
    pub is_guest: bool,
    pub max_client_num: String,
    pub sec_type: String,
    pub wpapsk_pwd: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSsidInput {
    pub radio: String,
    pub ssid_index: String,
    pub ssid: String,
    pub ssid_en: bool,
    pub broadcast_ssid: bool,
    pub mlo_en: bool,
    pub sta_isolate: bool,
    pub ssid_isolate: bool,
    pub wmf: bool,
    pub is_guest: bool,
    pub max_client_num: String,
    pub sec_type: String,
    pub wpapsk_pwd: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRadioInput {
    pub radio: String,
    pub wifi_en: bool,
    pub channel: String,
    pub bandwidth: String,
    pub current_power: String,
    pub net_mode: String,
    pub country_code: String,
    pub lock_channel: bool,
    pub lock_power: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    pub lan_type: String,
    pub lan_ip: String,
    pub lan_mask: String,
    pub lan_gw: String,
    pub pre_dns: String,
    pub alt_dns: String,
    pub device_name: String,
    pub lan_mac: String,
    pub manage_ip: String,
    pub manage_mask: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateNetworkInput {
    pub lan_type: String,
    pub lan_ip: String,
    pub lan_mask: String,
    pub lan_gw: String,
    pub pre_dns: String,
    pub alt_dns: String,
    pub device_name: String,
    pub manage_ip: Option<String>,
    pub manage_mask: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoamingConfig {
    pub enable_11k: bool,
    pub enable_11v: bool,
    pub enable_11r: bool,
    pub rssi_2g: String,
    pub rssi_5g: String,
    pub band_safe_rssi_5: String,
    pub ap_safe_rssi_5: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacFilterEntry {
    pub index: String,
    pub mac: String,
    pub mac_en: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacFilterConfig {
    pub radio: String,
    pub ssid_index: String,
    pub filter_enable: bool,
    pub filter_mode: String, // "deny" | "allow"
    pub mac_list: Vec<MacFilterEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeighborAp {
    pub ssid: String,
    pub mac: String,
    pub channel: String,
    pub bandwidth: String,
    pub sec_type: String,
    pub signal: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelLoadRow {
    pub channel: String,
    pub ssid_count: u32,
    pub usage_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysLogEntry {
    pub index: String,
    pub time: String,
    pub log_type: String,
    pub log_info: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResult {
    pub target: String,
    pub resolved_ip: String,
    pub ttl: String,
    pub time_ms: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RfOptimizeConfig {
    pub radio: String,
    pub beacon: String,
    pub fragment: String,
    pub rts: String,
    pub dtim: String,
    pub rssi: String,
    pub disconnect_rssi: String,
    pub penetration: String,
    pub prio5g: bool,
    pub prio5g_rssi: String,
    pub atf: bool,
    pub apsd: bool,
    pub mimo: bool,
    pub ofdma: bool,
    pub preamble_punctrue: bool,
    pub sta_timeout: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QvlanSsidItem {
    pub ssid_index: String,
    pub ssid_name: String,
    pub ssid_en: bool,
    pub vlan_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QvlanPortItem {
    pub port_name: String,
    pub vlan_id: String,
    pub trunk_flag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QvlanConfig {
    pub qvlan_en: bool,
    pub pvid: String,
    pub manage_vlan: String,
    pub trunk_port: String,
    pub wired_lan_port: Vec<QvlanPortItem>,
    pub ssid_2g: Vec<QvlanSsidItem>,
    pub ssid_5g: Vec<QvlanSsidItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadBalanceRule {
    pub enable: bool,
    pub group_name: String,
    pub start_val: String,
    pub diff_val: String,
    pub time: String,
    pub counts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadBalanceConfig {
    pub ap: LoadBalanceRule,
    pub band: LoadBalanceRule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiScheduleEntry {
    pub index: String,
    pub ssid: String,
    pub wifi_ssid_en: bool,
    pub enable: bool,
    pub time_range: String, // "HH:MM-HH:MM"
    pub days: String,       // "1;2;3;4;5;6;7"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleRebootConfig {
    pub reboot_en: bool,
    pub reboot_type: String, // "interval" | "timing"
    pub interval_time: String,
    pub reboot_date: String,
    pub reboot_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeConfig {
    pub mode: String, // "net" | "local"
    pub time_zone: String,
    pub time_interval: String,
    pub time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudFiConfig {
    pub ucloud_en: bool,
    pub ucloud_type: String,
    pub ucloud_connect_type: String,
    pub ucloud_address: String,
    pub ucloud_mode: String,
    pub ucloud_id: String,
    pub ucloud_url: String,
    pub ucloud_status: String,
}

pub struct TendaI36Client {
    base_url: String,
    password: String,
    http: reqwest::Client,
    logged_in: AtomicBool,
}

impl TendaI36Client {
    pub fn new(base_url: &str, password: &str) -> Result<Self, TendaError> {
        let http = reqwest::Client::builder()
            .cookie_store(true)
            .danger_accept_invalid_certs(true)
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(0)
            .timeout(Duration::from_secs(12))
            .build()?;

        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            password: password.to_string(),
            http,
            logged_in: AtomicBool::new(false),
        })
    }

    async fn post_modules(&self, payload: Value) -> Result<Value, TendaError> {
        let r: f64 = rand::random();
        let url = format!("{}/goform/modules?{r}", self.base_url);
        let resp = self
            .http
            .post(&url)
            .header(ACCEPT, "application/json, text/javascript, */*; q=0.01")
            .header(CONTENT_TYPE, "application/json")
            .header("X-Requested-With", "XMLHttpRequest")
            .json(&payload)
            .send()
            .await?;

        let status = resp.status();
        if status.is_redirection() {
            return Err(TendaError::SessionExpired);
        }
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(TendaError::Protocol(format!("HTTP {status}: {text}")));
        }
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.starts_with('<') {
            return Err(TendaError::SessionExpired);
        }

        let val: Value = serde_json::from_str(trimmed)?;
        if val.get("errCode").and_then(|v| v.as_str()) == Some("logout") {
            return Err(TendaError::SessionExpired);
        }
        Ok(val)
    }

    pub async fn login(&self) -> Result<(), TendaError> {
        let encoded_pw = STANDARD.encode(self.password.as_bytes());
        let now = Local::now().format("%Y;%m;%d;%H;%M;%S").to_string();
        let payload = json!({
            "sysLogin": {
                "password": encoded_pw,
                "logoff": false,
                "timeZone": 20,
                "time": now
            }
        });
        let resp = match self.post_modules(payload.clone()).await {
            Ok(v) => v,
            Err(TendaError::SessionExpired) => {
                tokio::time::sleep(Duration::from_millis(150)).await;
                self.post_modules(payload).await?
            }
            Err(e) => return Err(e),
        };
        let ok = resp
            .get("sysLogin")
            .and_then(|s| s.get("Login"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if ok {
            self.logged_in.store(true, Ordering::SeqCst);
            Ok(())
        } else {
            self.logged_in.store(false, Ordering::SeqCst);
            Err(TendaError::AuthFailed)
        }
    }

    async fn ensure_login(&self) -> Result<(), TendaError> {
        if !self.logged_in.load(Ordering::SeqCst) {
            self.login().await?;
        }
        Ok(())
    }

    async fn rpc(&self, payload: Value) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        for attempt in 0..2 {
            match self.post_modules(payload.clone()).await {
                Ok(v) => return Ok(v),
                Err(TendaError::SessionExpired) if attempt == 0 => {
                    self.logged_in.store(false, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    self.login().await?;
                }
                Err(e) => return Err(e),
            }
        }
        Err(TendaError::SessionExpired)
    }

    pub async fn fetch_snapshot(&self) -> Result<ApSnapshot, TendaError> {
        self.ensure_login().await?;

        let sys_resp = self
            .rpc(json!({
                "sysStatus": {},
                "lanStatus": {},
                "wifiClientNum": { "ssidIndex": "", "radio": "" },
                "lanManageCfgGet": {},
                "sysLedCtrlGet": {},
                "getSoftWareUpgrade": {},
                "sysUpgradeGet": ""
            }))
            .await?;

        let sys = sys_resp.get("sysStatus").map(|s| SysStatus {
            device_name: val_str(s, "deviceName"),
            model: val_str(s, "deviceName"),
            hardware_version: val_str(s, "hardwareVersion"),
            software_version: val_str(s, "softwareVersion"),
            serial_number: val_str(s, "serialNumber"),
            mode: val_str(s, "mode"),
            cpu: val_str(s, "cpu"),
            ram: val_str(s, "ram"),
            running_time_sec: val_str(s, "runningTime").parse().unwrap_or(0),
            sys_time: val_str(s, "sysTime"),
        });

        let lan = sys_resp.get("lanStatus").map(|l| LanStatus {
            lan_ip: val_str(l, "lanIp"),
            lan_mask: val_str(l, "lanMask"),
            lan_gw: val_str(l, "lanGw"),
            lan_mac: val_str(l, "lanMac"),
            pre_dns: val_str(l, "preDns"),
            alt_dns: val_str(l, "altDns"),
            lan0_speed: val_str(l, "lan0"),
            lan1_speed: val_str(l, "lan1"),
        });

        let manage_ip = sys_resp
            .get("lanManageCfgGet")
            .and_then(|m| m.get("manageIp"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let led_on = sys_resp
            .get("sysLedCtrlGet")
            .and_then(|m| m.get("enable"))
            .and_then(|v| v.as_str())
            .map(|s| s == "on");

        let ap_cloud_new_version = sys_resp
            .get("sysUpgradeGet")
            .and_then(|u| {
                u.get("newVersion")
                    .or_else(|| u.get("version"))
                    .or_else(|| u.get("softVersion"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().to_string())
            })
            .or_else(|| {
                sys_resp
                    .get("getSoftWareUpgrade")
                    .and_then(|u| {
                        u.get("newVersion")
                            .or_else(|| u.get("version"))
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.trim().to_string())
                    })
            });

        let mut radios = Vec::new();
        let mut clients = Vec::new();
        let mut traffic = Vec::new();

        for band in ["2.4G", "5G"] {
            let radio_resp = self
                .rpc(json!({
                    "wifiRadioStatus": { "radio": band },
                    "wifiSsidList": { "radio": band },
                    "wifiRadioGetIndoor": { "radio": band },
                    "wifiTraffic": { "radio": band }
                }))
                .await?;

            let r_stat = radio_resp.get("wifiRadioStatus");
            let r_cfg = radio_resp.get("wifiRadioGetIndoor");

            let ssids: Vec<SsidSummary> = radio_resp
                .get("wifiSsidList")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .map(|(idx, item)| SsidSummary {
                            index: idx,
                            ssid: val_str(item, "ssid"),
                            enabled: item
                                .get("wifiSsidEn")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false),
                            security: val_str(item, "security"),
                            mac: item
                                .get("mac")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string()),
                        })
                        .collect()
                })
                .unwrap_or_default();

            let active_ssids: Vec<(usize, String)> = ssids
                .iter()
                .filter(|s| s.enabled)
                .map(|s| (s.index, s.ssid.clone()))
                .collect();

            radios.push(RadioSnapshot {
                radio: band.to_string(),
                enabled: r_stat
                    .and_then(|v| v.get("wifiRadioEn"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                channel: r_stat.map(|v| val_str(v, "channel")).unwrap_or_default(),
                bandwidth: r_stat.map(|v| val_str(v, "bandwidth")).unwrap_or_default(),
                net_mode: r_stat.map(|v| val_str(v, "netMode")).unwrap_or_default(),
                net_mode_cfg: r_cfg.map(|v| val_str(v, "netMode")).unwrap_or_default(),
                current_power: r_cfg
                    .map(|v| val_str(v, "currentPower"))
                    .unwrap_or_default(),
                min_power: r_cfg.map(|v| val_str(v, "minPower")).unwrap_or_default(),
                max_power: r_cfg.map(|v| val_str(v, "maxPower")).unwrap_or_default(),
                country_code: r_cfg.map(|v| val_str(v, "countryCode")).unwrap_or_default(),
                lock_channel: r_cfg
                    .and_then(|v| v.get("lockChannel"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                lock_power: r_cfg
                    .and_then(|v| v.get("lockPower"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                ssids,
            });

            if let Some(arr) = radio_resp.get("wifiTraffic").and_then(|v| v.as_array()) {
                for row in arr {
                    let ssid = val_str(row, "ssid");
                    if ssid.is_empty() {
                        continue;
                    }
                    traffic.push(TrafficRow {
                        radio: band.to_string(),
                        ssid,
                        rx_mb: val_str(row, "rxTraffic"),
                        rx_packets: val_str(row, "rxPacketNum"),
                        tx_mb: val_str(row, "txTraffic"),
                        tx_packets: val_str(row, "txPacketNum"),
                    });
                }
            }

            let targets: Vec<(usize, String)> = if active_ssids.is_empty() {
                vec![(0, String::new())]
            } else {
                active_ssids
            };

            for (ssid_idx, ssid_name) in targets {
                let idx_str = ssid_idx.to_string();
                let cl_resp = self
                    .rpc(json!({
                        "wifiClientList": { "radio": band, "ssidIndex": idx_str }
                    }))
                    .await?;

                if let Some(arr) = cl_resp.get("wifiClientList").and_then(|v| v.as_array()) {
                    for c in arr {
                        let mac = val_str(c, "mac");
                        if mac.is_empty() {
                            continue;
                        }
                        clients.push(WifiClient {
                            radio: band.to_string(),
                            ssid_index: idx_str.clone(),
                            ssid: ssid_name.clone(),
                            ip: val_str(c, "ip"),
                            mac,
                            description: String::new(),
                            connect_time_sec: val_str(c, "connectTime").parse().unwrap_or(0),
                            tx_rate: val_str(c, "txRate"),
                            rx_rate: val_str(c, "rxRate"),
                            signal_dbm: val_str(c, "signal").parse().unwrap_or(0),
                        });
                    }
                }
            }
        }

        let client_count = sys_resp
            .get("wifiClientNum")
            .and_then(|v| v.get("clientNum"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(clients.len());

        Ok(ApSnapshot {
            online: true,
            fetched_at: Local::now().to_rfc3339(),
            error: None,
            sys,
            lan,
            manage_ip,
            led_on,
            ap_cloud_new_version,
            firmware_update: None,
            client_count,
            radios,
            clients,
            traffic,
        })
    }

    pub async fn get_ssid_detail(
        &self,
        radio: &str,
        ssid_index: &str,
    ) -> Result<SsidDetail, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "wifiBasicGetIndoor": { "radio": radio, "ssidIndex": ssid_index },
                "apSecurityGet": { "radio": radio, "ssidIndex": ssid_index }
            }))
            .await?;

        let b = resp
            .get("wifiBasicGetIndoor")
            .ok_or_else(|| TendaError::Protocol("missing wifiBasicGetIndoor".into()))?;
        let s = resp
            .get("apSecurityGet")
            .ok_or_else(|| TendaError::Protocol("missing apSecurityGet".into()))?;

        Ok(SsidDetail {
            radio: radio.to_string(),
            ssid_index: ssid_index.to_string(),
            ssid: val_str(b, "ssid"),
            ssid_en: bool_field(b, "ssidEn"),
            broadcast_ssid: bool_field(b, "broadcastSsid"),
            mlo_en: bool_field(b, "mloEn"),
            mlo_support: bool_field(b, "mloSupport"),
            sta_isolate: bool_field(b, "staIsolate"),
            ssid_isolate: bool_field(b, "ssidIsolate"),
            wmf: bool_field(b, "wmf"),
            is_guest: bool_field(b, "isGuest"),
            max_client_num: val_str(b, "maxClientNum"),
            sec_type: val_str(s, "secType"),
            wpapsk_pwd: val_str(s, "wpapskPwd"),
        })
    }

    pub async fn update_ssid(&self, input: &UpdateSsidInput) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        let mut payload = json!({
            "wifiBasicSetIndoor": {
                "radio": input.radio,
                "ssidIndex": input.ssid_index,
                "ssid": input.ssid,
                "ssidEn": input.ssid_en,
                "broadcastSsid": input.broadcast_ssid,
                "mloEn": input.mlo_en,
                "staIsolate": input.sta_isolate,
                "wmf": input.wmf,
                "ssidIsolate": input.ssid_isolate,
                "wifiShareEn": false,
                "maxClientNum": input.max_client_num,
                "isGuest": input.is_guest,
                "ssidEncode": "utf-8"
            }
        });

        if let Some(pwd) = &input.wpapsk_pwd {
            payload.as_object_mut().unwrap().insert(
                "apSecuritySet".to_string(),
                json!({
                    "radio": input.radio,
                    "ssidIndex": input.ssid_index,
                    "secType": input.sec_type,
                    "wpapskPwd": pwd,
                    "wpapskPwdInterval": "0"
                }),
            );
        }

        self.rpc(payload).await
    }

    pub async fn update_radio(&self, input: &UpdateRadioInput) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({
            "wifiRadioSetIndoor": {
                "radio": input.radio,
                "wifiEn": input.wifi_en,
                "countryCode": input.country_code,
                "netMode": input.net_mode,
                "channel": input.channel,
                "bandwidth": input.bandwidth,
                "lockChannel": input.lock_channel,
                "lockPower": input.lock_power,
                "currentPower": input.current_power
            }
        }))
        .await
    }

    pub async fn kick_client(
        &self,
        radio: &str,
        ssid_index: &str,
        mac: &str,
    ) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({
            "staKickOff": {
                "radio": radio,
                "ssidIndex": ssid_index,
                "staMac": mac
            }
        }))
        .await
    }

    pub async fn get_network(&self) -> Result<NetworkConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "lanCfgGet": "",
                "lanManageCfgGet": ""
            }))
            .await?;
        let l = resp
            .get("lanCfgGet")
            .ok_or_else(|| TendaError::Protocol("missing lanCfgGet".into()))?;
        let m = resp.get("lanManageCfgGet");

        Ok(NetworkConfig {
            lan_type: val_str(l, "lanType"),
            lan_ip: val_str(l, "lanIp"),
            lan_mask: val_str(l, "lanMask"),
            lan_gw: val_str(l, "lanGw"),
            pre_dns: val_str(l, "preDns"),
            alt_dns: val_str(l, "altDns"),
            device_name: val_str(l, "deviceName"),
            lan_mac: val_str(l, "lanMac"),
            manage_ip: m.map(|v| val_str(v, "manageIp")).unwrap_or_default(),
            manage_mask: m.map(|v| val_str(v, "manageMask")).unwrap_or_default(),
        })
    }

    pub async fn update_network(&self, input: &UpdateNetworkInput) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        let mut payload = json!({
            "lanCfgSet": {
                "lanType": input.lan_type,
                "lanIp": input.lan_ip,
                "lanMask": input.lan_mask,
                "lanGw": input.lan_gw,
                "preDns": input.pre_dns,
                "altDns": input.alt_dns,
                "deviceName": input.device_name
            }
        });
        if let (Some(mip), Some(mmask)) = (&input.manage_ip, &input.manage_mask) {
            if !mip.trim().is_empty() && !mmask.trim().is_empty() {
                payload.as_object_mut().unwrap().insert(
                    "lanManageCfgSet".to_string(),
                    json!({
                        "manageIp": mip.trim(),
                        "manageMask": mmask.trim()
                    }),
                );
            }
        }
        self.rpc(payload).await
    }

    pub async fn get_roaming(&self) -> Result<RoamingConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "wifiFastRoamingGet": {},
                "apSteerdRssiGet": {}
            }))
            .await?;
        let fr = resp
            .get("wifiFastRoamingGet")
            .ok_or_else(|| TendaError::Protocol("missing wifiFastRoamingGet".into()))?;
        let st = resp.get("apSteerdRssiGet");
        let flags = val_str(fr, "fastRoaming");
        Ok(RoamingConfig {
            enable_11k: flags.contains("11k"),
            enable_11v: flags.contains("11v"),
            enable_11r: flags.contains("11r"),
            rssi_2g: val_str(fr, "fastRoamingNum"),
            rssi_5g: val_str(fr, "fastRoamingNum_5g"),
            band_safe_rssi_5: st.map(|v| val_str(v, "band_safe_rssi_5")).unwrap_or_default(),
            ap_safe_rssi_5: st.map(|v| val_str(v, "ap_safe_rssi_5")).unwrap_or_default(),
        })
    }

    pub async fn update_roaming(&self, cfg: &RoamingConfig) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        let mut parts = Vec::new();
        if cfg.enable_11k {
            parts.push("11k");
        }
        if cfg.enable_11v {
            parts.push("11v");
        }
        if cfg.enable_11r {
            parts.push("11r");
        }
        let flags = if parts.is_empty() {
            "null".to_string()
        } else {
            parts.join(";")
        };

        self.rpc(json!({
            "wifiFastRoamingSet": {
                "fastRoaming": flags,
                "fastRoamingNum": cfg.rssi_2g,
                "fastRoamingNum_5g": cfg.rssi_5g
            },
            "apSteerdRssiSet": {
                "band_safe_rssi_5": cfg.band_safe_rssi_5,
                "ap_safe_rssi_5": cfg.ap_safe_rssi_5
            }
        }))
        .await
    }

    pub async fn get_mac_filter(
        &self,
        radio: &str,
        ssid_index: &str,
    ) -> Result<MacFilterConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "wifiMacFilterGet": { "radio": radio, "ssidIndex": ssid_index }
            }))
            .await?;
        let mf = resp
            .get("wifiMacFilterGet")
            .ok_or_else(|| TendaError::Protocol("missing wifiMacFilterGet".into()))?;
        let mac_list = mf
            .get("macList")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(idx, item)| MacFilterEntry {
                        index: {
                            let s = val_str(item, "index");
                            if s.is_empty() {
                                (idx + 1).to_string()
                            } else {
                                s
                            }
                        },
                        mac: val_str(item, "mac"),
                        mac_en: item.get("macEn").and_then(|v| v.as_bool()).unwrap_or(true),
                    })
                    .filter(|e| !e.mac.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        Ok(MacFilterConfig {
            radio: radio.to_string(),
            ssid_index: ssid_index.to_string(),
            filter_enable: bool_field(mf, "filterEnable"),
            filter_mode: {
                let m = val_str(mf, "filterMode");
                if m.is_empty() {
                    "deny".to_string()
                } else {
                    m
                }
            },
            mac_list,
        })
    }

    pub async fn update_mac_filter(&self, cfg: &MacFilterConfig) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        let mac_list: Vec<Value> = cfg
            .mac_list
            .iter()
            .enumerate()
            .map(|(i, e)| {
                json!({
                    "index": (i + 1).to_string(),
                    "mac": e.mac.trim().to_uppercase(),
                    "macEn": e.mac_en
                })
            })
            .collect();

        self.rpc(json!({
            "wifiMacFilterSet": {
                "radio": cfg.radio,
                "action": "add",
                "ssidIndex": cfg.ssid_index,
                "filterEnable": cfg.filter_enable,
                "filterMode": cfg.filter_mode,
                "macList": mac_list
            }
        }))
        .await
    }

    pub async fn scan_neighbors(&self, radio: &str) -> Result<Vec<NeighborAp>, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "wifiApAnalyse": { "radio": radio }
            }))
            .await?;

        let arr = resp
            .get("wifiApAnalyse")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        Ok(arr
            .iter()
            .map(|item| NeighborAp {
                ssid: val_str(item, "ssid"),
                mac: val_str(item, "mac"),
                channel: val_str(item, "channel"),
                bandwidth: val_str(item, "bandwidth"),
                sec_type: val_str(item, "secType"),
                signal: val_str(item, "signal"),
            })
            .collect())
    }

    pub async fn analyze_channels(&self, radio: &str) -> Result<Vec<ChannelLoadRow>, TendaError> {
        self.ensure_login().await?;
        let channels_str = if radio == "5G" {
            "36,40,44,48,52,56,60,64,149,153,157,161,165"
        } else {
            "1,2,3,4,5,6,7,8,9,10,11,12,13"
        };
        let resp = self
            .rpc(json!({
                "wifiChannelAnalyse": {
                    "radio": radio,
                    "channel": channels_str
                }
            }))
            .await?;

        let ca = resp
            .get("wifiChannelAnalyse")
            .ok_or_else(|| TendaError::Protocol("missing wifiChannelAnalyse".into()))?;
        if val_str(ca, "err_code") == "-1" {
            return Err(TendaError::Protocol("Radio is disabled or busy".into()));
        }

        let ch_list: Vec<&str> = channels_str.split(',').collect();
        let nums: Vec<u32> = val_str(ca, "channelNum")
            .split(',')
            .map(|s| s.trim().parse().unwrap_or(0))
            .collect();
        let pcts: Vec<u32> = val_str(ca, "channelPercent")
            .split(',')
            .map(|s| s.trim().parse().unwrap_or(0))
            .collect();

        Ok(ch_list
            .iter()
            .enumerate()
            .map(|(i, ch)| ChannelLoadRow {
                channel: ch.to_string(),
                ssid_count: *nums.get(i).unwrap_or(&0),
                usage_percent: *pcts.get(i).unwrap_or(&0),
            })
            .collect())
    }

    pub async fn set_led(&self, on: bool) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({
            "sysLedCtrlSet": { "enable": if on { "on" } else { "off" } }
        }))
        .await
    }

    pub async fn reboot(&self) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({ "sysReboot": "" })).await
    }

    pub async fn ping(&self, target: &str) -> Result<Vec<PingResult>, TendaError> {
        self.ensure_login().await?;
        let mut results = Vec::new();
        for _ in 0..3 {
            let resp = self
                .rpc(json!({
                    "pingSet": {
                        "pingIp": target,
                        "pingNum": "1",
                        "pingSize": "64"
                    }
                }))
                .await?;
            if let Some(p) = resp.get("pingSet") {
                results.push(PingResult {
                    target: target.to_string(),
                    resolved_ip: val_str(p, "pingIp"),
                    ttl: val_str(p, "ttl"),
                    time_ms: val_str(p, "time"),
                });
            }
        }
        Ok(results)
    }

    pub async fn get_logs(&self) -> Result<Vec<SysLogEntry>, TendaError> {
        self.ensure_login().await?;
        let resp = self.rpc(json!({ "sysLogGet": "" })).await?;
        let arr = resp
            .get("sysLogGet")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(arr
            .iter()
            .map(|item| SysLogEntry {
                index: val_str(item, "index"),
                time: val_str(item, "time"),
                log_type: val_str(item, "logType"),
                log_info: val_str(item, "logInfo"),
            })
            .collect())
    }

    pub async fn clear_logs(&self) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({ "sysLogClear": "" })).await
    }

    pub async fn download_backup(&self) -> Result<Vec<u8>, TendaError> {
        self.ensure_login().await?;
        let url = format!("{}/cgi-bin/DownloadCfg/APCfm.cfg", self.base_url);
        let resp = self.http.get(&url).send().await?;
        if resp.status().is_redirection() {
            self.login().await?;
            let resp = self.http.get(&url).send().await?;
            if !resp.status().is_success() {
                return Err(TendaError::Protocol(format!("Backup HTTP {}", resp.status())));
            }
            return Ok(resp.bytes().await?.to_vec());
        }
        if !resp.status().is_success() {
            return Err(TendaError::Protocol(format!("Backup HTTP {}", resp.status())));
        }
        Ok(resp.bytes().await?.to_vec())
    }

    pub async fn factory_reset(&self) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({ "sysRestore": "", "sysReboot": "" })).await
    }

    pub async fn get_rf_optimize(&self, radio: &str) -> Result<RfOptimizeConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "wifiAdvanceGetIndoor": { "radio": radio }
            }))
            .await?;
        let a = resp
            .get("wifiAdvanceGetIndoor")
            .ok_or_else(|| TendaError::Protocol("missing wifiAdvanceGetIndoor".into()))?;
        Ok(RfOptimizeConfig {
            radio: radio.to_string(),
            beacon: val_str(a, "beacon"),
            fragment: val_str(a, "fragment"),
            rts: val_str(a, "rts"),
            dtim: val_str(a, "dtim"),
            rssi: val_str(a, "rssi"),
            disconnect_rssi: val_str(a, "disconnectRssi"),
            penetration: val_str(a, "penetration"),
            prio5g: bool_field(a, "prio5g"),
            prio5g_rssi: val_str(a, "prio5gRSSI"),
            atf: bool_field(a, "atf"),
            apsd: bool_field(a, "apsd"),
            mimo: bool_field(a, "mimo"),
            ofdma: bool_field(a, "ofdma"),
            preamble_punctrue: bool_field(a, "preamble_punctrue"),
            sta_timeout: val_str(a, "staTimeout"),
        })
    }

    pub async fn update_rf_optimize(&self, cfg: &RfOptimizeConfig) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        let mut obj = json!({
            "radio": cfg.radio,
            "beacon": cfg.beacon,
            "fragment": cfg.fragment,
            "rts": cfg.rts,
            "dtim": cfg.dtim,
            "rssi": cfg.rssi,
            "disconnectRssi": cfg.disconnect_rssi,
            "penetration": cfg.penetration,
            "prio5g": cfg.prio5g,
            "prio5gRSSI": cfg.prio5g_rssi,
            "atf": cfg.atf,
            "apsd": cfg.apsd,
            "mimo": cfg.mimo,
            "ofdma": if cfg.ofdma { "true" } else { "false" },
            "staTimeout": cfg.sta_timeout
        });
        if cfg.radio == "5G" {
            obj.as_object_mut()
                .unwrap()
                .insert("preamble_punctrue".to_string(), json!(cfg.preamble_punctrue));
        }
        self.rpc(json!({ "wifiAdvanceSetIndoor": obj })).await
    }

    pub async fn get_qvlan(&self) -> Result<QvlanConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self.rpc(json!({ "qvlanGet": {} })).await?;
        let q = resp
            .get("qvlanGet")
            .ok_or_else(|| TendaError::Protocol("missing qvlanGet".into()))?;

        let parse_ssids = |key: &str| -> Vec<QvlanSsidItem> {
            q.get(key)
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .map(|(i, item)| QvlanSsidItem {
                            ssid_index: {
                                let s = val_str(item, "ssidIndex");
                                if s.is_empty() { i.to_string() } else { s }
                            },
                            ssid_name: val_str(item, "ssidName"),
                            ssid_en: bool_field(item, "ssidEn"),
                            vlan_id: val_str(item, "vlanId"),
                        })
                        .collect()
                })
                .unwrap_or_default()
        };

        let wired_lan_port = q
            .get("wiredLanPort")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|item| QvlanPortItem {
                        port_name: val_str(item, "portName"),
                        vlan_id: val_str(item, "vlanId"),
                        trunk_flag: val_str(item, "trunkFlag"),
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(QvlanConfig {
            qvlan_en: bool_field(q, "qvlanEn"),
            pvid: val_str(q, "pvid"),
            manage_vlan: val_str(q, "manageVlan"),
            trunk_port: val_str(q, "trunkPort"),
            wired_lan_port,
            ssid_2g: parse_ssids("ssidQvlan24G"),
            ssid_5g: parse_ssids("ssidQvlan5G"),
        })
    }

    pub async fn update_qvlan(&self, cfg: &QvlanConfig) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        let wired: Vec<Value> = cfg
            .wired_lan_port
            .iter()
            .map(|p| json!({ "vlanId": p.vlan_id, "trunkFlag": if p.trunk_flag.is_empty() { "0" } else { &p.trunk_flag } }))
            .collect();
        let s2: Vec<Value> = cfg
            .ssid_2g
            .iter()
            .map(|s| json!({ "ssidIndex": s.ssid_index, "vlanId": s.vlan_id }))
            .collect();
        let s5: Vec<Value> = cfg
            .ssid_5g
            .iter()
            .map(|s| json!({ "ssidIndex": s.ssid_index, "vlanId": s.vlan_id }))
            .collect();

        self.rpc(json!({
            "qvlanSet": {
                "qvlanEn": cfg.qvlan_en,
                "pvid": cfg.pvid,
                "manageVlan": cfg.manage_vlan,
                "trunkPort": if cfg.trunk_port.is_empty() { "1;0" } else { &cfg.trunk_port },
                "wiredLanPort": wired,
                "ssidQvlan24G": s2,
                "ssidQvlan5G": s5
            }
        }))
        .await
    }

    pub async fn get_load_balance(&self) -> Result<LoadBalanceConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "apLoadBalanceGet": {},
                "bandLoadBalanceGet": {}
            }))
            .await?;

        let parse_rule = |key: &str| -> LoadBalanceRule {
            let v = resp.get(key);
            LoadBalanceRule {
                enable: v.map(|x| bool_field(x, "enable")).unwrap_or(false),
                group_name: v.map(|x| val_str(x, "group_name")).unwrap_or_default(),
                start_val: v.map(|x| val_str(x, "start_val")).unwrap_or_else(|| "10".into()),
                diff_val: v.map(|x| val_str(x, "diff_val")).unwrap_or_else(|| "3".into()),
                time: v.map(|x| val_str(x, "time")).unwrap_or_else(|| "60".into()),
                counts: v.map(|x| val_str(x, "counts")).unwrap_or_else(|| "5".into()),
            }
        };

        Ok(LoadBalanceConfig {
            ap: parse_rule("apLoadBalanceGet"),
            band: parse_rule("bandLoadBalanceGet"),
        })
    }

    pub async fn update_load_balance(&self, cfg: &LoadBalanceConfig) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({
            "apLoadBalanceSet": {
                "enable": if cfg.ap.enable { "1" } else { "0" },
                "group_name": cfg.ap.group_name,
                "start_val": cfg.ap.start_val,
                "diff_val": cfg.ap.diff_val,
                "time": cfg.ap.time,
                "counts": cfg.ap.counts
            },
            "bandLoadBalanceSet": {
                "enable": if cfg.band.enable { "1" } else { "0" },
                "start_val": cfg.band.start_val,
                "diff_val": cfg.band.diff_val,
                "time": cfg.band.time,
                "counts": cfg.band.counts
            }
        }))
        .await
    }

    pub async fn get_wifi_schedule(&self, radio: &str) -> Result<Vec<WifiScheduleEntry>, TendaError> {
        self.ensure_login().await?;
        let resp = self
            .rpc(json!({
                "wifiScheduledGet": { "radio": radio }
            }))
            .await?;
        let arr = resp
            .get("wifiScheduledGet")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        Ok(arr
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let first_sched = item
                    .get("scheduledList")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first());
                WifiScheduleEntry {
                    index: {
                        let s = val_str(item, "index");
                        if s.is_empty() { i.to_string() } else { s }
                    },
                    ssid: val_str(item, "ssid"),
                    wifi_ssid_en: bool_field(item, "wifiSsidEn"),
                    enable: bool_field(item, "enable"),
                    time_range: first_sched
                        .map(|s| val_str(s, "time"))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "00:00-23:59".into()),
                    days: first_sched
                        .map(|s| val_str(s, "date"))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "1;2;3;4;5;6;7".into()),
                }
            })
            .collect())
    }

    pub async fn update_wifi_schedule(
        &self,
        radio: &str,
        entry: &WifiScheduleEntry,
    ) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({
            "wifiScheduledSet": {
                "handle": "edit",
                "index": entry.index,
                "wifiSsidEn": entry.wifi_ssid_en,
                "radio": radio,
                "ssid": entry.ssid,
                "enable": entry.enable,
                "scheduledList": [{
                    "time": entry.time_range,
                    "date": entry.days
                }]
            }
        }))
        .await
    }

    pub async fn get_schedule_reboot(&self) -> Result<ScheduleRebootConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self.rpc(json!({ "sysScheduleRebootGet": {} })).await?;
        let r = resp
            .get("sysScheduleRebootGet")
            .ok_or_else(|| TendaError::Protocol("missing sysScheduleRebootGet".into()))?;
        Ok(ScheduleRebootConfig {
            reboot_en: bool_field(r, "rebootEn"),
            reboot_type: {
                let s = val_str(r, "rebootType");
                if s.is_empty() { "timing".into() } else { s }
            },
            interval_time: val_str(r, "intervalTime"),
            reboot_date: val_str(r, "rebootDate"),
            reboot_time: val_str(r, "rebootTime"),
        })
    }

    pub async fn update_schedule_reboot(
        &self,
        cfg: &ScheduleRebootConfig,
    ) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({
            "sysScheduleRebootSet": {
                "rebootEn": cfg.reboot_en,
                "rebootType": cfg.reboot_type,
                "intervalTime": cfg.interval_time,
                "rebootDate": cfg.reboot_date,
                "rebootTime": cfg.reboot_time
            }
        }))
        .await
    }

    pub async fn get_time_info(&self) -> Result<TimeConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self.rpc(json!({ "sysTimeInfoGet": "" })).await?;
        let t = resp
            .get("sysTimeInfoGet")
            .ok_or_else(|| TendaError::Protocol("missing sysTimeInfoGet".into()))?;
        Ok(TimeConfig {
            mode: {
                let s = val_str(t, "type");
                if s.is_empty() { "net".into() } else { s }
            },
            time_zone: val_str(t, "timeZone"),
            time_interval: val_str(t, "timeInterval"),
            time: val_str(t, "time"),
        })
    }

    pub async fn update_time_info(&self, cfg: &TimeConfig) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        let now = if cfg.time.trim().is_empty() {
            Local::now().format("%Y-%m-%d-%H-%M-%S").to_string()
        } else {
            cfg.time.clone()
        };
        self.rpc(json!({
            "sysTimeInfoSet": {
                "type": cfg.mode,
                "timeZone": cfg.time_zone,
                "timeInterval": cfg.time_interval,
                "time": now
            }
        }))
        .await
    }

    pub async fn get_cloudfi(&self) -> Result<CloudFiConfig, TendaError> {
        self.ensure_login().await?;
        let resp = self.rpc(json!({ "ucloudGet": {} })).await?;
        let c = resp
            .get("ucloudGet")
            .ok_or_else(|| TendaError::Protocol("missing ucloudGet".into()))?;
        Ok(CloudFiConfig {
            ucloud_en: bool_field(c, "ucloudEn"),
            ucloud_type: val_str(c, "ucloudType"),
            ucloud_connect_type: val_str(c, "ucloudConnectType"),
            ucloud_address: val_str(c, "ucloudAddress"),
            ucloud_mode: val_str(c, "ucloudMode"),
            ucloud_id: val_str(c, "ucloudId"),
            ucloud_url: val_str(c, "ucloudUrl"),
            ucloud_status: val_str(c, "ucloudStatus"),
        })
    }

    pub async fn update_cloudfi(&self, cfg: &CloudFiConfig) -> Result<Value, TendaError> {
        self.ensure_login().await?;
        self.rpc(json!({
            "ucloudSet": {
                "ucloudEn": cfg.ucloud_en,
                "ucloudType": if cfg.ucloud_type.is_empty() { "2" } else { &cfg.ucloud_type },
                "ucloudConnectType": if cfg.ucloud_connect_type.is_empty() { "1" } else { &cfg.ucloud_connect_type },
                "ucloudAddress": cfg.ucloud_address,
                "ucloudMode": if cfg.ucloud_mode.is_empty() { "1" } else { &cfg.ucloud_mode },
                "ucloudId": cfg.ucloud_id,
                "ucMsgReport": "1"
            }
        }))
        .await
    }
}

fn val_str(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn bool_field(v: &Value, key: &str) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true" || s == "1" || s == "on",
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}
