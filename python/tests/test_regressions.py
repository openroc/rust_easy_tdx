"""深度 code review 中 P0 项的回归测试。

覆盖的问题：

* P0-1 负数 / NaN 超时应抛出 ``ValueError``，而不是让 Rust 侧 panic；
* P0-3 MAC 报价列表分页不应返回超过请求条数的数据；
* P0-7 证券列表分页失败时不应把不完整的结果写入本地缓存；
* P0-8 历史资金流在连接失败时应直接抛错，而不是退化成逐笔请求风暴。
"""

from __future__ import annotations

import unittest
from typing import Any

from easy_tdx import _core
from easy_tdx import client as client_mod
from easy_tdx.client import TdxClient
from easy_tdx.exceptions import TdxConnectionError
from easy_tdx.mac import client as mac_client
from easy_tdx.mac.client import MacClient


# =========================================================================== #
# P0-1 超时校验
# =========================================================================== #


class TestTimeoutValidation(unittest.TestCase):
    """非法超时必须报错，不能 panic。"""

    def test_negative_timeout_raises_value_error(self):
        with self.assertRaises(ValueError):
            _core.PyTdxClient("127.0.0.1", 9, -1.0, True, 0.0, True)

    def test_nan_timeout_raises_value_error(self):
        with self.assertRaises(ValueError):
            _core.PyTdxClient("127.0.0.1", 9, float("nan"), True, 0.0, True)

    def test_zero_timeout_raises_value_error(self):
        with self.assertRaises(ValueError):
            _core.PyTdxClient("127.0.0.1", 9, 0.0, True, 0.0, True)

    def test_python_client_rejects_negative_timeout(self):
        with self.assertRaises(ValueError):
            TdxClient("127.0.0.1", 9, -1.0)


# =========================================================================== #
# P0-3 MAC 报价列表分页
# =========================================================================== #


class _PagedQuotesCoreClient:
    """按 ``page_size`` 返回等量行的桩客户端。"""

    def __init__(self, *args: Any, **kwargs: Any) -> None:
        self.page_sizes: list[int] = []

    def board_members_quotes(
        self,
        board_code,
        sort_type,
        sort_order,
        start,
        page_size,
        fields=None,
        exclude_flags=None,
    ):
        self.page_sizes.append(page_size)
        return [
            {
                "market": 1,
                "code": f"{600000 + start + i:06d}",
                "name": "STOCK",
                "pre_close": 10.0,
                "close": 10.5,
                "vol": 100,
            }
            for i in range(page_size)
        ]


class _PagedQuotesCore:
    MacClient = _PagedQuotesCoreClient

    @staticmethod
    def get_mac_hosts():
        return ["1.2.3.4"]

    @staticmethod
    def get_port():
        return 7709

    @staticmethod
    def get_timeout():
        return 15.0

    @staticmethod
    def save_best_host(host):
        return None


class TestMacQuoteListPaging(unittest.TestCase):
    def setUp(self):
        self._orig_core = mac_client._core
        mac_client._core = _PagedQuotesCore()
        self.addCleanup(setattr, mac_client, "_core", self._orig_core)
        self.client = MacClient()

    def test_returns_exactly_requested_count(self):
        df = self.client.get_stock_quotes_list(0, start=0, count=100)
        self.assertEqual(len(df), 100)
        self.assertEqual(self.client._inner.page_sizes, [80, 20])

    def test_single_page_when_count_below_page_size(self):
        df = self.client.get_stock_quotes_list(0, start=0, count=10)
        self.assertEqual(len(df), 10)
        self.assertEqual(self.client._inner.page_sizes, [10])


# =========================================================================== #
# P0-7 证券列表缓存
# =========================================================================== #


class _FakeCache:
    def __init__(self) -> None:
        self.saved: list[list[dict[str, Any]]] = []

    def load_security_list_cache(self):
        return None

    def save_security_list_cache(self, stocks):
        self.saved.append(stocks)


class _SecurityListInner:
    """第 0 页成功、其余页失败的桩客户端。"""

    def __init__(self, fail_after_first: bool = True) -> None:
        self.fail_after_first = fail_after_first

    def get_security_count(self, market):
        # 2000 条 = 两页（start=0 与 start=1000），便于模拟第二页失败。
        return 2000

    def get_security_list(self, market, start):
        if self.fail_after_first and start > 0:
            raise RuntimeError("模拟分页失败")
        return [
            {
                "market": market,
                "code": "600000",
                "name": "STOCK",
                "pre_close": 1.0,
                "open": 1.0,
                "high": 1.0,
                "low": 1.0,
                "close": 1.0,
                "vol": 1,
                "amount": 1.0,
            }
        ]

    def get_report_file(self, filename, start, length):
        return b""


class TestSecurityListCache(unittest.TestCase):
    def _make_client(self, inner):
        client = object.__new__(TdxClient)
        client._inner = inner
        return client

    def test_partial_result_is_not_cached(self):
        cache = _FakeCache()
        orig_cache = client_mod._cache
        client_mod._cache = cache
        self.addCleanup(setattr, client_mod, "_cache", orig_cache)

        client = self._make_client(_SecurityListInner(fail_after_first=True))
        client.get_security_list_all(pages="all")
        self.assertEqual(cache.saved, [], "分页失败时不应写入缓存")

    def test_complete_result_is_cached(self):
        cache = _FakeCache()
        orig_cache = client_mod._cache
        client_mod._cache = cache
        self.addCleanup(setattr, client_mod, "_cache", orig_cache)

        client = self._make_client(_SecurityListInner(fail_after_first=False))
        client.get_security_list_all(pages="all")
        self.assertEqual(len(cache.saved), 1, "完整结果应当写入缓存")


# =========================================================================== #
# P0-8 历史资金流
# =========================================================================== #


class _FundFlowConnectionErrorInner:
    def get_history_fund_flow(self, market, code, start, count):
        raise TdxConnectionError("模拟连接失败")

    def get_security_bars(self, *args, **kwargs):
        raise AssertionError("连接失败时不应进入回退路径")


class _FundFlowEmptyInner:
    """直连接口返回空列表（服务器不支持），走回退路径。"""

    def __init__(self, bars: int) -> None:
        self.bars = bars
        self.dates: list[int] = []

    def get_history_fund_flow(self, market, code, start, count):
        return []

    def get_security_bars(self, market, code, category, start, count):
        return [
            {"year": 2026, "month": 1, "day": (i % 28) + 1}
            for i in range(self.bars)
        ]

    def get_history_transaction_data(self, market, code, date, start, count):
        self.dates.append(date)
        return []


class TestHistoryFundFlow(unittest.TestCase):
    def _make_client(self, inner):
        client = object.__new__(TdxClient)
        client._inner = inner
        return client

    def test_connection_error_is_not_swallowed(self):
        client = self._make_client(_FundFlowConnectionErrorInner())
        with self.assertRaises(TdxConnectionError):
            client.get_history_fund_flow(1, "600000")

    def test_fallback_is_capped(self):
        inner = _FundFlowEmptyInner(bars=300)
        client = self._make_client(inner)
        client.get_history_fund_flow(1, "600000", count=300)
        self.assertEqual(
            len(inner.dates),
            client_mod._FUND_FLOW_FALLBACK_MAX_DAYS,
            "回退路径的天数应受上限约束",
        )


if __name__ == "__main__":  # pragma: no cover
    unittest.main()
