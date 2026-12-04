"""扩展行情（ex 协议）Python 层测试——完全离线，不触网。"""

import unittest
from datetime import date
from unittest import mock

from easy_tdx import _core
from easy_tdx.ex import KNOWN_EX_HOSTS, KNOWN_EX_MARKETS, MAC_EX_HOSTS, ExTdxClient, MacExClient
from easy_tdx.ex import _hk_transaction as hk
from easy_tdx.ex.client import _quotes_to_df, _resolve_field_bits


class _FakeExClient:
    """最小化的 ex 客户端替身，记录调用参数。"""

    def __init__(self, batches=None):
        self.batches = list(batches or [])
        self.calls = []

    def get_transaction_data(self, market, code, start, count):
        self.calls.append(("today", market, code, start, count))
        return self._next()

    def get_history_transaction_data(self, market, code, date, start, count):
        self.calls.append(("history", market, code, date, start, count))
        return self._next()

    def _next(self):
        if not self.batches:
            return []
        return self.batches.pop(0)


def _record(hour=9, minute=30, second=0, price=431400, volume=100, nature=1, zengcang=0):
    return {
        "hour": hour,
        "minute": minute,
        "second": second,
        "price": price,
        "volume": volume,
        "zengcang": zengcang,
        "nature": nature,
    }


def _distinct_records(count, start=0):
    """生成 count 条互不相同的逐笔成交记录。"""
    return [_record(second=start + i) for i in range(count)]


class ExModelsTest(unittest.TestCase):
    def test_known_markets(self):
        self.assertIn(31, KNOWN_EX_MARKETS)
        self.assertIn(47, KNOWN_EX_MARKETS)
        self.assertEqual(KNOWN_EX_MARKETS[31], "香港主板")

    def test_known_hosts(self):
        self.assertIsInstance(KNOWN_EX_HOSTS, list)
        self.assertTrue(KNOWN_EX_HOSTS)
        self.assertTrue(all(isinstance(h, str) for h in KNOWN_EX_HOSTS))
        self.assertIsInstance(MAC_EX_HOSTS, list)
        self.assertTrue(MAC_EX_HOSTS)


class HkTransactionTest(unittest.TestCase):
    def test_is_hk_stock_market(self):
        self.assertTrue(hk.is_hk_stock_market(31))
        self.assertTrue(hk.is_hk_stock_market(48))
        self.assertFalse(hk.is_hk_stock_market(47))
        self.assertFalse(hk.is_hk_stock_market(23))

    def test_map_record_scales_price(self):
        mapped = hk._map_record(_record(price=431400, volume=7, nature=2))
        self.assertAlmostEqual(mapped.price, 431.4)
        self.assertEqual(mapped.vol, 7)
        self.assertEqual(mapped.trade_count, 0)
        self.assertEqual(mapped.bs_flag, 2)
        self.assertEqual((mapped.time.hour, mapped.time.minute), (9, 30))

    def test_fetch_hk_transactions_paginates(self):
        client = _FakeExClient([_distinct_records(2), _distinct_records(2, start=2)])
        with mock.patch.object(hk, "_HK_TRANSACTION_PAGE_SIZE", 2):
            result = hk.fetch_hk_transactions(client, 31, "00700", None, 0, 4)
        self.assertEqual(len(result), 4)
        self.assertEqual(client.calls[0][0], "today")
        # 第二页的 start 偏移量为上一页返回条数
        self.assertEqual(client.calls[1][3], 2)

    def test_fetch_hk_transactions_dedups_repeated_page(self):
        # 服务器翻页越界时会重复返回最后一页，内容重复的记录只保留一条。
        page = _distinct_records(2)
        client = _FakeExClient([page, list(page)])
        with mock.patch.object(hk, "_HK_TRANSACTION_PAGE_SIZE", 2):
            result = hk.fetch_hk_transactions(client, 31, "00700", None, 0, 4)
        self.assertEqual(len(result), 2)

    def test_fetch_hk_transactions_uses_history_command(self):
        client = _FakeExClient([[_record()]])
        hk.fetch_hk_transactions(client, 31, "00700", date(2025, 1, 8), 0, 1)
        self.assertEqual(client.calls[0][0], "history")
        self.assertEqual(client.calls[0][3], 20250108)

    def test_fetch_all_hk_transactions_stops_on_short_page(self):
        client = _FakeExClient([_distinct_records(2)])
        result = hk.fetch_all_hk_transactions(client, 31, "00700", None)
        self.assertEqual(len(result), 2)
        self.assertEqual(len(client.calls), 1)

    def test_fetch_all_hk_transactions_caps_pages(self):
        page_size = 3
        max_pages = 4
        # 每页记录内容互不相同（否则会被去重逻辑合并）。
        pages = [
            _distinct_records(page_size, start=page * page_size)
            for page in range(max_pages + 5)
        ]
        client = _FakeExClient(pages)
        with mock.patch.object(hk, "_HK_TRANSACTION_PAGE_SIZE", page_size), mock.patch.object(
            hk, "_HK_TRANSACTION_MAX_PAGES", max_pages
        ):
            result = hk.fetch_all_hk_transactions(client, 31, "00700", None)
        self.assertEqual(len(client.calls), max_pages)
        self.assertEqual(len(result), max_pages * page_size)


class ExClientTest(unittest.TestCase):
    def test_construction_is_lazy(self):
        # 不可达主机不应在构造时抛错（连接推迟到首次使用）。
        client = ExTdxClient("127.0.0.1", 7727, 0.5)
        self.assertFalse(client.is_connected())
        self.assertEqual(client.port, 7727)

    def test_close_without_connection_is_noop(self):
        ExTdxClient("127.0.0.1", 7727, 0.5).close()

    def test_mac_ex_construction_is_lazy(self):
        client = MacExClient("127.0.0.1", 7727, 0.5)
        self.assertFalse(client.is_connected())

    def test_resolve_field_bits(self):
        self.assertIsNone(_resolve_field_bits(None))
        bits = _resolve_field_bits("COMMON")
        self.assertTrue(bits)
        self.assertEqual(bits, sorted(_core.mac_preset_bits("COMMON")))
        self.assertEqual(_resolve_field_bits([1, 2, 2]), [1, 2])

    def test_resolve_field_bits_accepts_preset_field(self):
        from easy_tdx.mac import PresetField

        self.assertEqual(
            _resolve_field_bits(PresetField.COMMON),
            sorted(_core.mac_preset_bits("COMMON")),
        )

    def test_mac_client_exposes_indicator_helper(self):
        import inspect

        from easy_tdx.mac import MacClient

        sig = inspect.signature(MacClient.get_stock_kline_with_indicators)
        self.assertIn("indicators", sig.parameters)
        self.assertIn("bar_time", sig.parameters)

    def test_ex_helpers_do_not_shadow_ashare_helpers(self):
        import inspect

        import easy_tdx

        # ex 侧的同名助手只应在 easy_tdx.ex 下暴露，不得覆盖顶层 A 股助手。
        # A 股版需要 date 参数（补时间标签），ex 版不需要。
        self.assertEqual(
            list(inspect.signature(easy_tdx.history_minute_time_from_bytes).parameters),
            ["body", "date", "as_models"],
        )
        self.assertEqual(
            list(inspect.signature(easy_tdx.minute_time_from_bytes).parameters),
            ["body", "as_models"],
        )
        from easy_tdx.ex import history_minute_time_from_bytes as ex_helper

        self.assertEqual(list(inspect.signature(ex_helper).parameters), ["body"])

    def test_quotes_to_df_flattens_fields(self):
        df = _quotes_to_df(
            [{"market": 1, "code": "600000", "name": "浦发银行", "close": 10.5}]
        )
        self.assertEqual(list(df.columns), ["market", "code", "name", "close"])
        self.assertEqual(len(df), 1)


if __name__ == "__main__":
    unittest.main()
