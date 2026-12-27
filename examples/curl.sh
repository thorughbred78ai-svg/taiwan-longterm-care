#!/usr/bin/env bash
# taiwan-longterm-care examples. Creator: HHHuang. MIT.
set -euo pipefail
BASE="${BASE:-http://127.0.0.1:8933}"
curl -s "$BASE/api/health"; echo
curl -s "$BASE/api/hotline"; echo
curl -s "$BASE/api/summary" | head -c 1200; echo
# Taoyuan day-care units
curl -s "$BASE/api/facilities?county=68000&category=daycare&limit=5"; echo
curl -s "$BASE/api/geojson?county=68000&category=home_care" | head -c 600; echo
curl -s "$BASE/api/summary.csv" | head -n 5
# OGC API - Features: Taoyuan day-care points in a bbox, paginated
curl -s "$BASE/ogc/collections" | head -c 600; echo
curl -s "$BASE/ogc/collections/daycare/items?bbox=121.0,24.8,121.4,25.1&limit=5"; echo
curl -s "$BASE/wfs?service=WFS&version=2.0.0&request=GetFeature&typeNames=longtermcare:residential&count=5&outputFormat=application/geo+json"; echo
curl -s "$BASE/wms?service=WMS&version=1.3.0&request=GetMap&layers=facilities&CRS=CRS:84&bbox=121.0,24.8,121.4,25.1&width=800&height=600&format=image/svg+xml" | head -c 400; echo
