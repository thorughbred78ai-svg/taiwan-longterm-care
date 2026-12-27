# taiwan-longterm-care skill

Creator: HHHuang. License: MIT.

Use this skill to answer questions about Taiwan long-term care (長照)
capacity versus elderly population by county, find ABC sites / day-care /
home-care units, and export CSV/GeoJSON. Keyless, local-first.

## Run
```bash
cargo run --release   # http://127.0.0.1:8933
```

## API (see docs/API.md)
- `GET /api/summary` county capacity vs 65+ population with gap hints
- `GET /api/facilities?county=68000&category=daycare&q=...&limit=200`
- `GET /api/geojson?county=68000&category=home_care`
- `GET /api/summary.csv`, `GET /api/facilities.csv`
- `GET /api/hotline` 1966 hotline hours
- `GET /api/sources`, `GET /api/health`
- OGC API - Features `/ogc/collections/{id}/items?bbox=&limit=&offset=`
  (18 collections: facilities/abc/residential/community_station + 14
  categories; limit default 100 max 1000), WFS 2.0 `/wfs`, WMS 1.3 `/wms`

Categories: daycare, home_care, small_multi, family_foster, group_home,
alley_station, case_mgmt, transport, respite, assistive, professional,
meal, bath, home_doctor, residential, community_station.
Sources: abc, residential, ccare. County codes are MOI codes (68000 =
Taoyuan City).

## Rules
- Gap hints are relative-to-median only, never adequacy/quality/safety.
- Missing population or upstream failure = cannot judge, never safe.
- Population (ODRP014) loads in the background; check
  `population.status` in `/api/summary` before quoting per-10k rates.
- Personal-data fields are dropped; do not re-add e-mail/person fields.
- For applying for care, direct users to the 1966 hotline / official site.
