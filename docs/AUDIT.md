# Audit / 相依稽核

Creator: HHHuang. License: MIT.

- `Cargo.lock` is committed and CI builds with `--locked`.
- Dependabot (`.github/dependabot.yml`) watches cargo and GitHub Actions
  weekly; GitHub secret scanning and push protection are enabled.
- Run locally before release:
  ```bash
  cargo audit            # if cargo-audit is installed
  cargo test --locked
  ```
- No vendored code, no build scripts beyond dependency crates, no network
  access at build time beyond crates.io.
- Upstream fetches are read-only HTTPS GETs to ltcpgis.mohw.gov.tw and
  www.ris.gov.tw; responses are parsed as data, never executed.
