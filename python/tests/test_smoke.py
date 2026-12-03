import os
import tempfile
import unittest
from pathlib import Path

import pandas as pd

from easy_tdx import (
    bars_df_from_bytes,
    bars_from_bytes,
    block_info_from_bytes,
    block_info_meta_from_bytes,
    company_info_category_df_from_bytes,
    company_info_category_from_bytes,
    company_info_content_from_bytes,
    count_from_bytes,
    finance_info_df_from_bytes,
    finance_info_from_bytes,
    get_best_host,
    get_calc_hosts,
    get_known_hosts,
    get_port,
    get_timeout,
    history_fund_flow_df_from_bytes,
    history_fund_flow_from_bytes,
    history_minute_time_df_from_bytes,
    history_minute_time_from_bytes,
    history_transaction_data_df_from_bytes,
    history_transaction_data_from_bytes,
    index_bars_df_from_bytes,
    index_bars_from_bytes,
    minute_time_df_from_bytes,
    minute_time_from_bytes,
    quotes_df_from_bytes,
    quotes_from_bytes,
    report_file_from_bytes,
    save_best_host,
    security_list_df_from_bytes,
    security_list_from_bytes,
    transaction_data_df_from_bytes,
    transaction_data_from_bytes,
    xdxr_info_df_from_bytes,
    xdxr_info_from_bytes,
)

FIXTURES = Path(__file__).resolve().parents[2] / "tests" / "fixtures"
SH = 1
DAY = 4
INDEX_BODY = bytes.fromhex(
    "020033263501a80f0a145e53fb1c4c32f1c64d01020304"
    "3726350145050a4a53fb1c4c32f1c64d01020304"
)


def fixture(name: str) -> bytes:
    return bytes.fromhex((FIXTURES / f"{name}.hex").read_text().strip())


class SmokeTest(unittest.TestCase):
    def test_offline_fixture_to_dataframe(self):
        body = fixture("security_quotes")
        quotes = quotes_from_bytes(body)
        self.assertEqual(len(quotes), 1)
        quote = quotes[0]
        self.assertEqual(quote["market"], SH)  # same as easy_tdx.models.enums.Market
        self.assertEqual(quote["code"], "600000")
        self.assertEqual(quote["pre_close"], 9.93)

        df = quotes_df_from_bytes(body)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(list(df["code"]), ["600000"])
        # prove pandas/indicator layer can consume the wrapper output directly
        rolled = float(df["price"].rolling(1).mean().iloc[-1])
        self.assertEqual(rolled, float(df["price"].iloc[-1]))

    def test_security_count_fixture(self):
        self.assertEqual(count_from_bytes(fixture("security_count")), 26885)

    def test_security_list_fixture(self):
        body = fixture("security_list")
        records = security_list_from_bytes(body, SH)
        self.assertEqual(len(records), 1000)
        first = records[0]
        self.assertEqual(first["market"], SH)
        self.assertEqual(first["code"], "999999")
        self.assertEqual(first["name"], "上证指数")
        self.assertEqual(first["volunit"], 100)
        self.assertEqual(first["decimal_point"], 2)
        self.assertAlmostEqual(first["pre_close"], 3966.171142578125, places=9)

        df = security_list_df_from_bytes(body, SH)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 1000)
        self.assertEqual(df["name"].iloc[0], "上证指数")

    def test_security_bars_fixture(self):
        body = fixture("security_bars")
        bars = bars_from_bytes(body, DAY)
        self.assertEqual(len(bars), 5)

        first = bars[0]
        self.assertEqual(first["datetime_str"], "2026-04-03 15:00")
        self.assertEqual((first["year"], first["month"], first["day"]), (2026, 4, 3))
        self.assertEqual((first["hour"], first["minute"]), (15, 0))
        self.assertEqual(first["open"], 10.25)
        self.assertEqual(first["close"], 10.12)
        self.assertEqual(first["high"], 10.25)
        self.assertEqual(first["low"], 10.08)
        self.assertEqual(first["vol"], 41_151_820.0)
        self.assertEqual(first["amount"], 417_211_968.0)

        df = bars_df_from_bytes(body, DAY)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 5)
        self.assertTrue((df["high"] >= df["open"]).all())
        self.assertTrue((df["low"] <= df["close"]).all())

    def test_index_bars_skips_extra_tail(self):
        bars = index_bars_from_bytes(INDEX_BODY, DAY)
        self.assertEqual(len(bars), 2)

        first = bars[0]
        self.assertEqual(first["datetime_str"], "2026-04-03 15:00")
        self.assertEqual(first["open"], 1.0)
        self.assertEqual(first["close"], 1.01)
        self.assertEqual(first["high"], 1.02)
        self.assertEqual(first["low"], 0.97)
        self.assertEqual(first["vol"], 41_151_820.0)
        self.assertEqual(first["amount"], 417_211_968.0)

        second = bars[1]
        self.assertEqual(second["datetime_str"], "2026-04-07 15:00")
        self.assertEqual(second["open"], 1.005)
        self.assertEqual(second["close"], 1.01)
        self.assertEqual(second["high"], 1.015)
        self.assertEqual(second["low"], 0.995)

        df = index_bars_df_from_bytes(INDEX_BODY, DAY)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 2)

    def test_history_minute_time_fixture(self):
        body = fixture("history_minute_time")
        bars = history_minute_time_from_bytes(body, 20250108)
        self.assertEqual(len(bars), 240)

        first = bars[0]
        self.assertAlmostEqual(first["price"], 10.29, places=2)
        self.assertEqual(first["vol"], 10044)
        self.assertEqual(first["datetime"], "2025-01-08 09:30:00")
        self.assertEqual(bars[-1]["datetime"], "2025-01-08 14:59:00")

        df = history_minute_time_df_from_bytes(body, 20250108)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 240)
        self.assertEqual(df["datetime"].iloc[0], pd.Timestamp("2025-01-08 09:30:00"))

    def test_finance_info_fixture(self):
        body = fixture("finance_info")
        info = finance_info_from_bytes(body)
        self.assertEqual(info["market"], SH)
        self.assertEqual(info["code"], "600000")
        self.assertAlmostEqual(info["liutong_guben"], 33_305_837_500.0, delta=1e6)
        self.assertAlmostEqual(info["zong_guben"], 33_305_837_500.0, delta=1e6)
        self.assertAlmostEqual(info["meigujing_zichan"], 22.13, places=1)
        self.assertEqual(info["updated_date"], 20260331)
        self.assertEqual(info["ipo_date"], 19991110)

        df = finance_info_df_from_bytes(body)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 1)
        self.assertEqual(df["code"].iloc[0], "600000")

    def test_xdxr_info_fixture(self):
        body = fixture("xdxr_info")
        records = xdxr_info_from_bytes(body)
        self.assertEqual(len(records), 87)

        first = records[0]
        self.assertEqual(first["market"], SH)
        self.assertEqual(first["code"], "600000")
        self.assertEqual(
            (first["year"], first["month"], first["day"], first["category"]),
            (1999, 11, 10, 5),
        )
        self.assertEqual(first["name"], "股本变化")

        # category == 1 的分红字段已从“每 10 股”归一化为“每股”
        cash = next(
            r
            for r in records
            if (r["year"], r["month"], r["day"], r["category"]) == (2000, 7, 6, 1)
        )
        self.assertAlmostEqual(cash["fenhong"], 0.15, places=6)

        bonus = next(
            r
            for r in records
            if (r["year"], r["month"], r["day"], r["category"]) == (2002, 8, 22, 1)
        )
        self.assertAlmostEqual(bonus["fenhong"], 0.2, places=6)
        self.assertAlmostEqual(bonus["songzhuangu"], 0.5, places=6)

        # 股本变动记录的单位是万股
        last = records[-1]
        self.assertAlmostEqual(last["hou_zongguben"], 3_330_583.75, delta=1.0)

        df = xdxr_info_df_from_bytes(body)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 87)

    def test_transaction_fixture(self):
        body = fixture("transaction")
        records = transaction_data_from_bytes(body)
        self.assertEqual(len(records), 10)

        first = records[0]
        self.assertEqual((first["hour"], first["minute"]), (14, 59))
        self.assertAlmostEqual(first["price"], 9.9, places=2)
        self.assertEqual(first["vol"], 0)

        df = transaction_data_df_from_bytes(body)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 10)

    def test_history_transaction_fixture(self):
        body = fixture("history_transaction")
        records = history_transaction_data_from_bytes(body)
        self.assertEqual(len(records), 10)

        first = records[0]
        self.assertEqual((first["hour"], first["minute"]), (14, 56))
        self.assertAlmostEqual(first["price"], 10.3, places=2)
        self.assertEqual(first["vol"], 50)

        df = history_transaction_data_df_from_bytes(body, 20250108)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 10)
        self.assertEqual(
            list(df.columns), ["datetime", "price", "vol", "buyorsell", "unknown_last"]
        )
        self.assertEqual(df["datetime"].iloc[0], pd.Timestamp("2025-01-08 14:56:00"))

    def test_company_info_fixture(self):
        category_body = fixture("company_info_category")
        categories = company_info_category_from_bytes(category_body)
        self.assertEqual(len(categories), 16)

        first = categories[0]
        self.assertEqual(first["filename"], "600000.txt")
        self.assertEqual(first["start"], 0)
        self.assertEqual(first["length"], 11426)

        df = company_info_category_df_from_bytes(category_body)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 16)

        content = company_info_content_from_bytes(fixture("company_info_content"))
        self.assertTrue(content.startswith("☆最新提示☆ ◇600000 浦发银行 更新日期："))
        self.assertIn("浦发银行", content)

    def test_minute_time_fixture(self):
        body = fixture("minute_time")
        bars = minute_time_from_bytes(body)
        self.assertEqual(len(bars), 240)

        first = bars[0]
        self.assertAlmostEqual(first["price"], 0.01, places=3)
        self.assertEqual(first["vol"], 48)
        self.assertEqual(first["unknown_1"], 54)

        df = minute_time_df_from_bytes(body, 20250108)
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 240)
        self.assertEqual(list(df.columns), ["datetime", "price", "vol"])
        self.assertEqual(df["datetime"].iloc[0], pd.Timestamp("2025-01-08 09:30:00"))
        self.assertEqual(df["datetime"].iloc[120], pd.Timestamp("2025-01-08 13:00:00"))

    def test_history_fund_flow_parser(self):
        # 9 字节头 + 条数 + 1 条记录（日期 + 8 个自定义浮点）
        body = bytearray(b"\x00" * 9)
        body += (1).to_bytes(2, "little")
        body += (20240102).to_bytes(4, "little")
        body += b"\x00" * 32

        flows = history_fund_flow_from_bytes(bytes(body))
        self.assertEqual(len(flows), 1)
        self.assertEqual(
            (flows[0]["year"], flows[0]["month"], flows[0]["day"]), (2024, 1, 2)
        )
        self.assertEqual(flows[0]["super_in"], 0.0)
        self.assertEqual(flows[0]["main_net_inflow"], 0.0)

        df = history_fund_flow_df_from_bytes(bytes(body))
        self.assertIsInstance(df, pd.DataFrame)
        self.assertEqual(len(df), 1)
        self.assertEqual(
            list(df.columns),
            [
                "date",
                "super_in",
                "super_out",
                "large_in",
                "large_out",
                "medium_in",
                "medium_out",
                "small_in",
                "small_out",
            ],
        )
        self.assertEqual(df["date"].iloc[0], pd.Timestamp("2024-01-02"))

    def test_block_and_report_file_parsers(self):
        body = b"\x00\x00\x00\x00" + b"payload-bytes"
        self.assertEqual(block_info_from_bytes(body), b"payload-bytes")
        self.assertEqual(report_file_from_bytes(body), b"payload-bytes")

        meta_body = bytearray(b"\x00" * 38)
        meta_body[0:4] = (1234).to_bytes(4, "little")
        meta_body[5:37] = b"0123456789abcdef0123456789abcdef"
        size, md5 = block_info_meta_from_bytes(bytes(meta_body))
        self.assertEqual(size, 1234)
        self.assertEqual(md5, "0123456789abcdef0123456789abcdef")


class DataFrameSchemaTest(unittest.TestCase):
    """列名与列顺序对齐 easy_tdx 原实现（date/datetime 合并规则）。"""

    def test_bars_day_columns(self):
        df = bars_df_from_bytes(fixture("security_bars"), DAY)
        self.assertEqual(
            list(df.columns),
            ["date", "open", "close", "high", "low", "vol", "amount"],
        )
        self.assertEqual(df["date"].iloc[0], pd.Timestamp("2026-04-03"))
        self.assertNotIn("year", df.columns)

    def test_quotes_columns(self):
        df = quotes_df_from_bytes(fixture("security_quotes"))
        self.assertEqual(list(df.columns)[0], "market")
        self.assertEqual(list(df.columns)[-1], "open_amount")
        self.assertIn("limit_up", df.columns)
        self.assertIn("server_time", df.columns)

    def test_security_list_columns(self):
        df = security_list_df_from_bytes(fixture("security_list"), SH)
        self.assertEqual(
            list(df.columns),
            [
                "market",
                "code",
                "name",
                "volunit",
                "decimal_point",
                "pre_close",
                "industry_tdx",
                "industry_sw",
            ],
        )

    def test_finance_columns(self):
        df = finance_info_df_from_bytes(fixture("finance_info"))
        self.assertEqual(list(df.columns)[0], "market")
        self.assertEqual(list(df.columns)[-1], "reserve2")
        self.assertIn("meigujing_zichan", df.columns)

    def test_xdxr_columns(self):
        df = xdxr_info_df_from_bytes(fixture("xdxr_info"))
        self.assertEqual(list(df.columns)[0], "date")
        self.assertIn("panqian_liutong", df.columns)
        self.assertNotIn("year", df.columns)

    def test_transaction_columns(self):
        df = transaction_data_df_from_bytes(fixture("transaction"), 20250108)
        self.assertEqual(
            list(df.columns),
            ["datetime", "price", "vol", "buyorsell", "unknown_last"],
        )

    def test_history_minute_columns(self):
        df = history_minute_time_df_from_bytes(fixture("history_minute_time"), 20250108)
        self.assertEqual(list(df.columns), ["datetime", "price", "vol"])

    def test_company_category_columns(self):
        df = company_info_category_df_from_bytes(fixture("company_info_category"))
        self.assertEqual(list(df.columns), ["name", "filename", "start", "length"])


class ConfigTest(unittest.TestCase):
    def test_config_roundtrip(self):
        with tempfile.TemporaryDirectory() as tmp:
            os.environ["EASY_TDX_CONFIG_DIR"] = tmp
            try:
                save_best_host("9.9.9.9")
                self.assertEqual(get_best_host(), "9.9.9.9")
                self.assertTrue((Path(tmp) / "config.json").exists())
                self.assertGreaterEqual(len(get_known_hosts()), 50)
                self.assertGreaterEqual(len(get_calc_hosts()), 1)
            finally:
                os.environ.pop("EASY_TDX_CONFIG_DIR", None)

    def test_defaults(self):
        self.assertEqual(get_port(), 7709)
        self.assertGreater(get_timeout(), 0)
        self.assertTrue(get_best_host())


if __name__ == "__main__":
    unittest.main()
