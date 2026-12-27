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
