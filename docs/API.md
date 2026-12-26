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
