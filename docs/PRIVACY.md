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
