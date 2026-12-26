# Telegram example / Telegram 範例

Creator: HHHuang. License: MIT.

Query bot example for taiwan-longterm-care. Not connected by default; run
with your own BotFather token to verify. Token only from the
`TELEGRAM_BOT_TOKEN` environment variable; chat whitelist via
`TELEGRAM_ALLOWED_CHAT_IDS` (comma-separated). Never commit a token.

```bash
export TELEGRAM_BOT_TOKEN=...          # your own bot token, env only
export TELEGRAM_ALLOWED_CHAT_IDS=123456789
export LONGTERM_CARE_BASE=http://127.0.0.1:8933
python3 telegram/bot.py
```

Commands: `/info`, `/county <code|name>`, `/search <keyword>`, `/hotline`,
`/id`. Gap hints are relative-to-median only; missing data means cannot
judge, never safe. For applying for care, call 1966.
