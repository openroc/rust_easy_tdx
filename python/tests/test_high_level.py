"""高层 API 测试（文件解析、涨跌幅规则、资金流统计、缓存）。"""

import os
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import pandas as pd

from easy_tdx import _cache, _codec, _df, _fundflow, _rules
from easy_tdx.models.enums import KlineCategory, Market


def _make_block_file(records):
    """构造一个最小可解析的板块文件。"""
    data = bytearray(b"\x00" * 384)
    data += struct.pack("<H", len(records))
    for name, codes in records:
        block = bytearray(b"\x00" * 2813)
        block[0 : len(name.encode("gbk"))] = name.encode("gbk")
        struct.pack_into("<HH", block, 9, len(codes), 0)
        for i, code in enumerate(codes):
            raw = code.encode("ascii")
            block[13 + i * 7 : 13 + i * 7 + len(raw)] = raw
        data += block
    return bytes(data)


def _make_financial_dat(report_date, report_size, entries):
    """构造一个最小可解析的专业财报 .dat 文件。

    entries: [(code, market_byte, [float, ...])]
    """
    header_size = struct.calcsize("<1hI1H3L")
    index_size = struct.calcsize("<6s1c1L")
    data_pos = header_size + index_size * len(entries)

    index = bytearray()
    payload = bytearray()
    for code, market_byte, fields in entries:
        offset = data_pos + len(payload)
        index += struct.pack(
            "<6s1c1L", code.encode("ascii"), bytes([market_byte]), offset
        )
        payload += struct.pack(f"<{len(fields)}f", *fields)

    header = struct.pack("<1hI1H3L", 0, report_date, len(entries), 0, report_size, 0)
    return header + bytes(index) + bytes(payload)


class CodecTest(unittest.TestCase):
    def test_parse_tdxhy_cfg(self):
        content = (
            "1|600000|银行|||银行\n"
            "0|000001|房地产|||房地产\n"
            "1|not6chars|ignored\n"
        ).encode("gbk")
        mapping = _codec.parse_tdxhy_cfg(content)
        self.assertEqual(mapping["600000"], ("银行", "银行"))
        self.assertEqual(mapping["000001"], ("房地产", "房地产"))
        self.assertNotIn("not6chars", mapping)

    def test_parse_block_dat(self):
        data = _make_block_file([("银行", ["600000", "600001"]), ("煤炭", ["601088"])])
        blocks = _codec.parse_block_dat(data, "block_zs.dat")
        self.assertEqual(len(blocks), 2)
        self.assertEqual(blocks[0]["name"], "银行")
        self.assertEqual(blocks[0]["category"], 0)
        self.assertEqual(blocks[0]["count"], 2)
        self.assertEqual(blocks[0]["codes"], ["600000", "600001"])
        self.assertEqual(blocks[1]["name"], "煤炭")

    def test_parse_block_dat_category_from_filename(self):
        data = _make_block_file([("概念", ["000001"])])
        self.assertEqual(_codec.parse_block_dat(data, "block_gn.dat")[0]["category"], 2)
        self.assertEqual(_codec.parse_block_dat(data, "block_fg.dat")[0]["category"], 3)

    def test_parse_block_dat_empty(self):
        self.assertEqual(_codec.parse_block_dat(b"", "block_zs.dat"), [])

    def test_parse_financial_file_list(self):
        data = b"gpcw20260331.zip,abcdef,1234\n\ngpcw20251231.zip,123456,99\n"
        files = _codec.parse_financial_file_list(data)
        self.assertEqual(
            files, [("gpcw20260331.zip", "abcdef", 1234), ("gpcw20251231.zip", "123456", 99)]
        )
        self.assertEqual(_codec.parse_financial_file_list(b""), [])

    def test_parse_financial_dat(self):
        fields = [1.5, 2.5, 3.5, 4.0]
        data = _make_financial_dat(20260331, 16, [("600000", 1, fields)])
        records = _codec.parse_financial_dat(data, 20260331)
        self.assertEqual(len(records), 1)
        code, market, report_date, values = records[0]
        self.assertEqual(code, "600000")
        self.assertEqual(market, 1)
        self.assertEqual(report_date, 20260331)
        self.assertEqual(values, fields)


class PriceRulesTest(unittest.TestCase):
    def test_main_board_10_percent(self):
        up, down = _rules.compute_price_limits(Market.SH, "600000", "浦发银行", 10.0)
        self.assertAlmostEqual(up, 11.0, places=2)
        self.assertAlmostEqual(down, 9.0, places=2)

    def test_st_5_percent(self):
        up, down = _rules.compute_price_limits(Market.SH, "600000", "ST浦发", 10.0)
        self.assertAlmostEqual(up, 10.5, places=2)
        self.assertAlmostEqual(down, 9.5, places=2)

    def test_chinext_20_percent(self):
        up, down = _rules.compute_price_limits(Market.SZ, "300001", "特锐德", 10.0)
        self.assertAlmostEqual(up, 12.0, places=2)
        self.assertAlmostEqual(down, 8.0, places=2)

    def test_bse_30_percent(self):
        up, down = _rules.compute_price_limits(Market.BJ, "430047", "诺思兰德", 10.0)
        self.assertAlmostEqual(up, 13.0, places=2)
        self.assertAlmostEqual(down, 7.0, places=2)

    def test_index_like_has_no_limit(self):
        self.assertEqual(
            _rules.compute_price_limits(Market.SH, "000001", "上证指数", 3000.0),
            (None, None),
        )

    def test_new_listing_window(self):
        self.assertEqual(
            _rules.get_no_limit_window_days(Market.SH, "600000", "浦发银行"), 5
        )
        self.assertEqual(_rules.get_no_limit_window_days(Market.BJ, "430047", "x"), 1)
        self.assertEqual(_rules.get_no_limit_window_days(Market.SH, "880005", "x"), 0)

        # 上市前 5 个交易日不设涨跌幅限制
        self.assertEqual(
            _rules.compute_price_limits(
                Market.SH, "600000", "浦发银行", 10.0, listed_days=3
            ),
            (None, None),
        )
        # 上市满 5 个交易日后恢复限制
        up, down = _rules.compute_price_limits(
            Market.SH, "600000", "浦发银行", 10.0, listed_days=6
        )
        self.assertAlmostEqual(up, 11.0, places=2)

    def test_invalid_pre_close(self):
        self.assertEqual(
            _rules.compute_price_limits(Market.SH, "600000", "浦发银行", 0.0),
            (None, None),
        )


class FundFlowTest(unittest.TestCase):
    def _record(self, price, vol, buyorsell, hour=9, minute=30):
        return {
            "hour": hour,
            "minute": minute,
            "price": price,
            "vol": vol,
            "buyorsell": buyorsell,
            "unknown_last": 0,
        }

    def test_classify_thresholds(self):
        records = [
            self._record(100.0, 200, 0),  # 2,000,000 -> super_in
            self._record(50.0, 100, 0),  # 500,000 -> large_in
            self._record(10.0, 100, 0),  # 100,000 -> medium_in
            self._record(1.0, 100, 0),  # 10,000 -> small_in
            self._record(100.0, 200, 1),  # super_out
            self._record(2.0, 0, 2),  # 未知方向 -> 忽略
        ]
        flow = _fundflow.classify_fund_flow(records)
        self.assertAlmostEqual(flow["super_in"], 2_000_000.0)
        self.assertAlmostEqual(flow["large_in"], 500_000.0)
        self.assertAlmostEqual(flow["medium_in"], 100_000.0)
        self.assertAlmostEqual(flow["small_in"], 10_000.0)
        self.assertAlmostEqual(flow["super_out"], 2_000_000.0)
        self.assertAlmostEqual(flow["large_out"], 0.0)

    def test_historical_fund_flow(self):
        # 10.0 * 100 手 * 100 股 = 100,000 元 -> 中单流入
        flow = _fundflow.historical_fund_flow(20250108, [self._record(10.0, 100, 0)])
        self.assertEqual((flow["year"], flow["month"], flow["day"]), (2025, 1, 8))
        self.assertAlmostEqual(flow["medium_in"], 100_000.0)

    def test_collect_transaction_records_dedup(self):
        page = [self._record(10.0, 100, 0, hour=9, minute=30 + i) for i in range(150)]

        def fetch_page(start, page_size):
            # 服务器在越界后重复返回最后一页
            return page

        records = _fundflow.collect_transaction_records(fetch_page, 2000)
        self.assertEqual(len(records), 150)

    def test_collect_transaction_records_stops_on_repeat(self):
        page = [self._record(10.0, 100, 0, hour=9, minute=30 + i) for i in range(100)]

        calls = []

        def fetch_page(start, page_size):
            calls.append(start)
            return page

        records = _fundflow.collect_transaction_records(fetch_page, 2000)
        self.assertEqual(len(records), 100)
        self.assertEqual(len(calls), 2)  # 第二页内容重复 -> 立即结束


class DataFrameBuilderTest(unittest.TestCase):
    def test_fund_flow_stat_df(self):
        df = _df.fund_flow_stat_df(
            {
                "super_in": 1.0,
                "large_in": 2.0,
                "medium_in": 3.0,
                "small_in": 4.0,
                "super_out": 5.0,
                "large_out": 6.0,
                "medium_out": 7.0,
                "small_out": 8.0,
            }
        )
        self.assertEqual(
            list(df.columns),
            [
                "super_in",
                "large_in",
                "medium_in",
                "small_in",
                "super_out",
                "large_out",
                "medium_out",
                "small_out",
            ],
        )

    def test_market_stat_df(self):
        df = _df.market_stat_df(
            {
                "up_count": 1,
                "down_count": 2,
                "neutral_count": 3,
                "suspended_count": 4,
                "total_count": 5,
                "total_amount": 6.0,
                "total_volume": 7.0,
                "total_market_cap": 8.0,
                "limit_up_count": 9,
                "limit_down_count": 10,
            }
        )
        self.assertEqual(list(df.columns)[0], "up_count")
        self.assertEqual(list(df.columns)[-1], "limit_down_count")

    def test_block_df(self):
        df = _df.block_df([{"name": "银行", "category": 0, "count": 2, "codes": ["600000"]}])
        self.assertEqual(list(df.columns), ["name", "category", "count", "codes"])
        self.assertEqual(df["codes"].iloc[0], ["600000"])

    def test_financial_dfs(self):
        df = _df.financial_file_list_df(
            [{"filename": "gpcw.zip", "hash": "abc", "filesize": 10}]
        )
        self.assertEqual(list(df.columns), ["filename", "hash", "filesize"])

        df = _df.financial_records_df(
            [{"code": "600000", "market": 1, "report_date": 20260331, "fields": [1.0]}]
        )
        self.assertEqual(list(df.columns), ["code", "market", "report_date", "fields"])

    def test_empty_frames(self):
        self.assertTrue(_df.block_df([]).empty)
        self.assertTrue(_df.market_stat_df({}).empty)


class CacheTest(unittest.TestCase):
    def test_security_list_cache_roundtrip(self):
        with tempfile.TemporaryDirectory() as tmp:
            # 缓存目录跟随 EASY_TDX_CONFIG_DIR（与 Rust 配置目录保持一致）。
            with mock.patch.dict(os.environ, {"EASY_TDX_CONFIG_DIR": tmp}):
                stocks = [{"market": 1, "code": "600000", "name": "浦发银行"}]
                _cache.save_security_list_cache(stocks)
                self.assertEqual(_cache.load_security_list_cache(), stocks)

    def test_cache_missing_returns_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            with mock.patch.dict(os.environ, {"EASY_TDX_CONFIG_DIR": tmp}):
                self.assertIsNone(_cache.load_security_list_cache())


class EnumTest(unittest.TestCase):
    def test_market_values(self):
        self.assertEqual(Market.SZ, 0)
        self.assertEqual(Market.SH, 1)
        self.assertEqual(Market.BJ, 2)

    def test_kline_category_values(self):
        self.assertEqual(KlineCategory.DAY, 4)
        self.assertEqual(KlineCategory.MIN_1, 7)

    def test_enums_are_ints(self):
        self.assertIsInstance(Market.SH, int)
        self.assertIsInstance(KlineCategory.DAY, int)


if __name__ == "__main__":
    unittest.main()
