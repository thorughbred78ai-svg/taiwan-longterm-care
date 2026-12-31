# Taiwan Long-term Care Gap Map — Where care capacity falls short

> **Pain point:** Families cannot see whether day care and home care exist near their elders. This maps 17k+ care sites against elderly population by county and district, with the 1966 hotline.

[English](#english) | [繁體中文](#zh-tw)

**One-line install:** `git clone https://github.com/thorughbred78ai-svg/taiwan-longterm-care && cd taiwan-longterm-care && cargo run --release → http://127.0.0.1:8933`

![screenshot](docs/screenshot.png)

**Ecosystem:** [Taiwan GIS AI](https://github.com/thorughbred78ai-svg/taiwan-gis-ai) · [Gov Data MCP](https://github.com/thorughbred78ai-svg/taiwan-gov-data-mcp) · [Showcase](https://thorughbred78ai-svg.github.io/)

---

<a id="zh-tw"></a>

# 台灣長照資源缺口地圖 / Taiwan Long-term Care Gap Map

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-axum-orange.svg)](https://www.rust-lang.org/)
[![Creator](https://img.shields.io/badge/Creator-HHHuang-blue.svg)](https://github.com/thorughbred78ai-svg)

[繁體中文](#繁體中文) | [English](#english)

![screenshot](docs/screenshot.png)

## 繁體中文

長照 ABC 據點、日間照顧與居家服務等特約單位量能，對照各縣市 65 歲以上
老年人口，呈現每萬名長者服務單位數的相對缺口提示與 GIS 點位，免金鑰、
本機執行。申請長照請撥 **1966 長照專線**（週一至週五 8:30-12:00、
13:30-17:30，前 5 分鐘免費）。

### 功能
- 縣市彙總：ABC 據點（A 社區整合型／B 複合型／C 巷弄長照站）、日照、
  居家、小規模多機能等 14 類特約服務、住宿式機構床數與使用率、
  社區照顧關懷據點
- 缺口提示：日照／居家／床數每萬名長者單位數與全國中位數比較
  （**相對提示，非充足性或品質認定**）
- GIS 點位圖（MapLibre GL JS + MarkerCluster 聚合、OSM／NLSC 圖磚、可縮放平移、
  點圓點看機構資訊）與 GeoJSON 匯出；關鍵字＋縣市＋區別快速搜尋
  （即時過濾、清單分頁、點清單定位地圖）；座標經台灣範圍驗證，異常點不繪製
- CSV 匯出（縣市彙總、機構清單）；1966 專線資訊
- OGC API - Features（`/ogc`）＋ WFS 2.0（`/wfs`）＋ WMS 1.3（`/wms`，SVG/BMP）：18 個 collections（全部機構點位、ABC／住宿式／社區關懷據點＋14 類特約服務），大量點位以 bbox＋分頁查詢（OGC limit 預設 100／上限 1000；WFS count 預設 1000／上限 5000＋startIndex、resultType=hits）

### 資料來源（2026-12-26 實測，免金鑰）
- 衛生福利部長照服務資源地理地圖 <https://ltcpgis.mohw.gov.tw/>：
  `csv/all.csv`（ABC 據點，實測 23,304 列／11,475 個機構代碼，含經緯度）、
  `csv/res.csv`（住宿式機構，2,205 列，含開放床數／現有住民）、
  `csv/ccare.csv`（社區照顧關懷據點，3,967 列）。同一 ABC 資料集亦上架
  data.gov.tw 88270；data.gov.tw API 實測需 Authorization Key，故直接抓
  衛福部地圖 CSV。
- 內政部戶政司 ODRP014「村里戶數、單一年齡人口」免金鑰 API，彙總各縣市
  65 歲以上人口；單頁抓取約 40 秒以上，故背景抓取並快取於
  `data/population.json`，未就緒前缺口欄位標示「無法判讀」。
- 1966 長照專線 <https://1966.gov.tw/>（服務時間實測網站標示）。

### 快速開始
```bash
cargo run --release        # http://127.0.0.1:8933（免金鑰）
```
或下載 Release binary 執行。systemd socket activation 範例見 `systemd/`
（idle 600 秒自動退出）。`IDLE_TIMEOUT_SECS=0` 可停用 idle 退出。

### 誠實邊界
- 非官方工具；缺口僅為相對中位數提示，不代表服務充足與否或品質
- 上游無法連線、人口未就緒或欄位缺漏一律「無法判讀」，不標示安全
- 特約單位數不等於實際服務量能（人力、收案、等候名單未含）；床位使用率
  為開放床數與現有住民之比，住民數可能落後
- 電子郵件、負責人等個資欄位丟棄不回傳、不儲存；僅保留機構公開服務電話
- 本機 127.0.0.1 無登入，勿直接公開至網際網路

Creator: HHHuang。相關專案見 [台灣水資源開放系列](https://github.com/thorughbred78ai-svg/taiwan-water-open-series)。

## English

Long-term care ABC sites, day-care and home-care contracted capacity versus
the population aged 65+ in each county, with per-10,000-elderly relative gap
hints and a GIS point map. Keyless and local-first. To apply for long-term
care, call the **1966 hotline** (Mon-Fri 08:30-12:00, 13:30-17:30, first
5 minutes free).

### Features
- County summary: ABC sites (A community-integrated / B composite /
  C alley stations), 14 contracted service categories including day care,
  home care and small-scale multi-function care, residential beds and
  occupancy, community care stations
- Gap hints: day-care / home-care / beds per 10,000 elderly versus the
  national median (**relative hint only, not an adequacy or quality finding**)
- GIS point map (MapLibre GL JS + MarkerCluster, OSM/NLSC tiles, zoom/pan,
  click a dot for facility details) and GeoJSON export; quick search by
  keyword + county + district (instant filtering, paginated list,
  click a row to locate it); coordinates validated against the Taiwan box
- CSV export (county summary, facility list); 1966 hotline information
- OGC API - Features (`/ogc`) + WFS 2.0 (`/wfs`) + WMS 1.3 (`/wms`, SVG/BMP): 18 collections (all facility points, ABC / residential / community stations + 14 contracted-service categories); page the ~17k points with bbox + limit/offset (OGC default 100, max 1000) or WFS count/startIndex (default 1000, max 5000, resultType=hits)

### Data sources (verified 2026-12-26, keyless)
- MOHW Long-term Care Resource GIS <https://ltcpgis.mohw.gov.tw/>:
  `csv/all.csv` (ABC sites; 23,304 rows / 11,475 facility codes with
  coordinates when tested), `csv/res.csv` (residential institutions, 2,205
  rows with open beds / current residents), `csv/ccare.csv` (community care
  stations, 3,967 rows). The same ABC dataset is on data.gov.tw as 88270;
  its API required an Authorization key when tested, so this tool fetches
  the MOHW map CSVs directly.
- Dept. of Household Registration ODRP014 (population by single year of
  age), keyless API, aggregated to county 65+ population. Each page took
  40+ seconds when tested, so it is fetched in the background and cached in
  `data/population.json`; gap columns read "cannot judge" until ready.
- 1966 Long-term Care Hotline <https://1966.gov.tw/> (hours as shown on the
  official site when tested).

### Quick start
```bash
cargo run --release        # http://127.0.0.1:8933 (no key needed)
```
Or run the Release binary. See `systemd/` for socket activation
(idle-exit after 600s; `IDLE_TIMEOUT_SECS=0` disables it).

### Honest limits
- Unofficial tool; gap hints compare against the median only and say
  nothing about adequacy or quality
- Upstream failure, pending population data or missing fields always mean
  "cannot judge", never "safe"
- Contracted unit counts are not delivered capacity (staffing, caseloads
  and waiting lists are not included); bed occupancy may lag
- E-mail, person-in-charge and other personal-data fields are dropped,
  never returned or stored; only public facility service phones are kept
- Binds 127.0.0.1 with no login; do not expose directly to the internet

Creator: HHHuang. See also the [Taiwan Water Open Series](https://github.com/thorughbred78ai-svg/taiwan-water-open-series).

## 地圖引擎 / Map engine

- 繁體中文：互動地圖使用 MapLibre GL JS 4.7.1 與 OpenFreeMap 向量圖磚（OpenStreetMap 資料）；NLSC 臺灣通用電子地圖與 WMS 疊圖仍可切換。縮放、拖曳、popup 與搜尋行為維持不變；無資料或無法判讀時不標示安全。
- English: Interactive maps use MapLibre GL JS 4.7.1 with OpenFreeMap vector tiles (OpenStreetMap data); NLSC e-Map raster and WMS overlays remain switchable. Zoom, pan, popups and search are preserved; missing or cannot-judge data is never shown as safe.

## Bind address / 綁定位址

By default the server binds `127.0.0.1` on its default port. Set `PORT` to change the port, or `BIND_ADDR=host:port` to override the full bind address (e.g. `BIND_ADDR=127.0.0.1:9000`). If the address is already in use, the program prints an error and exits non-zero. Binding a non-loopback address exposes the service to your network — do so only intentionally.

預設綁定 `127.0.0.1` 與預設埠。可用 `PORT` 改埠，或以 `BIND_ADDR=host:port` 覆寫完整綁定位址（例如 `BIND_ADDR=127.0.0.1:9000`）。位址已被占用時，程式會印出錯誤並以非零狀態退出。綁定非 loopback 位址會將服務暴露於網路，請僅在有意為之時使用。

---

## Offline behaviour / 離線行為

- 繁體中文：本機服務可離線啟動，但前端 CDN 資源與地圖圖磚需連網，離線時地圖可能空白、部分前端功能不可用；上游即時資料亦需連線至官方來源，斷網或來源失敗時資料無法更新、可能缺漏或過期，不得視為即時狀態或安全結論（無法判讀不等於安全）。本套未提供 service worker 離線快取。
- English: The local service starts offline, but CDN assets and map tiles need connectivity, so offline the map may be blank and some front-end features unavailable; upstream realtime data also requires reaching the official sources, and when the network or a source fails the data cannot update and may be missing or stale — never treat it as live state or a safety conclusion (cannot-judge is not safe). No service-worker offline cache is provided.

## 日夜主題／六語／本機 AI（批次 B）/ Theme, six languages, local AI

- Primer+Linear 日間／夜間切換（hh-theme-v1，附加 CSS/JS，不改原操作；地圖圖磚/canvas/狀態色維持原色，深色非全頁）。
- 六語 UI（繁中/English/日本語/한국어/Français/Deutsch，`?lang=ja|ko|fr|de`）：部分翻譯，僅主要文案，未譯處維持繁中/英文並於 UI 標示。
- 本機 AI：摘要/分類/問答/異常偵測/報告草稿，Ollama qwen 優先、信心<0.80或複雜才升級雲端（機密永不升級、無雲端金鑰 cannot_judge、高風險人工確認、負載與 90°C 溫度降載/延後、啟停閘門）。詳見 [docs/AI.md](docs/AI.md)。
- 證據：`GET /api/evidence`，未記錄逐筆來源為 cannot_judge，不代表安全。PMTiles：`GET /api/pmtiles` 目前 cannot_judge（writer 已納入、collection 未接線，絕不回空檔）。
- 離線行為見上方離線小節；主題/六語/AI 卡為本機附加資源，AI 推論需本機 Ollama，雲端升級需操作者自備金鑰（mode 600，勿入 repo）。
- 截圖缺口：`docs/screenshot.png` 為改版前畫面（未含日夜切換與 AI 卡），待實機重拍，未偽造新圖。
