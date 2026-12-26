#!/usr/bin/env python3
"""Offline formatting tests for bot.py. Creator: HHHuang. MIT."""
import os, sys
sys.path.insert(0, os.path.dirname(__file__))
import bot

SUMMARY = {
    "totals": {"abc_facilities": 11475, "residential_institutions": 2205,
               "community_stations": 3967},
    "population": {"ym_roc": "11511"},
    "counties": [{
        "county_code": "68000", "county_zh": "桃園市", "abc_total": 1834,
        "a_sites": 60, "b_sites": 1700, "c_sites": 74,
        "categories": {"daycare": 77, "home_care": 200},
        "beds": 9000, "community_stations": 300, "elderly_65plus": 380000,
        "daycare_per_10k_elderly": 2.03, "home_care_per_10k_elderly": 5.26,
        "beds_per_10k_elderly": 236.8,
    }],
}


def test_info():
    s = bot.fmt_info(SUMMARY)
    assert "11475" in s and "1966" in s


def test_county_by_code_and_name():
    assert "桃園市" in bot.fmt_county(SUMMARY, "68000")
    assert "桃園市" in bot.fmt_county(SUMMARY, "桃園市")
    assert "查無" in bot.fmt_county(SUMMARY, "99999")


def test_facilities_empty_is_cannot_judge():
    assert "無法判讀" in bot.fmt_facilities({"facilities": []})


if __name__ == "__main__":
    test_info(); test_county_by_code_and_name(); test_facilities_empty_is_cannot_judge()
    print("telegram bot tests ok")
