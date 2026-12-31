# Privacy / 隱私說明

Creator: HHHuang. License: MIT.

- No accounts, no tracking, no analytics, no cookies. The UI stores only
  the language choice in browser localStorage.
  無帳號、無追蹤、無分析；介面僅以 localStorage 記語言選擇。
- Upstream personal-data fields (facility e-mail, person in charge) are
  dropped during parsing and never returned, stored, or logged. Only public
  facility service phone numbers are kept so residents can contact services.
  上游個資欄位（電子郵件、負責人）解析時即丟棄，不回傳、不儲存、不記錄；
  僅保留機構公開服務電話。
- Population data is aggregated to county level (65+ totals); village-level
  rows are not stored. Caches live in `data/` (gitignored).
  人口僅彙總至縣市層級，不儲存村里明細；快取於 `data/`（gitignore）。
- The server binds 127.0.0.1 with no login; do not expose it directly.
  本機 127.0.0.1 無登入，勿直接公開至網際網路。

## Personal data protection (hh-pii-v1, hh-spec-v5)
- Collect nothing by default; keep the data inventory in this file current (fields/purpose/source/retention/deletion; unknown retention = `cannot_judge`, never assumed safe). Follow `docs/PERSONAL-DATA-PROTECTION.md`: zero-trust API (authn + object-level authz per request, deny by default, fail closed 503 `cannot_judge` when keys unconfigured, bind 127.0.0.1 default), rate limit + cumulative anomaly detection against low-and-slow scraping, bulk-export caps and kill switch, DLP scan/redact before logs/AI prompts/exports/errors/commits (`scripts/check_pii.py`, values never printed), mask personal data in UI/logs, keys in env files mode 600, confidential/personal/unknown never to cloud AI. One clean scan never proves safe.
- 預設不蒐集個資；資料清冊（欄位／目的／來源／保留／刪除）須保持最新，未知保留期 = `cannot_judge`。依 `docs/PERSONAL-DATA-PROTECTION.md` 執行 API 零信任、限流與累積量異常偵測、出口 DLP 掃描遮蔽；機密／個資／未知永不送雲端 AI；單一掃描乾淨不代表安全。
