# MCP integration / MCP 整合

Creator: HHHuang. License: MIT.

This service exposes a plain HTTP JSON API (see `docs/API.md`) that an MCP
server can wrap as tools. Suggested tool mapping:

| MCP tool | HTTP call |
|---|---|
| `ltc_county_summary` | `GET /api/summary` |
| `ltc_search_facilities` | `GET /api/facilities?county=&category=&q=` |
| `ltc_geojson` | `GET /api/geojson?county=&category=` |
| `ltc_hotline` | `GET /api/hotline` |

Example MCP server config (stdio wrapper of your choice) pointing at the
local service:

```json
{
  "mcpServers": {
    "taiwan-longterm-care": {
      "command": "your-mcp-http-wrapper",
      "env": { "BASE_URL": "http://127.0.0.1:8933" }
    }
  }
}
```

Rules for tool results: gap hints are relative-to-median only; missing
population means cannot judge, never safe; direct applicants to 1966.
The Taiwan gov-data MCP server (taiwan-gov-data-mcp) can also front this
API alongside sibling packages.
