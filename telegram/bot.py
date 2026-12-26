#!/usr/bin/env python3
"""taiwan-longterm-care Telegram query example. Creator: HHHuang. MIT.

Token only from TELEGRAM_BOT_TOKEN env; chat whitelist
TELEGRAM_ALLOWED_CHAT_IDS. Commands: /info /county <code|name>
/search <keyword> /hotline /id. Not connected by default; run with your
own BotFather token to verify. Gap hints are relative-to-median only;
missing data means cannot judge, never safe. To apply for care, call 1966.
"""
import json, os, sys, urllib.parse, urllib.request

BASE = os.environ.get("LONGTERM_CARE_BASE", "http://127.0.0.1:8933")


def api(path):
    req = urllib.request.Request(BASE + path)
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)


def fmt_info(j):
    t = j.get("totals") or {}
    pop = (j.get("population") or {}).get("ym_roc") or "無法判讀（背景抓取中）"
    return (f"長照資源：ABC 特約單位 {t.get('abc_facilities')}、"
            f"住宿式機構 {t.get('residential_institutions')}、"
            f"社區照顧關懷據點 {t.get('community_stations')}；"
            f"老年人口統計年月（民國）{pop}。\n"
            "申請長照請撥 1966（週一至週五 8:30-12:00、13:30-17:30）。")


def fmt_county(j, key):
    for c in j.get("counties") or []:
        if key in (c.get("county_code"), c.get("county_zh")):
            cats = c.get("categories") or {}
            return (f"{c['county_zh']}：ABC {c['abc_total']}（A{c['a_sites']}/"
                    f"B{c['b_sites']}/C{c['c_sites']}）、日照 {cats.get('daycare')}、"
                    f"居家 {cats.get('home_care')}、住宿床數 {c['beds']}、"
                    f"關懷據點 {c['community_stations']}、65+人口 {c.get('elderly_65plus')}。\n"
                    f"每萬長者：日照 {c.get('daycare_per_10k_elderly')}、"
                    f"居家 {c.get('home_care_per_10k_elderly')}、"
                    f"床數 {c.get('beds_per_10k_elderly')}（缺口提示僅相對中位數，"
                    "無法判讀不代表充足）。")
    return "查無此縣市（代碼如 68000 桃園市）。"


def fmt_facilities(j, limit=10):
    lines = []
    for f in (j.get("facilities") or [])[:limit]:
        lines.append(f"- [{f.get('county_zh')}] {f.get('name')} "
                     f"({','.join(f.get('categories') or [])}) {f.get('phone') or ''}")
    return "\n".join(lines) or "查無符合機構（無法判讀不代表沒有服務，請撥 1966）。"


def handle(text):
    parts = text.strip().split(maxsplit=1)
    cmd = parts[0].split("@")[0] if parts else ""
    arg = parts[1] if len(parts) > 1 else ""
    if cmd == "/info":
        return fmt_info(api("/api/summary"))
    if cmd == "/county" and arg:
        return fmt_county(api("/api/summary"), arg.strip())
    if cmd == "/search" and arg:
        q = urllib.parse.quote(arg.strip())
        return fmt_facilities(api(f"/api/facilities?q={q}&limit=10"))
    if cmd == "/hotline":
        h = api("/api/hotline")
        return f"長照專線 {h['hotline']}：{h['hours_zh']}，前 5 分鐘免費。{h['official_site']}"
    return "指令：/info /county <代碼|縣市> /search <關鍵字> /hotline /id"


def main():
    token = os.environ.get("TELEGRAM_BOT_TOKEN", "")
    allowed = {s.strip() for s in os.environ.get("TELEGRAM_ALLOWED_CHAT_IDS", "").split(",") if s.strip()}
    if not token:
        print("TELEGRAM_BOT_TOKEN env required (never commit a token)", file=sys.stderr)
        return 2
    offset = 0
    while True:
        url = (f"https://api.telegram.org/bot{token}/getUpdates"
               f"?timeout=30&offset={offset}")
        with urllib.request.urlopen(url, timeout=40) as r:
            updates = json.load(r).get("result", [])
        for u in updates:
            offset = u["update_id"] + 1
            msg = u.get("message") or {}
            chat_id = str((msg.get("chat") or {}).get("id", ""))
            text = msg.get("text", "")
            if text.startswith("/id"):
                reply = f"chat_id: {chat_id}"
            elif allowed and chat_id not in allowed:
                continue
            else:
                try:
                    reply = handle(text)
                except Exception as e:  # upstream failure: cannot judge
                    reply = f"無法判讀（上游或本機服務異常）：{e}"
            data = urllib.parse.urlencode({"chat_id": chat_id, "text": reply}).encode()
            urllib.request.urlopen(
                f"https://api.telegram.org/bot{token}/sendMessage", data=data, timeout=20)


if __name__ == "__main__":
    sys.exit(main())
