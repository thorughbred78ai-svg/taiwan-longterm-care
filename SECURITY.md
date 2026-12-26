# Security Policy / 資安政策

Creator: HHHuang. License: MIT.

## Reporting / 回報
Report vulnerabilities via GitHub Security Advisories (private vulnerability
reporting) on this repository, or open an issue without exploit details.
請透過本 repo 的 GitHub Security Advisories 私下回報，或開 issue 但勿附
攻擊細節。

## Scope / 範圍
- Local-first: binds `127.0.0.1:8933`, no login. Do not expose directly to
  the internet; put an authenticated reverse proxy in front if you must.
  本機 127.0.0.1 無登入，勿直接公開至網際網路。
- No API keys or secrets are required or stored. Upstream data is fetched
  keyless from MOHW and the Dept. of Household Registration via `curl`.
  免金鑰、不儲存任何密鑰。
- Personal-data fields from upstream (e-mail, person in charge) are dropped
  and never returned or stored. Only public facility service phones are kept.
  個資欄位丟棄不回傳、不儲存。
- Release binaries are signed with cosign; see `docs/SIGNING.md`.
  Release binary 以 cosign 簽章，見 `docs/SIGNING.md`。
- Dependencies are pinned in `Cargo.lock`; Dependabot watches cargo and
  GitHub Actions. Secret scanning and push protection are enabled on GitHub.
  相依版本鎖定於 `Cargo.lock`，Dependabot 監控更新，GitHub 已啟用
  Secret Scanning 與 Push Protection。
