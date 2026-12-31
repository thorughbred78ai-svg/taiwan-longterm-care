// 台灣長照資源缺口地圖 / Taiwan Long-term Care Gap Map
// Creator: HHHuang. License: MIT.
//
// 功能：長照 ABC 據點／日間照顧／居家服務等特約單位量能，對照各縣市
//       65 歲以上老年人口，呈現每萬名長者服務單位數的相對缺口提示、
//       GIS 點位、縣市彙總、CSV／GeoJSON 匯出與 1966 長照專線資訊。
//
// 資料來源（2026-12-26 實測，免金鑰）：
//   1. 衛生福利部長照服務資源地理地圖 https://ltcpgis.mohw.gov.tw/
//      csv/all.csv（ABC 據點，實測 23,304 列／11,475 個機構代碼，含經緯度
//      與特約服務項目）、csv/res.csv（住宿式機構開放床數／現有住民，
//      實測 2,205 列）、csv/ccare.csv（社區照顧關懷據點，實測 3,967 列）。
//      同一資料集亦上架 data.gov.tw 88270「長照ABC據點」；data.gov.tw
//      網站/API 實測需 Authorization Key 或回 404，故直接抓衛福部地圖 CSV。
//   2. 內政部戶政司開放資料 ODRP014「村里戶數、單一年齡人口」
//      https://www.ris.gov.tw/rs-opendata/api/v1/datastore/ODRP014/{民國年月}
//      免金鑰、分頁（實測 11511 共 7,781 村里、4 頁，單頁抓取約 40 秒以上，
//      故背景抓取並快取於 data/population.json，未就緒時標示無法判讀）。
//   3. 1966 長照專線 https://1966.gov.tw/（週一至週五 8:30-12:00、
//      13:30-17:30，實測網站標示）。
// 個資：電子郵件、負責人等欄位一律丟棄，不回傳、不儲存；僅保留機構
//       公開服務電話（供民眾聯繫服務單位）。
// 缺口：每萬名長者單位數低於全國中位數僅為「相對缺口提示」，不是服務
//       品質或充足性認定；人口或量能資料缺漏一律「無法判讀」，不標安全。
// 上游抓取以系統 curl 子程序進行（與同系列專案一致）。
// OGC API - Features（/ogc）+ WFS 2.0（/wfs）+ WMS 1.3（/wms）：
//       collections 含全部機構點位、ABC／住宿／關懷據點與 14 類服務；
//       大量點位以 bbox＋分頁（limit/offset、count/startIndex）查詢。
// 本機 127.0.0.1 無登入，勿直接公開至網際網路。

#[cfg(feature = "mimalloc")]
service_core::define_global_allocator!();

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Json, Response},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod ai_feature;
mod ai_status;
#[allow(dead_code)]
mod pmtiles;
const INDEX: &str = include_str!("index.html");
const GIS_BASE: &str = "https://ltcpgis.mohw.gov.tw/csv";
const RIS_BASE: &str = "https://www.ris.gov.tw/rs-opendata/api/v1/datastore/ODRP014";
const APP_UA: &str = "Mozilla/5.0 (compatible; taiwan-longterm-care/1.2.0; open source)";
const FACILITY_TTL_SECS: u64 = 6 * 3600;
const POP_TTL_SECS: u64 = 24 * 3600;

/// (code, zh, en) for the 22 counties/cities.
const COUNTIES: &[(&str, &str, &str)] = &[
    ("63000", "臺北市", "Taipei City"),
    ("65000", "新北市", "New Taipei City"),
    ("68000", "桃園市", "Taoyuan City"),
    ("66000", "臺中市", "Taichung City"),
    ("67000", "臺南市", "Tainan City"),
    ("64000", "高雄市", "Kaohsiung City"),
    ("10002", "宜蘭縣", "Yilan County"),
    ("10004", "新竹縣", "Hsinchu County"),
    ("10005", "苗栗縣", "Miaoli County"),
    ("10007", "彰化縣", "Changhua County"),
    ("10008", "南投縣", "Nantou County"),
    ("10009", "雲林縣", "Yunlin County"),
    ("10010", "嘉義縣", "Chiayi County"),
    ("10013", "屏東縣", "Pingtung County"),
    ("10014", "臺東縣", "Taitung County"),
    ("10015", "花蓮縣", "Hualien County"),
    ("10016", "澎湖縣", "Penghu County"),
    ("10017", "基隆市", "Keelung City"),
    ("10018", "新竹市", "Hsinchu City"),
    ("10020", "嘉義市", "Chiayi City"),
    ("09007", "連江縣", "Lienchiang County"),
    ("09020", "金門縣", "Kinmen County"),
];

fn county_zh(code: &str) -> &'static str {
    COUNTIES.iter().find(|c| c.0 == code).map(|c| c.1).unwrap_or("")
}
fn county_en(code: &str) -> &'static str {
    COUNTIES.iter().find(|c| c.0 == code).map(|c| c.2).unwrap_or("")
}
fn county_code_of_name(name: &str) -> &'static str {
    let norm = name.replace('台', "臺");
    COUNTIES
        .iter()
        .find(|c| norm.starts_with(c.1))
        .map(|c| c.0)
        .unwrap_or("")
}

/// Service category key from a raw contracted-service label.
fn category_of(service: &str) -> Option<&'static str> {
    let s = service;
    if s.contains("日間照顧") {
        Some("daycare")
    } else if s.contains("小規模多機能") {
        Some("small_multi")
    } else if s.contains("家庭托顧") {
        Some("family_foster")
    } else if s.contains("團體家屋") {
        Some("group_home")
    } else if s.contains("居家服務") {
        Some("home_care")
    } else if s.contains("巷弄長照站") {
        Some("alley_station")
    } else if s.contains("個案管理") {
        Some("case_mgmt")
    } else if s.contains("交通接送") {
        Some("transport")
    } else if s.contains("喘息") {
        Some("respite")
    } else if s.contains("輔具") {
        Some("assistive")
    } else if s.contains("專業照護") {
        Some("professional")
    } else if s.contains("營養餐飲") {
        Some("meal")
    } else if s.contains("沐浴車") {
        Some("bath")
    } else if s.contains("家庭醫師") {
        Some("home_doctor")
    } else {
        None
    }
}

const CATEGORIES: &[&str] = &[
    "daycare", "home_care", "small_multi", "family_foster", "group_home",
    "alley_station", "case_mgmt", "transport", "respite", "assistive",
    "professional", "meal", "bath", "home_doctor",
];

#[derive(Clone, Serialize, Deserialize, Default)]
struct Facility {
    code: String,
    name: String,
    kind: String,
    county_code: String,
    county_zh: String,
    county_en: String,
    district_code: String,
    district_zh: String,
    address: String,
    lon: Option<f64>,
    lat: Option<f64>,
    abc: String,
    services: Vec<String>,
    categories: Vec<String>,
    phone: String,
    source: String, // abc | residential | ccare
    beds: Option<i64>,
    residents: Option<i64>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
struct Population {
    ym: String, // ROC yyyymm, e.g. 11511
    fetched_at: i64,
    // county_code -> (total, elderly65)
    counties: BTreeMap<String, (i64, i64)>,
}

#[derive(Default)]
struct Data {
    facilities: Vec<Facility>,
    fetched_at: i64,
    raw_rows: usize,
    skipped_rows: usize,
    last_error: String,
    population: Option<Population>,
    pop_fetching: bool,
    pop_error: String,
}

struct AppState {
    data: Mutex<Data>,
    last_activity: Mutex<Instant>,
}

fn now_epoch() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn csv_escape(s: &str) -> String {
    tw_data_utils::csv_escape(s)
}

/// Minimal RFC4180 CSV parser (quoted fields, embedded commas/newlines).
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    tw_data_utils::parse_csv(text)
}

fn col(header: &[String], name: &str) -> Option<usize> {
    header.iter().position(|h| h.trim() == name)
}
fn cell(row: &[String], idx: Option<usize>) -> String {
    idx.and_then(|i| row.get(i)).map(|s| s.trim().to_string()).unwrap_or_default()
}
/// Taiwan-area coordinate check (incl. Kinmen/Matsu/Penghu). Upstream rows
/// contain junk such as (1,1), (10010,10010050) and (165.5,27.9); anything
/// outside this box is treated as missing, never plotted.
fn valid_taiwan_coord(lon: f64, lat: f64) -> bool {
    lon.is_finite() && lat.is_finite() && (118.0..=122.1).contains(&lon) && (21.8..=26.4).contains(&lat)
}

/// Parse a lon/lat pair; both must be present and inside Taiwan, else none.
fn parse_coord_pair(lon_s: &str, lat_s: &str) -> (Option<f64>, Option<f64>) {
    match (lon_s.parse::<f64>(), lat_s.parse::<f64>()) {
        (Ok(lon), Ok(lat)) if valid_taiwan_coord(lon, lat) => (Some(lon), Some(lat)),
        _ => (None, None),
    }
}

/// District/township name from an address like "桃園市中壢區..." or
/// "宜蘭縣礁溪鄉...". Returns "" when the address has no such prefix
/// (common in res.csv); enrich_districts() then fills it from the code map.
fn district_zh_from_address(county_zh_name: &str, address: &str) -> String {
    let mut rest = address.trim();
    // Strip the facility county, then any other county prefix (upstream has
    // rows like "高雄市臺南市安平區..." for cross-county contracted units).
    for _ in 0..2 {
        let mut stripped = false;
        for name in std::iter::once(county_zh_name).chain(COUNTIES.iter().map(|c| c.1)) {
            for variant in [name.to_string(), name.replace('臺', "台")] {
                if let Some(r) = rest.strip_prefix(&variant) {
                    rest = r;
                    stripped = true;
                    break;
                }
            }
            if stripped {
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    let chars: Vec<char> = rest.chars().collect();
    // Prefer 區/鄉 endings: district names such as 平鎮區/新市區/左鎮區
    // contain 鎮/市 as their second character.
    for suffixes in [['區', '鄉'], ['鎮', '市']] {
        for i in 1..chars.len().min(5) {
            if suffixes.contains(&chars[i]) {
                return chars[..=i].iter().collect();
            }
        }
    }
    String::new()
}

/// Fill district names/codes across sources: ABC rows carry both the MOI
/// district code and a full address, so they define code<->name mapping;
/// residential rows often lack the address prefix, ccare rows lack the code.
fn enrich_districts(facilities: &mut [Facility]) {
    let mut code_to_name: HashMap<String, String> = HashMap::new();
    let mut county_name_to_code: HashMap<(String, String), String> = HashMap::new();
    for f in facilities.iter() {
        if !f.district_code.is_empty() && !f.district_zh.is_empty() {
            code_to_name.entry(f.district_code.clone()).or_insert_with(|| f.district_zh.clone());
            county_name_to_code
                .entry((f.county_code.clone(), f.district_zh.clone()))
                .or_insert_with(|| f.district_code.clone());
        }
    }
    for f in facilities.iter_mut() {
        if f.district_zh.is_empty() {
            if let Some(name) = code_to_name.get(&f.district_code) {
                f.district_zh = name.clone();
            }
        }
        if f.district_code.is_empty() && !f.district_zh.is_empty() {
            if let Some(code) =
                county_name_to_code.get(&(f.county_code.clone(), f.district_zh.clone()))
            {
                f.district_code = code.clone();
            }
        }
    }
}

/// Parse all.csv (ABC sites). E-mail / person fields are never read.
fn parse_abc(text: &str) -> (Vec<Facility>, usize, usize) {
    let rows = parse_csv(text);
    if rows.is_empty() {
        return (Vec::new(), 0, 0);
    }
    let h = &rows[0];
    let (c_name, c_code, c_kind, c_county, c_dist, c_addr, c_lon, c_lat, c_abc, c_svc, c_tel) = (
        col(h, "機構名稱"), col(h, "機構代碼"), col(h, "機構種類"), col(h, "縣市"),
        col(h, "區"), col(h, "地址全址"), col(h, "經度"), col(h, "緯度"),
        col(h, "O_ABC"), col(h, "特約服務項目"), col(h, "機構電話"),
    );
    let raw = rows.len() - 1;
    let mut skipped = 0usize;
    let mut by_code: HashMap<String, Facility> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for row in &rows[1..] {
        let code = cell(row, c_code);
        let county = cell(row, c_county);
        if code.is_empty() || county_zh(&county).is_empty() {
            skipped += 1; // malformed upstream row: cannot judge, drop
            continue;
        }
        let svc = cell(row, c_svc);
        let entry = by_code.entry(code.clone()).or_insert_with(|| {
            order.push(code.clone());
            let address = cell(row, c_addr);
            let (lon, lat) = parse_coord_pair(&cell(row, c_lon), &cell(row, c_lat));
            Facility {
                code: code.clone(),
                name: cell(row, c_name),
                kind: cell(row, c_kind),
                county_code: county.clone(),
                county_zh: county_zh(&county).to_string(),
                county_en: county_en(&county).to_string(),
                district_code: cell(row, c_dist),
                district_zh: district_zh_from_address(county_zh(&county), &address),
                address,
                lon,
                lat,
                abc: cell(row, c_abc),
                phone: cell(row, c_tel),
                source: "abc".to_string(),
                ..Default::default()
            }
        });
        if !svc.is_empty() && !entry.services.contains(&svc) {
            entry.services.push(svc.clone());
        }
        if let Some(cat) = category_of(&svc) {
            if !entry.categories.iter().any(|c| c == cat) {
                entry.categories.push(cat.to_string());
            }
        }
        if entry.lon.is_none() {
            let (lon, lat) = parse_coord_pair(&cell(row, c_lon), &cell(row, c_lat));
            entry.lon = lon;
            entry.lat = lat;
        }
        if entry.district_zh.is_empty() {
            entry.district_zh =
                district_zh_from_address(&entry.county_zh.clone(), &cell(row, c_addr));
        }
    }
    let facilities = order.iter().filter_map(|c| by_code.remove(c)).collect();
    (facilities, raw, skipped)
}

/// Parse res.csv (residential institutions with beds/residents).
fn parse_residential(text: &str) -> Vec<Facility> {
    let rows = parse_csv(text);
    if rows.is_empty() {
        return Vec::new();
    }
    let h = &rows[0];
    let (c_name, c_code, c_kind, c_county, c_dist, c_addr, c_lon, c_lat, c_tel, c_beds, c_res) = (
        col(h, "機構名稱"), col(h, "機構代碼"), col(h, "機構種類"), col(h, "縣市"),
        col(h, "區"), col(h, "地址全址"), col(h, "經度"), col(h, "緯度"),
        col(h, "機構電話"), col(h, "開放床數"), col(h, "現有住民"),
    );
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for row in &rows[1..] {
        let code = cell(row, c_code);
        let county = cell(row, c_county);
        if code.is_empty() || county_zh(&county).is_empty() || !seen.insert(code.clone()) {
            continue;
        }
        let address = cell(row, c_addr);
        let (lon, lat) = parse_coord_pair(&cell(row, c_lon), &cell(row, c_lat));
        out.push(Facility {
            code,
            name: cell(row, c_name),
            kind: cell(row, c_kind),
            county_code: county.clone(),
            county_zh: county_zh(&county).to_string(),
            county_en: county_en(&county).to_string(),
            district_code: cell(row, c_dist),
            district_zh: district_zh_from_address(county_zh(&county), &address),
            address,
            lon,
            lat,
            phone: cell(row, c_tel),
            source: "residential".to_string(),
            categories: vec!["residential".to_string()],
            beds: cell(row, c_beds).parse().ok(),
            residents: cell(row, c_res).parse().ok(),
            ..Default::default()
        });
    }
    out
}

/// Parse ccare.csv (community care stations; county given as name).
fn parse_ccare(text: &str) -> Vec<Facility> {
    let rows = parse_csv(text);
    if rows.is_empty() {
        return Vec::new();
    }
    let h = &rows[0];
    let (c_code, c_name, c_county, c_town, c_village, c_tel, c_addr, c_lon, c_lat) = (
        col(h, "代碼"), col(h, "名稱"), col(h, "縣市"), col(h, "鄉鎮市區"),
        col(h, "村里"), col(h, "電話"), col(h, "地址"), col(h, "經度"), col(h, "緯度"),
    );
    let mut out = Vec::new();
    for row in &rows[1..] {
        let county = county_code_of_name(&cell(row, c_county));
        if county.is_empty() {
            continue;
        }
        let (lon, lat) = parse_coord_pair(&cell(row, c_lon), &cell(row, c_lat));
        out.push(Facility {
            code: cell(row, c_code),
            name: cell(row, c_name),
            county_code: county.to_string(),
            county_zh: county_zh(county).to_string(),
            county_en: county_en(county).to_string(),
            district_zh: cell(row, c_town),
            address: cell(row, c_addr),
            lon,
            lat,
            phone: cell(row, c_tel),
            source: "ccare".to_string(),
            categories: vec!["community_station".to_string()],
            services: vec![format!("{} {}", cell(row, c_town), cell(row, c_village))],
            ..Default::default()
        });
    }
    out
}

fn curl_get(url: &str, max_secs: u64) -> Result<String, String> {
    let out = std::process::Command::new("curl")
        .args(["-s", "--compressed", "-A", APP_UA, "--max-time", &max_secs.to_string(), url])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("curl exit {:?}", out.status.code()));
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

fn ensure_facilities(state: &Arc<AppState>) -> Result<(), String> {
    {
        let d = state.data.lock().unwrap();
        if !d.facilities.is_empty() && now_epoch() - d.fetched_at < FACILITY_TTL_SECS as i64 {
            return Ok(());
        }
    }
    // Try on-disk cache first (data/*.csv, gitignored) if fresh enough.
    let mut texts: HashMap<&str, String> = HashMap::new();
    for name in ["all", "res", "ccare"] {
        let path = format!("data/{name}.csv");
        if let Ok(meta) = std::fs::metadata(&path) {
            if let Ok(mtime) = meta.modified() {
                if mtime.elapsed().map(|e| e.as_secs() < FACILITY_TTL_SECS).unwrap_or(false) {
                    if let Ok(t) = std::fs::read_to_string(&path) {
                        texts.insert(name, t);
                    }
                }
            }
        }
    }
    for name in ["all", "res", "ccare"] {
        if !texts.contains_key(name) {
            match curl_get(&format!("{GIS_BASE}/{name}.csv"), 60) {
                Ok(t) if t.len() > 1000 => {
                    let _ = std::fs::create_dir_all("data");
                    let _ = std::fs::write(format!("data/{name}.csv"), &t);
                    texts.insert(name, t);
                }
                Ok(_) => return Err(format!("upstream {name}.csv too small")),
                Err(e) => {
                    // Fall back to stale disk cache if present.
                    if let Ok(t) = std::fs::read_to_string(format!("data/{name}.csv")) {
                        texts.insert(name, t);
                    } else {
                        let mut d = state.data.lock().unwrap();
                        d.last_error = e.clone();
                        return Err(e);
                    }
                }
            }
        }
    }
    let (mut facilities, raw, skipped) = parse_abc(&texts["all"]);
    facilities.extend(parse_residential(&texts["res"]));
    facilities.extend(parse_ccare(&texts["ccare"]));
    enrich_districts(&mut facilities);
    if facilities.is_empty() {
        return Err("no facilities parsed".to_string());
    }
    let mut d = state.data.lock().unwrap();
    d.facilities = facilities;
    d.raw_rows = raw;
    d.skipped_rows = skipped;
    d.fetched_at = now_epoch();
    d.last_error = String::new();
    Ok(())
}

/// Civil date from epoch days (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    tw_data_utils::civil_from_days(z)
}

/// Candidate ROC yyyymm values, newest first (population data lags ~1 month).
fn candidate_yms() -> Vec<String> {
    let days = now_epoch().div_euclid(86_400);
    let (y, m, _) = civil_from_days(days);
    let mut out = Vec::new();
    let mut idx = y * 12 + (m as i64 - 1);
    for _ in 0..4 {
        let (yy, mm) = (idx.div_euclid(12), idx.rem_euclid(12) + 1);
        out.push(format!("{}{:02}", yy - 1911, mm));
        idx -= 1;
    }
    out
}

/// Sum one ODRP014 page into county totals. Returns total pages if valid.
fn accumulate_population_page(
    v: &Value,
    counties: &mut BTreeMap<String, (i64, i64)>,
) -> Option<usize> {
    if v.get("responseCode")?.as_str()? != "OD-0101-S" {
        return None;
    }
    let total_pages: usize = v.get("totalPage")?.as_str()?.parse().ok()?;
    for rec in v.get("responseData")?.as_array()? {
        let site = rec.get("site_id").and_then(|s| s.as_str()).unwrap_or("");
        let code = county_code_of_name(site);
        if code.is_empty() {
            continue;
        }
        let total: i64 = rec
            .get("people_total")
            .and_then(|s| s.as_str())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let mut elderly: i64 = 0;
        for age in 65..=99 {
            for sex in ["m", "f"] {
                let key = format!("people_age_{age:03}_{sex}");
                elderly += rec
                    .get(&key)
                    .and_then(|s| s.as_str())
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(0);
            }
        }
        for sex in ["m", "f"] {
            let key = format!("people_age_100up_{sex}");
            elderly += rec
                .get(&key)
                .and_then(|s| s.as_str())
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
        }
        let e = counties.entry(code.to_string()).or_insert((0, 0));
        e.0 += total;
        e.1 += elderly;
    }
    Some(total_pages)
}

fn fetch_population() -> Result<Population, String> {
    let mut last_err = String::new();
    for ym in candidate_yms() {
        let first = match curl_get(&format!("{RIS_BASE}/{ym}"), 180) {
            Ok(t) => t,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        let v: Value = match serde_json::from_str(&first) {
            Ok(v) => v,
            Err(e) => {
                last_err = e.to_string();
                continue;
            }
        };
        let mut counties = BTreeMap::new();
        let pages = match accumulate_population_page(&v, &mut counties) {
            Some(p) => p,
            None => {
                last_err = format!("no data for {ym}");
                continue;
            }
        };
        let mut ok = true;
        for page in 2..=pages {
            match curl_get(&format!("{RIS_BASE}/{ym}?page={page}"), 180)
                .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
            {
                Ok(v) => {
                    if accumulate_population_page(&v, &mut counties).is_none() {
                        ok = false;
                        break;
                    }
                }
                Err(e) => {
                    last_err = e;
                    ok = false;
                    break;
                }
            }
        }
        if ok && counties.len() >= 20 {
            return Ok(Population { ym, fetched_at: now_epoch(), counties });
        }
        last_err = format!("incomplete population for {ym}");
    }
    Err(last_err)
}

fn load_population_cache(state: &Arc<AppState>) {
    if let Ok(t) = std::fs::read_to_string("data/population.json") {
        if let Ok(p) = serde_json::from_str::<Population>(&t) {
            state.data.lock().unwrap().population = Some(p);
        }
    }
}

/// Start background population refresh if stale/absent. Never blocks.
fn maybe_refresh_population(state: &Arc<AppState>) {
    let start = {
        let mut d = state.data.lock().unwrap();
        let fresh = d
            .population
            .as_ref()
            .map(|p| now_epoch() - p.fetched_at < POP_TTL_SECS as i64)
            .unwrap_or(false);
        if fresh || d.pop_fetching {
            false
        } else {
            d.pop_fetching = true;
            true
        }
    };
    if start {
        let st = state.clone();
        std::thread::spawn(move || {
            let result = fetch_population();
            let mut d = st.data.lock().unwrap();
            d.pop_fetching = false;
            match result {
                Ok(p) => {
                    let _ = std::fs::create_dir_all("data");
                    if let Ok(s) = serde_json::to_string(&p) {
                        let _ = std::fs::write("data/population.json", s);
                    }
                    d.population = Some(p);
                    d.pop_error = String::new();
                }
                Err(e) => d.pop_error = e,
            }
        });
    }
}

fn median(mut vals: Vec<f64>) -> Option<f64> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = vals.len();
    Some(if n % 2 == 1 { vals[n / 2] } else { (vals[n / 2 - 1] + vals[n / 2]) / 2.0 })
}

fn per_10k(count: i64, elderly: i64) -> Option<f64> {
    if elderly <= 0 {
        None
    } else {
        Some((count as f64 * 10_000.0 / elderly as f64 * 100.0).round() / 100.0)
    }
}

/// County summary rows with gap hints. Missing population => cannot_judge.
fn summary_rows(data: &Data) -> Vec<Value> {
    #[derive(Default)]
    struct Agg {
        abc_total: i64,
        a: i64,
        b: i64,
        c: i64,
        cats: HashMap<String, i64>,
        residential: i64,
        beds: i64,
        residents: i64,
        ccare: i64,
    }
    let mut agg: HashMap<String, Agg> = HashMap::new();
    for f in &data.facilities {
        let e = agg.entry(f.county_code.clone()).or_default();
        match f.source.as_str() {
            "abc" => {
                e.abc_total += 1;
                match f.abc.as_str() {
                    "A" => e.a += 1,
                    "B" => e.b += 1,
                    "C" => e.c += 1,
                    _ => {}
                }
                for cat in &f.categories {
                    *e.cats.entry(cat.clone()).or_insert(0) += 1;
                }
            }
            "residential" => {
                e.residential += 1;
                e.beds += f.beds.unwrap_or(0);
                e.residents += f.residents.unwrap_or(0);
            }
            "ccare" => e.ccare += 1,
            _ => {}
        }
    }
    let pop = data.population.as_ref();
    // National medians of per-10k-elderly rates (only where population known).
    let med = |pick: &dyn Fn(&Agg) -> i64| -> Option<f64> {
        let vals: Vec<f64> = COUNTIES
            .iter()
            .filter_map(|(code, _, _)| {
                let elderly = pop?.counties.get(*code)?.1;
                per_10k(pick(agg.get(*code)?), elderly)
            })
            .collect();
        median(vals)
    };
    let med_daycare = med(&|a: &Agg| *a.cats.get("daycare").unwrap_or(&0));
    let med_home = med(&|a: &Agg| *a.cats.get("home_care").unwrap_or(&0));
    let med_beds = med(&|a: &Agg| a.beds);

    COUNTIES
        .iter()
        .map(|(code, zh, en)| {
            let a = agg.get(*code);
            let (total_pop, elderly) = pop
                .and_then(|p| p.counties.get(*code))
                .map(|(t, e)| (Some(*t), Some(*e)))
                .unwrap_or((None, None));
            let daycare = a.map(|x| *x.cats.get("daycare").unwrap_or(&0)).unwrap_or(0);
            let home = a.map(|x| *x.cats.get("home_care").unwrap_or(&0)).unwrap_or(0);
            let beds = a.map(|x| x.beds).unwrap_or(0);
            let rate = |n: i64| elderly.and_then(|e| per_10k(n, e));
            let hint = |r: Option<f64>, m: Option<f64>| -> &'static str {
                match (r, m) {
                    (Some(r), Some(m)) if r < m => "below_median_gap_hint",
                    (Some(_), Some(_)) => "at_or_above_median",
                    _ => "cannot_judge",
                }
            };
            let mut cats = serde_json::Map::new();
            for cat in CATEGORIES {
                cats.insert(
                    cat.to_string(),
                    json!(a.map(|x| *x.cats.get(*cat).unwrap_or(&0)).unwrap_or(0)),
                );
            }
            json!({
                "county_code": code,
                "county_zh": zh,
                "county_en": en,
                "abc_total": a.map(|x| x.abc_total).unwrap_or(0),
                "a_sites": a.map(|x| x.a).unwrap_or(0),
                "b_sites": a.map(|x| x.b).unwrap_or(0),
                "c_sites": a.map(|x| x.c).unwrap_or(0),
                "categories": cats,
                "residential_institutions": a.map(|x| x.residential).unwrap_or(0),
                "beds": beds,
                "residents": a.map(|x| x.residents).unwrap_or(0),
                "occupancy_pct": if beds > 0 {
                    json!((a.map(|x| x.residents).unwrap_or(0) as f64 * 1000.0 / beds as f64).round() / 10.0)
                } else { Value::Null },
                "community_stations": a.map(|x| x.ccare).unwrap_or(0),
                "population_total": total_pop,
                "elderly_65plus": elderly,
                "elderly_share_pct": match (total_pop, elderly) {
                    (Some(t), Some(e)) if t > 0 =>
                        json!((e as f64 * 1000.0 / t as f64).round() / 10.0),
                    _ => Value::Null,
                },
                "daycare_per_10k_elderly": rate(daycare),
                "home_care_per_10k_elderly": rate(home),
                "beds_per_10k_elderly": rate(beds),
                "gap_hints": {
                    "daycare": hint(rate(daycare), med_daycare),
                    "home_care": hint(rate(home), med_home),
                    "beds": hint(rate(beds), med_beds),
                },
                "judgement": if elderly.is_some() { "relative_comparison_only" } else { "cannot_judge" },
            })
        })
        .collect()
}

#[derive(Deserialize, Default)]
struct FacilityQuery {
    county: Option<String>,
    district: Option<String>,
    category: Option<String>,
    abc: Option<String>,
    source: Option<String>,
    q: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}

#[derive(Deserialize, Default)]
struct DistrictQuery {
    county: Option<String>,
}

fn filter_facilities<'a>(data: &'a Data, q: &FacilityQuery) -> Vec<&'a Facility> {
    let needle = q.q.clone().unwrap_or_default();
    let needle_lc = needle.to_lowercase();
    data.facilities
        .iter()
        .filter(|f| {
            q.county.as_ref().map(|c| &f.county_code == c || &f.county_zh == c).unwrap_or(true)
                && q.district
                    .as_ref()
                    .map(|d| &f.district_code == d || &f.district_zh == d)
                    .unwrap_or(true)
                && q.category
                    .as_ref()
                    .map(|c| f.categories.iter().any(|x| x == c))
                    .unwrap_or(true)
                && q.abc.as_ref().map(|a| &f.abc == a).unwrap_or(true)
                && q.source.as_ref().map(|s| &f.source == s).unwrap_or(true)
                && (needle.is_empty()
                    // Common keyword aliases: 日照 = day care, etc.
                    || (needle.contains("日照") && f.categories.iter().any(|c| c == "daycare"))
                    || (needle.contains("關懷據點")
                        && f.categories.iter().any(|c| c == "community_station"))
                    || (needle.contains("住宿") && f.categories.iter().any(|c| c == "residential"))
                    || (needle.contains("居家") && f.categories.iter().any(|c| c == "home_care"))
                    || f.name.contains(&needle)
                    || f.address.contains(&needle)
                    || f.district_zh.contains(&needle)
                    || f.county_zh.contains(&needle)
                    || f.phone.contains(&needle)
                    || f.services.iter().any(|s| s.contains(&needle))
                    || f.code.to_lowercase().contains(&needle_lc)
                    || f.county_en.to_lowercase().contains(&needle_lc)
                    || f.categories.iter().any(|c| c.contains(&needle_lc)))
        })
        .collect()
}

async fn index_page() -> Html<&'static str> {
    Html(INDEX)
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    let d = state.data.lock().unwrap();
    Json(json!({
        "status": "ok",
        "service": "taiwan-longterm-care",
        "version": env!("CARGO_PKG_VERSION"),
        "facilities_loaded": d.facilities.len(),
        "population_ym": d.population.as_ref().map(|p| p.ym.clone()),
        "population_fetching": d.pop_fetching,
    }))
}

async fn api_summary(State(state): State<Arc<AppState>>) -> Response {
    if let Err(e) = ensure_facilities(&state) {
        return (StatusCode::BAD_GATEWAY, Json(json!({
            "error": "upstream_unavailable", "detail": e, "judgement": "cannot_judge"
        }))).into_response();
    }
    maybe_refresh_population(&state);
    let d = state.data.lock().unwrap();
    let rows = summary_rows(&d);
    let totals = json!({
        "abc_facilities": d.facilities.iter().filter(|f| f.source == "abc").count(),
        "residential_institutions": d.facilities.iter().filter(|f| f.source == "residential").count(),
        "community_stations": d.facilities.iter().filter(|f| f.source == "ccare").count(),
        "raw_abc_rows": d.raw_rows,
        "skipped_malformed_rows": d.skipped_rows,
        "with_valid_taiwan_coords": d.facilities.iter()
            .filter(|f| matches!((f.lon, f.lat), (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat)))
            .count(),
        "without_valid_taiwan_coords": d.facilities.iter()
            .filter(|f| !matches!((f.lon, f.lat), (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat)))
            .count(),
    });
    Json(json!({
        "fetched_at": d.fetched_at,
        "population": {
            "ym_roc": d.population.as_ref().map(|p| p.ym.clone()),
            "fetching": d.pop_fetching,
            "error": d.pop_error,
            "status": if d.population.is_some() { "ready" } else { "cannot_judge" },
        },
        "totals": totals,
        "counties": rows,
        "note": "Below-median rates are relative gap hints only, not adequacy or quality findings. Missing data means cannot judge, never safe.",
    })).into_response()
}

async fn api_facilities(
    State(state): State<Arc<AppState>>,
    Query(q): Query<FacilityQuery>,
) -> Response {
    if let Err(e) = ensure_facilities(&state) {
        return (StatusCode::BAD_GATEWAY, Json(json!({
            "error": "upstream_unavailable", "detail": e, "judgement": "cannot_judge"
        }))).into_response();
    }
    let d = state.data.lock().unwrap();
    let all = filter_facilities(&d, &q);
    let limit = q.limit.unwrap_or(200).min(2000);
    let offset = q.offset.unwrap_or(0).min(all.len());
    let page: Vec<_> = all.iter().skip(offset).take(limit).collect();
    Json(json!({
        "total": all.len(),
        "returned": page.len(),
        "offset": offset,
        "limit": limit,
        "facilities": page,
    })).into_response()
}

/// District/township options for the county+district quick search.
/// English labels are built client-side from county_en + district_code so
/// English mode stays CJK-free; district_zh is for zh-TW mode / API users.
async fn api_districts(
    State(state): State<Arc<AppState>>,
    Query(q): Query<DistrictQuery>,
) -> Response {
    if let Err(e) = ensure_facilities(&state) {
        return (StatusCode::BAD_GATEWAY, Json(json!({
            "error": "upstream_unavailable", "detail": e, "judgement": "cannot_judge"
        }))).into_response();
    }
    let d = state.data.lock().unwrap();
    let mut agg: BTreeMap<(String, String, String), Value> = BTreeMap::new();
    for f in &d.facilities {
        if f.district_zh.is_empty() && f.district_code.is_empty() {
            continue;
        }
        if let Some(c) = &q.county {
            if &f.county_code != c && &f.county_zh != c {
                continue;
            }
        }
        // Code-less rows key by name too, so distinct districts never collapse.
        let key = (
            f.county_code.clone(),
            f.district_code.clone(),
            if f.district_code.is_empty() { f.district_zh.clone() } else { String::new() },
        );
        let entry = agg.entry(key).or_insert_with(|| json!({
            "county_code": f.county_code, "county_zh": f.county_zh,
            "county_en": f.county_en, "district_code": f.district_code,
            "district_zh": f.district_zh, "facilities": 0,
        }));
        entry["facilities"] = json!(entry["facilities"].as_i64().unwrap_or(0) + 1);
        if entry["district_zh"].as_str().unwrap_or("").is_empty() && !f.district_zh.is_empty() {
            entry["district_zh"] = json!(f.district_zh);
        }
    }
    let districts: Vec<Value> = agg.into_values().collect();
    Json(json!({"total": districts.len(), "districts": districts})).into_response()
}

/// Compact map points for MapLibre GL JS clustering. Only facilities whose
/// coordinates pass the Taiwan check are returned; the count excluded is
/// reported so the UI can say so instead of silently dropping them.
async fn api_map_points(
    State(state): State<Arc<AppState>>,
    Query(q): Query<FacilityQuery>,
) -> Response {
    if let Err(e) = ensure_facilities(&state) {
        return (StatusCode::BAD_GATEWAY, Json(json!({
            "error": "upstream_unavailable", "detail": e, "judgement": "cannot_judge"
        }))).into_response();
    }
    let d = state.data.lock().unwrap();
    let all = filter_facilities(&d, &q);
    let limit = q.limit.unwrap_or(20_000).min(20_000);
    let mut points = Vec::new();
    let mut excluded = 0usize;
    for f in &all {
        match (f.lon, f.lat) {
            (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat) => {
                if points.len() < limit {
                    points.push(json!({
                        "code": f.code, "name": f.name,
                        "county_code": f.county_code, "county_zh": f.county_zh,
                        "county_en": f.county_en, "district_code": f.district_code,
                        "district_zh": f.district_zh, "address": f.address,
                        "phone": f.phone, "lon": lon, "lat": lat, "abc": f.abc,
                        "source": f.source, "categories": f.categories, "beds": f.beds,
                    }));
                }
            }
            _ => excluded += 1,
        }
    }
    Json(json!({
        "total": all.len(),
        "returned": points.len(),
        "excluded_no_valid_taiwan_coords": excluded,
        "points": points,
    })).into_response()
}

async fn api_geojson(
    State(state): State<Arc<AppState>>,
    Query(q): Query<FacilityQuery>,
) -> Response {
    if let Err(e) = ensure_facilities(&state) {
        return (StatusCode::BAD_GATEWAY, Json(json!({
            "error": "upstream_unavailable", "detail": e, "judgement": "cannot_judge"
        }))).into_response();
    }
    let d = state.data.lock().unwrap();
    let features: Vec<Value> = filter_facilities(&d, &q)
        .iter()
        .filter_map(|f| {
            if !matches!((f.lon, f.lat), (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat)) {
                return None;
            }
            Some(json!({
                "type": "Feature",
                "geometry": {"type": "Point", "coordinates": [f.lon?, f.lat?]},
                "properties": {
                    "code": f.code, "name": f.name, "county_code": f.county_code,
                    "county_zh": f.county_zh, "county_en": f.county_en,
                    "district_code": f.district_code, "district_zh": f.district_zh,
                    "abc": f.abc, "categories": f.categories, "source": f.source,
                    "address": f.address, "phone": f.phone,
                }
            }))
        })
        .collect();
    Json(json!({"type": "FeatureCollection", "features": features})).into_response()
}

async fn api_facilities_csv(
    State(state): State<Arc<AppState>>,
    Query(q): Query<FacilityQuery>,
) -> Response {
    if let Err(e) = ensure_facilities(&state) {
        return (StatusCode::BAD_GATEWAY, format!("cannot_judge: {e}")).into_response();
    }
    let d = state.data.lock().unwrap();
    let mut out = String::from(
        "code,name,county_code,county_zh,county_en,district_code,district_zh,abc,source,categories,address,phone,lon,lat,beds,residents\n",
    );
    for f in filter_facilities(&d, &q) {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            csv_escape(&f.code), csv_escape(&f.name), f.county_code,
            csv_escape(&f.county_zh), csv_escape(&f.county_en),
            f.district_code, csv_escape(&f.district_zh), f.abc, f.source,
            csv_escape(&f.categories.join(";")), csv_escape(&f.address),
            csv_escape(&f.phone),
            f.lon.map(|v| v.to_string()).unwrap_or_default(),
            f.lat.map(|v| v.to_string()).unwrap_or_default(),
            f.beds.map(|v| v.to_string()).unwrap_or_default(),
            f.residents.map(|v| v.to_string()).unwrap_or_default(),
        ));
    }
    (
        [(header::CONTENT_TYPE, "text/csv; charset=utf-8"),
         (header::CONTENT_DISPOSITION, "attachment; filename=\"longterm-care-facilities.csv\"")],
        out,
    ).into_response()
}

async fn api_summary_csv(State(state): State<Arc<AppState>>) -> Response {
    if let Err(e) = ensure_facilities(&state) {
        return (StatusCode::BAD_GATEWAY, format!("cannot_judge: {e}")).into_response();
    }
    maybe_refresh_population(&state);
    let d = state.data.lock().unwrap();
    let mut out = String::from(
        "county_code,county_zh,county_en,abc_total,a_sites,b_sites,c_sites,daycare,home_care,residential_institutions,beds,residents,community_stations,population_total,elderly_65plus,elderly_share_pct,daycare_per_10k_elderly,home_care_per_10k_elderly,beds_per_10k_elderly,judgement\n",
    );
    for r in summary_rows(&d) {
        let s = |k: &str| match &r[k] {
            Value::Null => String::new(),
            Value::String(v) => csv_escape(v),
            v => v.to_string(),
        };
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            s("county_code"), s("county_zh"), s("county_en"), s("abc_total"),
            s("a_sites"), s("b_sites"), s("c_sites"),
            r["categories"]["daycare"], r["categories"]["home_care"],
            s("residential_institutions"), s("beds"), s("residents"),
            s("community_stations"), s("population_total"), s("elderly_65plus"),
            s("elderly_share_pct"), s("daycare_per_10k_elderly"),
            s("home_care_per_10k_elderly"), s("beds_per_10k_elderly"), s("judgement"),
        ));
    }
    (
        [(header::CONTENT_TYPE, "text/csv; charset=utf-8"),
         (header::CONTENT_DISPOSITION, "attachment; filename=\"longterm-care-summary.csv\"")],
        out,
    ).into_response()
}

async fn api_hotline() -> Json<Value> {
    Json(json!({
        "hotline": "1966",
        "name_zh": "長照專線",
        "name_en": "Long-term Care Hotline",
        "hours_zh": "週一至週五 8:30-12:00、13:30-17:30",
        "hours_en": "Mon-Fri 08:30-12:00, 13:30-17:30",
        "first_5_minutes_free": true,
        "official_site": "https://1966.gov.tw/",
        "note": "Call 1966 to apply for long-term care assessment and services. Verify current hours on the official site.",
    }))
}

async fn api_sources(State(state): State<Arc<AppState>>) -> Json<Value> {
    let d = state.data.lock().unwrap();
    Json(json!({
        "sources": [
            {"name": "MOHW Long-term Care Resource GIS (ABC sites / residential / community stations)",
             "url": "https://ltcpgis.mohw.gov.tw/", "key_required": false,
             "files": ["csv/all.csv", "csv/res.csv", "csv/ccare.csv"],
             "also_on": "data.gov.tw dataset 88270 (API required a key when tested 2026-12-26)"},
            {"name": "Dept. of Household Registration ODRP014 (population by single year of age)",
             "url": RIS_BASE, "key_required": false,
             "population_ym_roc": d.population.as_ref().map(|p| p.ym.clone())},
            {"name": "1966 Long-term Care Hotline", "url": "https://1966.gov.tw/",
             "key_required": false},
        ],
        "facilities_fetched_at": d.fetched_at,
        "last_error": d.last_error,
        "population_error": d.pop_error,
    }))
}

// ---- v1.2.0 OGC API - Features / WFS 2.0 / WMS 1.3 ----
//
// Collections: `facilities` (all ~17k points), `abc`, `residential`,
// `community_station`, plus the 14 contracted-service categories. A facility
// with several contracted services appears in each of its category
// collections, so category counts sum to more than the facility total.
// Large point counts are handled by pagination everywhere: OGC items
// default limit=100 (max 1000) with next/prev links and numberMatched;
// WFS GetFeature count default 1000 (max 5000) + startIndex, and
// resultType=hits returns the count only. Use bbox to narrow before paging.
// Facilities without valid Taiwan coordinates keep geometry=null in
// OGC/WFS output, are excluded by any bbox filter, and are not drawn by WMS;
// absence of a point never means no service exists (cannot judge).

const OGC_COLLECTIONS: &[&str] = &[
    "facilities", "abc", "residential", "community_station",
    "daycare", "home_care", "small_multi", "family_foster", "group_home",
    "alley_station", "case_mgmt", "transport", "respite", "assistive",
    "professional", "meal", "bath", "home_doctor",
];

fn ogc_collection_title(id: &str) -> (&'static str, &'static str) {
    match id {
        "facilities" => ("全部長照機構點位", "All long-term care facility points"),
        "abc" => ("長照 ABC 據點", "Long-term care ABC sites"),
        "residential" => ("住宿式機構", "Residential institutions"),
        "community_station" => ("社區照顧關懷據點", "Community care stations"),
        "daycare" => ("日間照顧", "Day care"),
        "home_care" => ("居家服務", "Home care"),
        "small_multi" => ("小規模多機能", "Small-scale multi-function care"),
        "family_foster" => ("家庭托顧", "Family foster care"),
        "group_home" => ("團體家屋", "Group homes"),
        "alley_station" => ("巷弄長照站", "Alley long-term care stations"),
        "case_mgmt" => ("個案管理", "Case management"),
        "transport" => ("交通接送", "Transportation"),
        "respite" => ("喘息服務", "Respite care"),
        "assistive" => ("輔具服務", "Assistive devices"),
        "professional" => ("專業照護", "Professional care"),
        "meal" => ("營養餐飲", "Meal service"),
        "bath" => ("沐浴車", "Bathing vehicle"),
        "home_doctor" => ("家庭醫師", "Home doctor"),
        _ => ("", ""),
    }
}

fn in_collection(f: &Facility, id: &str) -> bool {
    match id {
        "facilities" => true,
        "abc" => f.source == "abc",
        "residential" => f.source == "residential",
        "community_station" => f.source == "ccare",
        _ => f.categories.iter().any(|c| c == id),
    }
}

/// Stable feature id; source prefix avoids cross-source code collisions.
fn feature_id(f: &Facility) -> String {
    if f.code.is_empty() {
        format!("{}:{}", f.source, f.name)
    } else {
        format!("{}:{}", f.source, f.code)
    }
}

fn xml_escape(s: &str) -> String {
    tw_data_utils::xml_escape(s)
}

/// Parse "minx,miny,maxx,maxy" (extra CRS element tolerated, ignored here).
fn parse_bbox(s: &str) -> Option<(f64, f64, f64, f64)> {
    ogc_features::parse_bbox_tuple(s)
}

fn facility_in_bbox(f: &Facility, bb: Option<(f64, f64, f64, f64)>) -> bool {
    match bb {
        None => true,
        Some((minx, miny, maxx, maxy)) => match (f.lon, f.lat) {
            (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat) => {
                lon >= minx && lon <= maxx && lat >= miny && lat <= maxy
            }
            _ => false,
        },
    }
}

fn facility_feature(f: &Facility) -> Value {
    let geometry = match (f.lon, f.lat) {
        (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat) => {
            json!({"type": "Point", "coordinates": [lon, lat]})
        }
        _ => Value::Null,
    };
    json!({
        "type": "Feature",
        "id": feature_id(f),
        "geometry": geometry,
        "properties": {
            "code": f.code, "name": f.name, "kind": f.kind,
            "county_code": f.county_code, "county_zh": f.county_zh,
            "county_en": f.county_en, "district_code": f.district_code,
            "district_zh": f.district_zh, "address": f.address,
            "abc": f.abc, "source": f.source, "categories": f.categories,
            "services": f.services, "phone": f.phone,
            "beds": f.beds, "residents": f.residents,
        }
    })
}

fn collection_json(id: &str, facilities: &[Facility]) -> Value {
    let (zh, en) = ogc_collection_title(id);
    let rows: Vec<&Facility> = facilities.iter().filter(|f| in_collection(f, id)).collect();
    let with_coords = rows.iter()
        .filter(|f| matches!((f.lon, f.lat), (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat)))
        .count();
    json!({
        "id": id,
        "title": format!("{en} / {zh}"),
        "description": "MOHW long-term care facility points. A facility with several contracted services appears in each of its category collections. Points without valid Taiwan coordinates have null geometry and are excluded by bbox/WMS; absence never means no service (cannot judge).",
        "itemType": "feature",
        "crs": ["http://www.opengis.net/def/crs/OGC/1.3/CRS84"],
        "extent": {"spatial": {"bbox": [[118.0, 21.0, 122.1, 26.5]],
            "crs": "http://www.opengis.net/def/crs/OGC/1.3/CRS84"}},
        "numberMatched": rows.len(),
        "withCoordinates": with_coords,
        "links": [
            {"href": format!("/ogc/collections/{id}/items"), "rel": "items",
             "type": "application/geo+json", "title": "Features"},
            {"href": format!("/ogc/collections/{id}"), "rel": "self",
             "type": "application/json"}
        ]
    })
}

#[derive(Deserialize, Default)]
struct OgcQ {
    limit: Option<usize>,
    offset: Option<usize>,
    bbox: Option<String>,
    county: Option<String>,
    district: Option<String>,
    q: Option<String>,
}

/// Select one collection's facilities with county/district/q/bbox filters.
/// Returns Err on a malformed bbox instead of silently ignoring it.
fn ogc_select<'a>(
    facilities: &'a [Facility],
    id: &str,
    q: &OgcQ,
) -> Result<Vec<&'a Facility>, String> {
    let bb = match &q.bbox {
        Some(s) => Some(parse_bbox(s).ok_or_else(|| format!("invalid bbox: {s}"))?),
        None => None,
    };
    let fq = FacilityQuery {
        county: q.county.clone(),
        district: q.district.clone(),
        q: q.q.clone(),
        ..Default::default()
    };
    // Reuse the keyword/county/district semantics of /api/facilities.
    let needle = fq.q.clone().unwrap_or_default();
    let needle_lc = needle.to_lowercase();
    Ok(facilities
        .iter()
        .filter(|f| in_collection(f, id))
        .filter(|f| {
            fq.county.as_ref().map(|c| &f.county_code == c || &f.county_zh == c).unwrap_or(true)
                && fq.district.as_ref()
                    .map(|d| &f.district_code == d || &f.district_zh == d)
                    .unwrap_or(true)
                && (needle.is_empty()
                    || (needle.contains("日照") && f.categories.iter().any(|c| c == "daycare"))
                    || (needle.contains("關懷據點")
                        && f.categories.iter().any(|c| c == "community_station"))
                    || (needle.contains("住宿") && f.categories.iter().any(|c| c == "residential"))
                    || (needle.contains("居家") && f.categories.iter().any(|c| c == "home_care"))
                    || f.name.contains(&needle)
                    || f.address.contains(&needle)
                    || f.district_zh.contains(&needle)
                    || f.county_zh.contains(&needle)
                    || f.phone.contains(&needle)
                    || f.services.iter().any(|s| s.contains(&needle))
                    || f.code.to_lowercase().contains(&needle_lc)
                    || f.county_en.to_lowercase().contains(&needle_lc)
                    || f.categories.iter().any(|c| c.contains(&needle_lc)))
        })
        .filter(|f| facility_in_bbox(f, bb))
        .collect())
}

fn ogc_problem(status: StatusCode, code: &str, description: &str) -> Response {
    (status, Json(json!({"code": code, "description": description}))).into_response()
}

fn ogc_upstream_error(state: &Arc<AppState>) -> Option<Response> {
    ensure_facilities(state).err().map(|e| {
        ogc_problem(
            StatusCode::BAD_GATEWAY,
            "UpstreamUnavailable",
            &format!("cannot_judge: {e}"),
        )
    })
}

async fn ogc_landing() -> Json<Value> {
    Json(json!({
        "title": "Taiwan Long-term Care OGC API - Features",
        "description": "MOHW long-term care facility points (ABC sites, residential institutions, community care stations, 14 contracted-service categories) as OGC collections. Default page size is 100 (max 1000); use bbox plus limit/offset for the ~17k points. Absence of a point never means no service (cannot judge). Apply for care via the 1966 hotline.",
        "links": [
            {"href": "/ogc", "rel": "self", "type": "application/json"},
            {"href": "/ogc/conformance", "rel": "conformance", "type": "application/json"},
            {"href": "/ogc/collections", "rel": "data", "type": "application/json"},
            {"href": "/wfs?service=WFS&version=2.0.0&request=GetCapabilities",
             "rel": "wfs", "type": "application/xml"},
            {"href": "/wms?service=WMS&version=1.3.0&request=GetCapabilities",
             "rel": "wms", "type": "application/xml"}
        ]
    }))
}

async fn ogc_conformance() -> Json<Value> {
    Json(json!({"conformsTo": ogc_features::CONFORMANCE}))
}

async fn ogc_collections(State(state): State<Arc<AppState>>) -> Response {
    if let Some(r) = ogc_upstream_error(&state) {
        return r;
    }
    let d = state.data.lock().unwrap();
    let cols: Vec<Value> = OGC_COLLECTIONS.iter()
        .map(|c| collection_json(c, &d.facilities)).collect();
    Json(json!({"collections": cols,
        "links": [{"href": "/ogc/collections", "rel": "self", "type": "application/json"}]}))
        .into_response()
}

async fn ogc_collection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    if !OGC_COLLECTIONS.contains(&id.as_str()) {
        return ogc_problem(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    }
    if let Some(r) = ogc_upstream_error(&state) {
        return r;
    }
    let d = state.data.lock().unwrap();
    Json(collection_json(&id, &d.facilities)).into_response()
}

async fn ogc_items(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(q): Query<OgcQ>,
) -> Response {
    if !OGC_COLLECTIONS.contains(&id.as_str()) {
        return ogc_problem(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    }
    if let Some(r) = ogc_upstream_error(&state) {
        return r;
    }
    let d = state.data.lock().unwrap();
    let rows = match ogc_select(&d.facilities, &id, &q) {
        Ok(r) => r,
        Err(e) => return ogc_problem(StatusCode::BAD_REQUEST, "InvalidParameterValue", &e),
    };
    let matched = rows.len();
    let limit = q.limit.unwrap_or(100).clamp(1, 1000);
    let offset = q.offset.unwrap_or(0);
    let page: Vec<Value> = rows.iter().skip(offset).take(limit)
        .map(|f| facility_feature(f)).collect();
    let returned = page.len();
    // Preserve active filters in pagination links.
    let mut extra = String::new();
    if let Some(v) = &q.bbox { extra.push_str(&format!("&bbox={v}")); }
    if let Some(v) = &q.county { extra.push_str(&format!("&county={v}")); }
    if let Some(v) = &q.district { extra.push_str(&format!("&district={v}")); }
    if let Some(v) = &q.q { extra.push_str(&format!("&q={v}")); }
    let mut links = vec![json!({
        "href": format!("/ogc/collections/{id}/items?limit={limit}&offset={offset}{extra}"),
        "rel": "self", "type": "application/geo+json"})];
    if offset + returned < matched {
        links.push(json!({
            "href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}{extra}",
                offset + returned),
            "rel": "next", "type": "application/geo+json"}));
    }
    if offset > 0 {
        links.push(json!({
            "href": format!("/ogc/collections/{id}/items?limit={limit}&offset={}{extra}",
                offset.saturating_sub(limit)),
            "rel": "prev", "type": "application/geo+json"}));
    }
    ([(header::CONTENT_TYPE, "application/geo+json")],
     Json(json!({"type": "FeatureCollection", "features": page,
        "numberMatched": matched, "numberReturned": returned, "links": links})))
        .into_response()
}

async fn ogc_item(
    State(state): State<Arc<AppState>>,
    Path((id, fid)): Path<(String, String)>,
) -> Response {
    if !OGC_COLLECTIONS.contains(&id.as_str()) {
        return ogc_problem(StatusCode::NOT_FOUND, "NotFound", "unknown collection");
    }
    if let Some(r) = ogc_upstream_error(&state) {
        return r;
    }
    let d = state.data.lock().unwrap();
    match d.facilities.iter()
        .find(|f| in_collection(f, &id) && (feature_id(f) == fid || f.code == fid))
    {
        Some(f) => ([(header::CONTENT_TYPE, "application/geo+json")],
                    Json(facility_feature(f))).into_response(),
        None => ogc_problem(StatusCode::NOT_FOUND, "NotFound", "unknown feature"),
    }
}

fn kv_lower(q: &HashMap<String, String>) -> HashMap<String, String> {
    q.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect()
}

fn xml_response(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8")], body).into_response()
}

fn ows_exception(status: StatusCode, msg: &str) -> Response {
    (status, [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
     format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ows:ExceptionReport xmlns:ows=\"http://www.opengis.net/ows/1.1\" version=\"1.1.0\"><ows:Exception exceptionCode=\"InvalidParameterValue\"><ows:ExceptionText>{}</ows:ExceptionText></ows:Exception></ows:ExceptionReport>",
        xml_escape(msg))).into_response()
}

/// WFS bbox is lon,lat for CRS84; a trailing EPSG:4326 CRS element means
/// the client sent lat,lon axis order, so swap back to lon,lat.
fn wfs_bbox(s: &str) -> Option<(f64, f64, f64, f64)> {
    let bb = parse_bbox(s)?;
    if s.to_uppercase().contains("4326") {
        Some((bb.1, bb.0, bb.3, bb.2))
    } else {
        Some(bb)
    }
}

async fn wfs(
    State(state): State<Arc<AppState>>,
    Query(raw): Query<HashMap<String, String>>,
) -> Response {
    let q = kv_lower(&raw);
    let req = q.get("request").map(|s| s.to_lowercase()).unwrap_or_default();
    match req.as_str() {
        "getcapabilities" => {
            let types: String = OGC_COLLECTIONS.iter().map(|c| {
                let (zh, en) = ogc_collection_title(c);
                format!("<FeatureType><Name>longtermcare:{c}</Name><Title>{} / {}</Title><DefaultCRS>urn:ogc:def:crs:OGC:1.3:CRS84</DefaultCRS><WGS84BoundingBox><LowerCorner>118.0 21.0</LowerCorner><UpperCorner>122.1 26.5</UpperCorner></WGS84BoundingBox></FeatureType>",
                    xml_escape(en), xml_escape(zh))
            }).collect();
            xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WFS_Capabilities xmlns=\"http://www.opengis.net/wfs/2.0\" xmlns:ows=\"http://www.opengis.net/ows/1.1\" xmlns:longtermcare=\"https://github.com/thorughbred78ai-svg/taiwan-longterm-care\" version=\"2.0.0\"><ows:ServiceIdentification><ows:Title>Taiwan Long-term Care WFS</ows:Title><ows:Abstract>MOHW long-term care facility points. GetFeature count defaults to 1000 (max 5000); page with startIndex and narrow with bbox. Absence never means no service (cannot judge).</ows:Abstract></ows:ServiceIdentification><ows:OperationsMetadata><ows:Operation name=\"GetCapabilities\"/><ows:Operation name=\"DescribeFeatureType\"/><ows:Operation name=\"GetFeature\"/></ows:OperationsMetadata><FeatureTypeList>{types}</FeatureTypeList></WFS_Capabilities>"))
        }
        "describefeaturetype" => xml_response(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><xsd:schema xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:longtermcare=\"https://github.com/thorughbred78ai-svg/taiwan-longterm-care\" targetNamespace=\"https://github.com/thorughbred78ai-svg/taiwan-longterm-care\" elementFormDefault=\"qualified\"><xsd:element name=\"feature\" type=\"longtermcare:FeatureType\"/><xsd:complexType name=\"FeatureType\"><xsd:sequence><xsd:element name=\"geometry\" type=\"gml:PointPropertyType\" minOccurs=\"0\"/><xsd:element name=\"code\" type=\"xsd:string\"/><xsd:element name=\"name\" type=\"xsd:string\"/><xsd:element name=\"source\" type=\"xsd:string\"/><xsd:element name=\"county_zh\" type=\"xsd:string\"/><xsd:element name=\"county_en\" type=\"xsd:string\"/><xsd:element name=\"district_zh\" type=\"xsd:string\"/><xsd:element name=\"abc\" type=\"xsd:string\"/><xsd:element name=\"categories\" type=\"xsd:string\"/><xsd:element name=\"services\" type=\"xsd:string\"/><xsd:element name=\"address\" type=\"xsd:string\"/><xsd:element name=\"phone\" type=\"xsd:string\"/><xsd:element name=\"beds\" type=\"xsd:long\" minOccurs=\"0\"/><xsd:element name=\"residents\" type=\"xsd:long\" minOccurs=\"0\"/></xsd:sequence></xsd:complexType></xsd:schema>".into()),
        "getfeature" => {
            let type_names = q.get("typenames").or_else(|| q.get("typename"))
                .cloned().unwrap_or_else(|| "facilities".into());
            let cols: Vec<String> = if type_names == "all" {
                vec!["facilities".to_string()]
            } else {
                type_names.split(',')
                    .map(|t| t.trim().rsplit(':').next().unwrap_or("").to_string()).collect()
            };
            if cols.iter().any(|c| !OGC_COLLECTIONS.contains(&c.as_str())) {
                return ows_exception(StatusCode::BAD_REQUEST, "unknown typeNames");
            }
            if let Err(e) = ensure_facilities(&state) {
                return ows_exception(StatusCode::BAD_GATEWAY, &format!("cannot_judge: {e}"));
            }
            let bb = match q.get("bbox") {
                Some(s) => match wfs_bbox(s) {
                    Some(b) => Some(b),
                    None => return ows_exception(
                        StatusCode::BAD_REQUEST, "invalid bbox"),
                },
                None => None,
            };
            let d = state.data.lock().unwrap();
            let oq = OgcQ {
                county: q.get("county").cloned(),
                district: q.get("district").cloned(),
                q: q.get("q").cloned(),
                ..Default::default()
            };
            let mut rows: Vec<&Facility> = Vec::new();
            for c in &cols {
                match ogc_select(&d.facilities, c, &oq) {
                    Ok(rs) => rows.extend(rs.into_iter()
                        .filter(|f| facility_in_bbox(f, bb))),
                    Err(e) => return ows_exception(StatusCode::BAD_REQUEST, &e),
                }
            }
            if let Some(fid) = q.get("featureid").or_else(|| q.get("resourceid")) {
                rows.retain(|f| &feature_id(f) == fid || &f.code == fid);
            }
            let matched = rows.len();
            let hits_only = q.get("resulttype")
                .map(|s| s.eq_ignore_ascii_case("hits")).unwrap_or(false);
            let count = q.get("count").or_else(|| q.get("maxfeatures"))
                .and_then(|s| s.parse::<usize>().ok()).unwrap_or(1000).clamp(1, 5000);
            let start = q.get("startindex")
                .and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let page: Vec<&Facility> = if hits_only {
                Vec::new()
            } else {
                rows.into_iter().skip(start).take(count).collect()
            };
            let fmt = q.get("outputformat").map(|s| s.to_lowercase()).unwrap_or_default();
            if fmt.contains("json") {
                let feats: Vec<Value> = page.iter().map(|f| facility_feature(f)).collect();
                ([(header::CONTENT_TYPE, "application/geo+json")],
                 Json(json!({"type": "FeatureCollection", "features": feats,
                    "numberMatched": matched, "numberReturned": feats.len()})))
                    .into_response()
            } else {
                let members: String = page.iter().map(|f| {
                    let geom = match (f.lon, f.lat) {
                        (Some(lon), Some(lat)) if valid_taiwan_coord(lon, lat) => format!(
                            "<longtermcare:geometry><gml:Point srsName=\"urn:ogc:def:crs:OGC:1.3:CRS84\"><gml:pos>{lon} {lat}</gml:pos></gml:Point></longtermcare:geometry>"),
                        _ => String::new(),
                    };
                    let beds = f.beds.map(|v| format!("<longtermcare:beds>{v}</longtermcare:beds>"))
                        .unwrap_or_default();
                    let residents = f.residents
                        .map(|v| format!("<longtermcare:residents>{v}</longtermcare:residents>"))
                        .unwrap_or_default();
                    format!("<wfs:member><longtermcare:feature gml:id=\"{}\">{geom}<longtermcare:code>{}</longtermcare:code><longtermcare:name>{}</longtermcare:name><longtermcare:source>{}</longtermcare:source><longtermcare:county_zh>{}</longtermcare:county_zh><longtermcare:county_en>{}</longtermcare:county_en><longtermcare:district_zh>{}</longtermcare:district_zh><longtermcare:abc>{}</longtermcare:abc><longtermcare:categories>{}</longtermcare:categories><longtermcare:services>{}</longtermcare:services><longtermcare:address>{}</longtermcare:address><longtermcare:phone>{}</longtermcare:phone>{beds}{residents}</longtermcare:feature></wfs:member>",
                        xml_escape(&feature_id(f)),
                        xml_escape(&f.code), xml_escape(&f.name),
                        xml_escape(&f.source), xml_escape(&f.county_zh),
                        xml_escape(&f.county_en), xml_escape(&f.district_zh),
                        xml_escape(&f.abc),
                        xml_escape(&f.categories.join(";")),
                        xml_escape(&f.services.join(";")),
                        xml_escape(&f.address), xml_escape(&f.phone))
                }).collect();
                xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><wfs:FeatureCollection xmlns:wfs=\"http://www.opengis.net/wfs/2.0\" xmlns:gml=\"http://www.opengis.net/gml/3.2\" xmlns:longtermcare=\"https://github.com/thorughbred78ai-svg/taiwan-longterm-care\" numberMatched=\"{matched}\" numberReturned=\"{}\">{members}</wfs:FeatureCollection>", page.len()))
            }
        }
        _ => ows_exception(StatusCode::BAD_REQUEST, "unsupported WFS request"),
    }
}

fn wms_bbox(q: &HashMap<String, String>) -> Option<(f64, f64, f64, f64)> {
    let bb = parse_bbox(q.get("bbox")?)?;
    let crs = q.get("crs").or_else(|| q.get("srs"))
        .map(|s| s.to_uppercase()).unwrap_or_default();
    // WMS 1.3.0 EPSG:4326 axis order is lat,lon; CRS:84 is lon,lat.
    if crs.contains("4326") { Some((bb.1, bb.0, bb.3, bb.2)) } else { Some(bb) }
}

fn wms_layers(q: &HashMap<String, String>) -> Vec<String> {
    let raw = q.get("layers").or_else(|| q.get("query_layers"))
        .cloned().unwrap_or_else(|| "facilities".into());
    if raw == "all" {
        vec!["facilities".to_string()]
    } else {
        raw.split(',').map(|t| t.trim().rsplit(':').next().unwrap_or("").to_string()).collect()
    }
}

/// Point colour by source: ABC blue, residential red, community green.
fn source_color(source: &str) -> (&'static str, (u8, u8, u8)) {
    match source {
        "residential" => ("#dc2626", (38, 38, 220)), // BGR for BMP
        "ccare" => ("#16a34a", (74, 163, 22)),
        _ => ("#0284c7", (199, 132, 2)),
    }
}

async fn wms(
    State(state): State<Arc<AppState>>,
    Query(raw): Query<HashMap<String, String>>,
) -> Response {
    let q = kv_lower(&raw);
    let req = q.get("request").map(|s| s.to_lowercase()).unwrap_or_default();
    match req.as_str() {
        "getcapabilities" => {
            let layers: String = OGC_COLLECTIONS.iter().map(|c| {
                let (zh, en) = ogc_collection_title(c);
                format!("<Layer queryable=\"1\"><Name>{c}</Name><Title>{} / {}</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS><EX_GeographicBoundingBox><westBoundLongitude>118.0</westBoundLongitude><eastBoundLongitude>122.1</eastBoundLongitude><southBoundLatitude>21.0</southBoundLatitude><northBoundLatitude>26.5</northBoundLatitude></EX_GeographicBoundingBox></Layer>",
                    xml_escape(en), xml_escape(zh))
            }).collect();
            xml_response(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><WMS_Capabilities xmlns=\"http://www.opengis.net/wms\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"1.3.0\"><Service><Name>WMS</Name><Title>Taiwan Long-term Care WMS</Title><Abstract>MOHW long-term care facility points as layers (ABC blue, residential red, community stations green). Narrow the bbox for dense areas; absence never means no service (cannot judge).</Abstract></Service><Capability><Request><GetCapabilities><Format>text/xml</Format></GetCapabilities><GetMap><Format>image/svg+xml</Format><Format>image/bmp</Format></GetMap><GetFeatureInfo><Format>application/json</Format></GetFeatureInfo></Request><Exception><Format>XML</Format></Exception><Layer><Title>Taiwan Long-term Care</Title><CRS>EPSG:4326</CRS><CRS>CRS:84</CRS>{layers}</Layer></Capability></WMS_Capabilities>"))
        }
        "getmap" | "getfeatureinfo" => {
            let cols = wms_layers(&q);
            if cols.iter().any(|c| !OGC_COLLECTIONS.contains(&c.as_str())) {
                return ows_exception(StatusCode::BAD_REQUEST, "unknown layers");
            }
            let Some(bb) = wms_bbox(&q) else {
                return ows_exception(StatusCode::BAD_REQUEST, "invalid bbox");
            };
            let width = q.get("width").and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(800).clamp(64, 2048);
            let height = q.get("height").and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(600).clamp(64, 2048);
            if let Err(e) = ensure_facilities(&state) {
                return ows_exception(StatusCode::BAD_GATEWAY, &format!("cannot_judge: {e}"));
            }
            let d = state.data.lock().unwrap();
            let rows: Vec<&Facility> = d.facilities.iter()
                .filter(|f| cols.iter().any(|c| in_collection(f, c))
                    && facility_in_bbox(f, Some(bb)))
                .collect();
            if req == "getfeatureinfo" {
                let px = q.get("i").or_else(|| q.get("x"))
                    .and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0);
                let py = q.get("j").or_else(|| q.get("y"))
                    .and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0);
                let mut best: Option<(f64, Value)> = None;
                for f in &rows {
                    let (lon, lat) = (f.lon.unwrap(), f.lat.unwrap());
                    let x = (lon - bb.0) / (bb.2 - bb.0) * width as f64;
                    let y = (bb.3 - lat) / (bb.3 - bb.1) * height as f64;
                    let dist = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
                    if dist <= 12.0
                        && best.as_ref().map(|(bd, _)| dist < *bd).unwrap_or(true)
                    {
                        best = Some((dist, facility_feature(f)));
                    }
                }
                let feats: Vec<Value> = best.into_iter().map(|(_, f)| f).collect();
                return Json(json!({"type": "FeatureCollection", "features": feats}))
                    .into_response();
            }
            let fmt = q.get("format").map(|s| s.to_lowercase())
                .unwrap_or_else(|| "image/svg+xml".into());
            if fmt.contains("bmp") {
                // 24-bit BMP point rendering (no image dependency).
                let row_bytes = ((width * 3 + 3) / 4) * 4;
                let img_size = row_bytes * height;
                let mut bmp = Vec::with_capacity(54 + img_size);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&((54 + img_size) as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 4]);
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&(width as i32).to_le_bytes());
                bmp.extend_from_slice(&(height as i32).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&24u16.to_le_bytes());
                bmp.extend_from_slice(&[0; 24]);
                bmp.extend_from_slice(&(img_size as u32).to_le_bytes());
                bmp.extend_from_slice(&[0; 16]);
                let mut pixels = vec![255u8; img_size];
                for f in &rows {
                    let (lon, lat) = (f.lon.unwrap(), f.lat.unwrap());
                    let cx = ((lon - bb.0) / (bb.2 - bb.0) * width as f64) as i32;
                    let cy = ((bb.3 - lat) / (bb.3 - bb.1) * height as f64) as i32;
                    let (_, (b, g, r)) = source_color(&f.source);
                    for dy in -3..=3 { for dx in -3..=3 {
                        let (x, y) = (cx + dx, cy + dy);
                        if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height
                            && dx * dx + dy * dy <= 9
                        {
                            let row = height - 1 - y as usize;
                            let i = row * row_bytes + x as usize * 3;
                            pixels[i] = b; pixels[i + 1] = g; pixels[i + 2] = r;
                        }
                    } }
                }
                bmp.extend_from_slice(&pixels);
                ([(header::CONTENT_TYPE, "image/bmp")], bmp).into_response()
            } else if fmt.contains("svg") {
                let circles: String = rows.iter().map(|f| {
                    let (lon, lat) = (f.lon.unwrap(), f.lat.unwrap());
                    let x = (lon - bb.0) / (bb.2 - bb.0) * width as f64;
                    let y = (bb.3 - lat) / (bb.3 - bb.1) * height as f64;
                    let (fill, _) = source_color(&f.source);
                    format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"4\" fill=\"{fill}\"><title>{} ({})</title></circle>",
                        xml_escape(&f.name), xml_escape(&f.source))
                }).collect();
                ([(header::CONTENT_TYPE, "image/svg+xml; charset=utf-8")],
                 format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><rect width=\"100%\" height=\"100%\" fill=\"#f0fdf4\"/>{circles}</svg>"))
                    .into_response()
            } else {
                ows_exception(StatusCode::BAD_REQUEST,
                    "unsupported format; use image/svg+xml or image/bmp")
            }
        }
        _ => ows_exception(StatusCode::BAD_REQUEST, "unsupported WMS request"),
    }
}


// ---- Batch B flagship rollout: local AI gate + evidence + PMTiles info ----
fn ai_gate_b() -> &'static std::sync::atomic::AtomicBool {
    static GATE: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();
    GATE.get_or_init(|| std::sync::atomic::AtomicBool::new(
        std::env::var("AI_ENABLED").map(|v| v.trim() != "0").unwrap_or(true)))
}
fn ai_enabled_b() -> bool { ai_gate_b().load(std::sync::atomic::Ordering::Relaxed) }
async fn ai_status_h() -> axum::Json<serde_json::Value> {
    axum::Json(ai_feature::status(ai_enabled_b(), "127.0.0.1:11434"))
}
async fn ai_start_h() -> axum::Json<serde_json::Value> {
    ai_gate_b().store(true, std::sync::atomic::Ordering::Relaxed);
    axum::Json(ai_feature::status(ai_enabled_b(), "127.0.0.1:11434"))
}
async fn ai_stop_h() -> axum::Json<serde_json::Value> {
    ai_gate_b().store(false, std::sync::atomic::Ordering::Relaxed);
    axum::Json(ai_feature::status(false, "127.0.0.1:11434"))
}
async fn ai_task_h(axum::Json(req): axum::Json<serde_json::Value>) -> axum::Json<serde_json::Value> {
    let enabled = ai_enabled_b();
    axum::Json(tokio::task::spawn_blocking(move || {
        ai_feature::run_task(enabled, &req, "long-term care institutions and relative gap hints; missing is cannot_judge", "127.0.0.1:11434")
    }).await.unwrap_or_else(|_| serde_json::json!({"status":"cannot_judge","cannot_judge":true,"reason":"task_panicked"})))
}
async fn evidence_h() -> axum::Json<serde_json::Value> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs()).unwrap_or(0);
    axum::Json(serde_json::json!({
        "service": "taiwan-longterm-care",
        "evidence_status": "partial",
        "provenance_zh": "資料來源清單見 README.md 與 docs/API.md；本服務未儲存逐筆來源紀錄，未記錄者為 cannot_judge，不代表安全/正常/合格",
        "provenance_en": "Sources are listed in README.md and docs/API.md; per-record provenance is not stored by this service and unrecorded provenance is cannot_judge, never safe",
        "per_record_provenance": "cannot_judge",
        "ai_status_endpoint": "/api/ai/status",
        "generated_at_unix": now
    }))
}

async fn pmtiles_info_h() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "service": "taiwan-longterm-care", "status": "cannot_judge", "judgeable": false,
        "format": "PMTiles v3 (MVT, uncompressed)",
        "reason_zh": "PMTiles v3 writer 已納入 src/pmtiles.rs（含單元測試），但本批尚未將本服務 collection 接上封存產生；回 cannot_judge，絕不回空檔或臆測幾何",
        "reason_en": "PMTiles v3 writer is included (src/pmtiles.rs, unit-tested) but no collection of this service is wired to archive generation in this batch; cannot_judge, never an empty or guessed archive",
        "existing_geo_endpoints": ["/api/geojson", "/ogc/collections"],
        "max_zoom_range": [0, 14],
        "languages": ["zh-TW", "en", "ja", "ko", "fr", "de"],
        "i18n_note": "Homepage main copy only in six languages; untranslated content remains zh-TW/en (partial, labelled in UI)"
    }))
}

#[tokio::main]
async fn main() {
    let state = Arc::new(AppState {
        data: Mutex::new(Data::default()),
        last_activity: Mutex::new(Instant::now()),
    });
    load_population_cache(&state);
    maybe_refresh_population(&state);
    let activity_state = state.clone();
    let app = Router::new()
        .route("/", get(index_page))
        .route("/api/ai/status", axum::routing::get(ai_status_h))
        .route("/api/ai/start", axum::routing::post(ai_start_h))
        .route("/api/ai/stop", axum::routing::post(ai_stop_h))
        .route("/api/ai/task", axum::routing::post(ai_task_h))
        .route("/api/evidence", axum::routing::get(evidence_h))
        .route("/api/pmtiles", axum::routing::get(pmtiles_info_h))
        .route("/api/health", get(health))
        .route("/api/summary", get(api_summary))
        .route("/api/facilities", get(api_facilities))
        .route("/api/districts", get(api_districts))
        .route("/api/map-points", get(api_map_points))
        .route("/api/geojson", get(api_geojson))
        .route("/api/facilities.csv", get(api_facilities_csv))
        .route("/api/summary.csv", get(api_summary_csv))
        .route("/api/hotline", get(api_hotline))
        .route("/api/sources", get(api_sources))
        .route("/ogc", get(ogc_landing))
        .route("/ogc/conformance", get(ogc_conformance))
        .route("/ogc/collections", get(ogc_collections))
        .route("/ogc/collections/{id}", get(ogc_collection))
        .route("/ogc/collections/{id}/items", get(ogc_items))
        .route("/ogc/collections/{id}/items/{fid}", get(ogc_item))
        .route("/wfs", get(wfs))
        .route("/wms", get(wms))
        .layer(axum::middleware::from_fn(
            move |req: axum::extract::Request, next: axum::middleware::Next| {
                let st = activity_state.clone();
                async move {
                    *st.last_activity.lock().unwrap() = Instant::now();
                    next.run(req).await
                }
            },
        ))
        .with_state(state.clone());

    // systemd socket activation (fd 3) or direct bind 127.0.0.1:8933
    let addr = service_core::bind_from_env(8933);
    let listener = match service_core::runtime::make_listener(&addr).await {
        Ok(v) => v,
        Err(e) => { eprintln!("error: cannot bind {addr}: {e} (address already in use or invalid; set PORT or BIND_ADDR to a free address)"); std::process::exit(1); }
    };
    eprintln!("taiwan-longterm-care listening on {:?}", listener.local_addr());

    let idle_secs: u64 =
        std::env::var("IDLE_TIMEOUT_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    if idle_secs > 0 {
        let st = state.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(10)).await;
                if st.last_activity.lock().unwrap().elapsed() > Duration::from_secs(idle_secs) {
                    eprintln!("idle {idle_secs}s, exiting for socket activation");
                    std::process::exit(0);
                }
            }
        });
    }
    if let Err(e) = axum::serve(listener, app).await { eprintln!("error: server failed: {e}"); std::process::exit(1); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quoted_fields() {
        let rows = parse_csv("a,b\n\"x,y\",\"q\"\"z\"\n");
        assert_eq!(rows[1], vec!["x,y".to_string(), "q\"z".to_string()]);
    }

    #[test]
    fn county_maps() {
        assert_eq!(county_zh("68000"), "桃園市");
        assert_eq!(county_en("68000"), "Taoyuan City");
        assert_eq!(county_code_of_name("桃園市中壢區"), "68000");
        assert_eq!(county_code_of_name("台北市大安區"), "63000");
        assert_eq!(county_code_of_name("未知"), "");
    }

    #[test]
    fn categories_classified() {
        assert_eq!(category_of("日間照顧服務(BB)"), Some("daycare"));
        assert_eq!(category_of("居家服務"), Some("home_care"));
        assert_eq!(category_of("小規模多機能服務"), Some("small_multi"));
        assert_eq!(category_of("巷弄長照站"), Some("alley_station"));
        assert_eq!(category_of("其他"), None);
    }

    #[test]
    fn abc_parse_merges_and_drops_email() {
        let text = "\u{feff}機構名稱,機構代碼,機構種類,縣市,區,地址全址,經度,緯度,O_ABC,特約服務項目,特約縣市,機構電話,電子郵件\n\
            甲日照,CODE1,2,68000,68000010,桃園市中壢區某路1號,121.2,24.9,B,日間照顧服務(BB),68000,03-123,secret@example.com\n\
            甲日照,CODE1,2,68000,68000010,桃園市中壢區某路1號,121.2,24.9,B,喘息服務,68000,03-123,secret@example.com\n\
            壞列,BAD,2,XXXXX,,地址,999,999,B,居家服務,,,\n";
        let (facs, raw, skipped) = parse_abc(text);
        assert_eq!(raw, 3);
        assert_eq!(skipped, 1);
        assert_eq!(facs.len(), 1);
        assert_eq!(facs[0].categories, vec!["daycare".to_string(), "respite".to_string()]);
        let s = serde_json::to_string(&facs[0]).unwrap();
        assert!(!s.contains("secret@example.com"));
    }

    #[test]
    fn elderly_sum_from_odrp_page() {
        let mut rec = serde_json::Map::new();
        rec.insert("site_id".into(), json!("桃園市中壢區"));
        rec.insert("people_total".into(), json!("1000"));
        for age in 65..=99 {
            rec.insert(format!("people_age_{age:03}_m"), json!("1"));
            rec.insert(format!("people_age_{age:03}_f"), json!("2"));
        }
        rec.insert("people_age_100up_m".into(), json!("3"));
        rec.insert("people_age_100up_f".into(), json!("4"));
        rec.insert("people_age_064_m".into(), json!("99")); // must not count
        let v = json!({"responseCode": "OD-0101-S", "totalPage": "4",
                       "responseData": [Value::Object(rec)]});
        let mut counties = BTreeMap::new();
        assert_eq!(accumulate_population_page(&v, &mut counties), Some(4));
        assert_eq!(counties["68000"], (1000, 35 * 3 + 7));
    }

    #[test]
    fn gap_cannot_judge_without_population() {
        let mut data = Data::default();
        data.facilities.push(Facility {
            code: "X1".into(),
            county_code: "68000".into(),
            source: "abc".into(),
            abc: "B".into(),
            categories: vec!["daycare".into()],
            ..Default::default()
        });
        let rows = summary_rows(&data);
        let taoyuan = rows.iter().find(|r| r["county_code"] == "68000").unwrap();
        assert_eq!(taoyuan["judgement"], "cannot_judge");
        assert_eq!(taoyuan["gap_hints"]["daycare"], "cannot_judge");
        assert!(taoyuan["daycare_per_10k_elderly"].is_null());
    }

    #[test]
    fn median_and_per10k() {
        assert_eq!(median(vec![1.0, 3.0, 2.0]), Some(2.0));
        assert_eq!(median(vec![1.0, 3.0]), Some(2.0));
        assert_eq!(per_10k(10, 0), None);
        assert_eq!(per_10k(10, 100_000), Some(1.0));
    }

    #[test]
    fn taiwan_coord_validation_rejects_junk() {
        assert!(valid_taiwan_coord(121.2, 24.9)); // Taoyuan
        assert!(valid_taiwan_coord(118.3, 24.4)); // Kinmen
        assert!(valid_taiwan_coord(119.9, 26.16)); // Matsu
        assert!(!valid_taiwan_coord(1.0, 1.0));
        assert!(!valid_taiwan_coord(165.537, 27.977));
        assert!(!valid_taiwan_coord(10010.0, 10010050.0));
        assert!(!valid_taiwan_coord(24.9, 121.2)); // swapped
        assert_eq!(parse_coord_pair("121.2", "24.9"), (Some(121.2), Some(24.9)));
        assert_eq!(parse_coord_pair("", "24.9"), (None, None));
        assert_eq!(parse_coord_pair("999", "999"), (None, None));
    }

    #[test]
    fn district_extraction_and_enrichment() {
        assert_eq!(district_zh_from_address("桃園市", "桃園市中壢區某路1號"), "中壢區");
        assert_eq!(district_zh_from_address("臺北市", "台北市大安區某路1號"), "大安區");
        assert_eq!(district_zh_from_address("宜蘭縣", "宜蘭縣礁溪鄉某路1號"), "礁溪鄉");
        assert_eq!(district_zh_from_address("嘉義縣", "嘉義縣阿里山鄉某路1號"), "阿里山鄉");
        assert_eq!(district_zh_from_address("高雄市", "十全二路323號"), "");
        assert_eq!(district_zh_from_address("桃園市", "桃園市平鎮區某路1號"), "平鎮區");
        assert_eq!(district_zh_from_address("臺南市", "臺南市新市區某路1號"), "新市區");
        assert_eq!(district_zh_from_address("臺南市", "臺南市左鎮區某路1號"), "左鎮區");
        assert_eq!(district_zh_from_address("新竹縣", "新竹縣竹東鎮某路1號"), "竹東鎮");
        assert_eq!(district_zh_from_address("雲林縣", "雲林縣斗六市某路1號"), "斗六市");
        assert_eq!(district_zh_from_address("高雄市", "高雄市臺南市安平區某路1號"), "安平區");
        let mut facs = vec![
            Facility { code: "A1".into(), county_code: "68000".into(),
                county_zh: "桃園市".into(), district_code: "68000010".into(),
                district_zh: "中壢區".into(), source: "abc".into(), ..Default::default() },
            Facility { code: "R1".into(), county_code: "68000".into(),
                county_zh: "桃園市".into(), district_code: "68000010".into(),
                source: "residential".into(), ..Default::default() },
            Facility { code: "C1".into(), county_code: "68000".into(),
                county_zh: "桃園市".into(), district_zh: "中壢區".into(),
                source: "ccare".into(), ..Default::default() },
        ];
        enrich_districts(&mut facs);
        assert_eq!(facs[1].district_zh, "中壢區");
        assert_eq!(facs[2].district_code, "68000010");
    }

    #[test]
    fn filter_by_district_and_keyword() {
        let mut data = Data::default();
        data.facilities = vec![
            Facility { code: "X1".into(), name: "甲日照中心".into(),
                county_code: "68000".into(), county_zh: "桃園市".into(),
                county_en: "Taoyuan City".into(), district_code: "68000010".into(),
                district_zh: "中壢區".into(), address: "桃園市中壢區某路1號".into(),
                source: "abc".into(), categories: vec!["daycare".into()],
                ..Default::default() },
            Facility { code: "Y2".into(), name: "乙居家".into(),
                county_code: "68000".into(), county_zh: "桃園市".into(),
                county_en: "Taoyuan City".into(), district_code: "68000020".into(),
                district_zh: "平鎮區".into(), source: "abc".into(),
                categories: vec!["home_care".into()], ..Default::default() },
        ];
        let q = FacilityQuery { district: Some("68000010".into()), ..Default::default() };
        assert_eq!(filter_facilities(&data, &q).len(), 1);
        let q = FacilityQuery { district: Some("平鎮區".into()), ..Default::default() };
        assert_eq!(filter_facilities(&data, &q)[0].code, "Y2");
        let q = FacilityQuery { q: Some("日照".into()), ..Default::default() };
        assert_eq!(filter_facilities(&data, &q).len(), 1);
        let q = FacilityQuery { q: Some("taoyuan".into()), ..Default::default() };
        assert_eq!(filter_facilities(&data, &q).len(), 2);
        // 日照 is the everyday word for 日間照顧 (daycare).
        let q = FacilityQuery { q: Some("日照".into()), ..Default::default() };
        assert_eq!(filter_facilities(&data, &q)[0].code, "X1");
    }

    #[test]
    fn roc_ym_candidates_shape() {
        for ym in candidate_yms() {
            assert_eq!(ym.len(), 5);
            assert!(ym.chars().all(|c| c.is_ascii_digit()));
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn ogc_collections_and_membership() {
        assert_eq!(OGC_COLLECTIONS.len(), 18);
        for c in CATEGORIES {
            assert!(OGC_COLLECTIONS.contains(c), "missing {c}");
            let (zh, en) = ogc_collection_title(c);
            assert!(!zh.is_empty() && !en.is_empty());
        }
        let f = Facility {
            code: "X1".into(), source: "abc".into(),
            categories: vec!["daycare".into(), "respite".into()],
            lon: Some(121.2), lat: Some(24.9), ..Default::default()
        };
        assert!(in_collection(&f, "facilities"));
        assert!(in_collection(&f, "abc"));
        assert!(in_collection(&f, "daycare"));
        assert!(in_collection(&f, "respite"));
        assert!(!in_collection(&f, "home_care"));
        assert!(!in_collection(&f, "residential"));
        let r = Facility { source: "residential".into(),
            categories: vec!["residential".into()], ..Default::default() };
        assert!(in_collection(&r, "residential"));
        let c = Facility { source: "ccare".into(),
            categories: vec!["community_station".into()], ..Default::default() };
        assert!(in_collection(&c, "community_station"));
        assert_eq!(feature_id(&f), "abc:X1");
    }

    #[test]
    fn ogc_bbox_pagination_filters() {
        let mk = |code: &str, lon: f64, lat: f64| Facility {
            code: code.into(), source: "abc".into(), county_code: "68000".into(),
            county_zh: "桃園市".into(), categories: vec!["daycare".into()],
            lon: Some(lon), lat: Some(lat), ..Default::default()
        };
        let facs = vec![mk("A", 121.2, 24.9), mk("B", 120.9, 24.8),
            Facility { code: "N".into(), source: "abc".into(),
                categories: vec!["daycare".into()], ..Default::default() }];
        // bbox keeps only the Taoyuan point; no-coord point excluded by bbox.
        let q = OgcQ { bbox: Some("121.0,24.85,121.4,25.0".into()), ..Default::default() };
        let rows = ogc_select(&facs, "daycare", &q).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].code, "A");
        // Without bbox all three match; no-coord geometry is null, not faked.
        let q = OgcQ::default();
        assert_eq!(ogc_select(&facs, "facilities", &q).unwrap().len(), 3);
        assert!(facility_feature(&facs[2])["geometry"].is_null());
        assert_eq!(facility_feature(&facs[0])["geometry"]["coordinates"][0], 121.2);
        // Malformed bbox is an error, never silently ignored.
        let q = OgcQ { bbox: Some("bogus".into()), ..Default::default() };
        assert!(ogc_select(&facs, "facilities", &q).is_err());
        let q = OgcQ { bbox: Some("122,25,121,24".into()), ..Default::default() };
        assert!(ogc_select(&facs, "facilities", &q).is_err());
        assert_eq!(parse_bbox("118,21,122.1,26.5"), Some((118.0, 21.0, 122.1, 26.5)));
        assert_eq!(parse_bbox("118,21,122"), None);
    }

    #[test]
    fn wfs_wms_axis_order_and_xml_escape() {
        // WFS CRS84 bbox is lon,lat; EPSG:4326 suffix means lat,lon input.
        assert_eq!(wfs_bbox("121,24.8,121.4,25.1"), Some((121.0, 24.8, 121.4, 25.1)));
        assert_eq!(wfs_bbox("24.8,121,25.1,121.4,urn:ogc:def:crs:EPSG::4326"),
            Some((121.0, 24.8, 121.4, 25.1)));
        // WMS 1.3 EPSG:4326 bbox is lat,lon and must be swapped; CRS:84 not.
        let mut q = HashMap::new();
        q.insert("bbox".into(), "21.0,118.0,26.5,122.1".into());
        q.insert("crs".into(), "EPSG:4326".into());
        assert_eq!(wms_bbox(&q), Some((118.0, 21.0, 122.1, 26.5)));
        q.insert("bbox".into(), "118.0,21.0,122.1,26.5".into());
        q.insert("crs".into(), "CRS:84".into());
        assert_eq!(wms_bbox(&q), Some((118.0, 21.0, 122.1, 26.5)));
        assert_eq!(xml_escape("a<b>&\"c\""), "a&lt;b&gt;&amp;&quot;c&quot;");
        let mut q = HashMap::new();
        q.insert("layers".into(), "longtermcare:daycare,residential".into());
        assert_eq!(wms_layers(&q), vec!["daycare".to_string(), "residential".to_string()]);
        q.insert("layers".into(), "all".into());
        assert_eq!(wms_layers(&q), vec!["facilities".to_string()]);
    }
}
