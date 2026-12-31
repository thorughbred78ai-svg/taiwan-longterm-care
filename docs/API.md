# API

Creator: HHHuang. License: MIT. Base: `http://127.0.0.1:8933` (keyless).

| Endpoint | Description |
|---|---|
| `GET /` | Bilingual web UI (zh-TW / English) |
| `GET /api/health` | Status, loaded facility count, population month |
| `GET /api/summary` | 22-county capacity vs 65+ population, per-10k rates, gap hints |
| `GET /api/facilities` | Facility list (paginated); filters below |
| `GET /api/districts` | District/township options with counts (`?county=68000`) |
| `GET /api/map-points` | Compact clustered-map points; only valid Taiwan coordinates, excluded count reported |
| `GET /api/geojson` | GeoJSON FeatureCollection of filtered facilities with coordinates |
| `GET /api/summary.csv` | County summary CSV |
| `GET /api/facilities.csv` | Facility list CSV (same filters) |
| `GET /api/hotline` | 1966 hotline hours and official site |
| `GET /api/sources` | Upstream sources and fetch status |
| `GET /ogc` | OGC API - Features landing page |
| `GET /ogc/conformance` | OGC conformance classes |
| `GET /ogc/collections` | 18 collections with counts (see below) |
| `GET /ogc/collections/{id}` | One collection |
| `GET /ogc/collections/{id}/items` | GeoJSON features, paginated |
| `GET /ogc/collections/{id}/items/{fid}` | One feature (`fid` = `source:code`, bare code also accepted) |
| `GET /wfs?service=WFS&version=2.0.0&request=...` | WFS 2.0 GetCapabilities / DescribeFeatureType / GetFeature (GML or GeoJSON) |
| `GET /wms?service=WMS&version=1.3.0&request=...` | WMS 1.3 GetCapabilities / GetMap (SVG/BMP) / GetFeatureInfo (JSON) |

Facility filters: `county` (MOI code e.g. `68000`, or zh name),
`district` (MOI district code e.g. `68000010`, or zh name e.g. district name),
`category` (daycare, home_care, small_multi, family_foster, group_home,
alley_station, case_mgmt, transport, respite, assistive, professional,
meal, bath, home_doctor, residential, community_station),
`abc` (A/B/C), `source` (abc/residential/ccare), `q` (keyword substring over
name/address/district/county/phone/services/code), `limit` (default 200,
max 2000; map-points default/max 20000), `offset` (list pagination).

Gap hint values: `below_median_gap_hint`, `at_or_above_median`,
`cannot_judge`. Missing data is always `cannot_judge`, never safe.
Upstream failure returns HTTP 502 with `judgement: "cannot_judge"`.

## OGC / WFS / WMS (v1.2.0)

Collections / WFS typeNames (`longtermcare:<id>`) / WMS layers share the
same 18 ids: `facilities` (all ~17k points), `abc`, `residential`,
`community_station`, plus the 14 contracted-service categories (`daycare`,
`home_care`, `small_multi`, `family_foster`, `group_home`, `alley_station`,
`case_mgmt`, `transport`, `respite`, `assistive`, `professional`, `meal`,
`bath`, `home_doctor`). A facility with several contracted services appears
in each of its category collections, so category counts sum to more than
the facility total. WFS/WMS `all` means `facilities` only (no duplicates).

Pagination for the large point set: OGC items `limit` default 100, max
1000, with `offset`, `numberMatched`/`numberReturned` and next/prev links;
WFS GetFeature `count` default 1000, max 5000, plus `startIndex`, and
`resultType=hits` returns counts only. Narrow first with
`bbox=minLon,minLat,maxLon,maxLat` (CRS84 lon,lat; WFS accepts a trailing
EPSG:4326 CRS element meaning lat,lon; WMS 1.3 `CRS=EPSG:4326` bbox is
lat,lon, `CRS:84` is lon,lat). OGC/WFS also accept `county`, `district`,
`q` filters. A malformed bbox is HTTP 400, never silently ignored.

Facilities without valid Taiwan coordinates keep `geometry: null` in
OGC/WFS, are excluded by any bbox filter, and are not drawn by WMS;
`withCoordinates` in each collection reports how many have coordinates.
Absence of a point never means no service exists (cannot judge). WMS point
colours: ABC blue, residential red, community stations green.

## 日夜主題／六語／本機 AI（批次 B）/ Theme, six languages, local AI

- Primer+Linear 日間／夜間切換（hh-theme-v1，附加 CSS/JS，不改原操作；地圖圖磚/canvas/狀態色維持原色，深色非全頁）。
- 六語 UI（繁中/English/日本語/한국어/Français/Deutsch，`?lang=ja|ko|fr|de`）：部分翻譯，僅主要文案，未譯處維持繁中/英文並於 UI 標示。
- 本機 AI：摘要/分類/問答/異常偵測/報告草稿，Ollama qwen 優先、信心<0.80或複雜才升級雲端（機密永不升級、無雲端金鑰 cannot_judge、高風險人工確認、負載與 90°C 溫度降載/延後、啟停閘門）。詳見 [docs/AI.md](docs/AI.md)。
- 證據：`GET /api/evidence`，未記錄逐筆來源為 cannot_judge，不代表安全。PMTiles：`GET /api/pmtiles` 目前 cannot_judge（writer 已納入、collection 未接線，絕不回空檔）。
- 離線行為見上方離線小節；主題/六語/AI 卡為本機附加資源，AI 推論需本機 Ollama，雲端升級需操作者自備金鑰（mode 600，勿入 repo）。
- 截圖缺口：`docs/screenshot.png` 為改版前畫面（未含日夜切換與 AI 卡），待實機重拍，未偽造新圖。
