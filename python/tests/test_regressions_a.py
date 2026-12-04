"""A 组回归测试：示例 / 公开 API 的必现缺陷。

覆盖的问题：

* A-1（P1-1）``from_dataframe(df, HistoricalFundFlow)`` 之前必然抛 TypeError
  （历史资金流帧只有 ``date`` 列，模型却要求 ``year``/``month``/``day``）；
* A-1' 同根因：``from_dataframe(bars_df, SecurityBar)`` 之前必然抛 KeyError
  （K 线帧只有 ``date`` / ``datetime`` 列）；
* A-2（P1-2）``CninfoClient`` / ``SinaClient`` 不支持 ``with`` 上下文管理器，
  导致 ``examples/13_http/`` 下三个示例直接崩溃；
* A-3（P2-34）``examples/10_ex/ex_instrument_quote.py`` 在 ``pre_close == 0``
  时除零崩溃；
* A-4（P2-35）``examples/10_ex/ex_instrument_quote_list.py`` 传了服务器不支持的
  ``category=0``。
"""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

import pandas as pd

from easy_tdx import HistoricalFundFlow, SecurityBar, from_dataframe
from easy_tdx.cninfo import CninfoClient
from easy_tdx.sina import SinaClient

EXAMPLES = Path(__file__).resolve().parents[2] / "examples"


def _load_example(relative: str):
    """按文件路径加载示例脚本（示例目录不是包）。"""
    path = EXAMPLES / relative
    name = f"_easy_tdx_example_{path.stem}"
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


# =========================================================================== #
# A-1 / A-1'  from_dataframe 能还原本库自己产出的 DataFrame
# =========================================================================== #


class TestFromDataFrameWithOwnFrames(unittest.TestCase):
    """`from_dataframe` 必须能处理本库自己产出的帧。"""

    def test_historical_fund_flow_with_date_column(self):
        # get_history_fund_flow() 的帧结构：date 列 + 8 个资金流字段
        df = pd.DataFrame(
            [
                {
                    "date": pd.Timestamp("2026-03-01"),
                    "super_in": 1.0,
                    "super_out": 2.0,
                    "large_in": 3.0,
                    "large_out": 4.0,
                    "medium_in": 5.0,
                    "medium_out": 6.0,
                    "small_in": 7.0,
                    "small_out": 8.0,
                }
            ]
        )
        flows = from_dataframe(df, HistoricalFundFlow)
        self.assertEqual(len(flows), 1)
        flow = flows[0]
        self.assertEqual((flow.year, flow.month, flow.day), (2026, 3, 1))
        self.assertEqual(flow.super_in, 1.0)
        self.assertAlmostEqual(flow.main_net_inflow, (1.0 + 3.0) - (2.0 + 4.0))

    def test_historical_fund_flow_from_dict_still_works(self):
        # 已经是 year/month/day 的行不受影响（向后兼容）
        flow = HistoricalFundFlow.from_dict(
            {
                "year": 2026,
                "month": 3,
                "day": 1,
                "super_in": 1.0,
                "super_out": 0.0,
                "large_in": 0.0,
                "large_out": 0.0,
                "medium_in": 0.0,
                "medium_out": 0.0,
                "small_in": 0.0,
                "small_out": 0.0,
            }
        )
        self.assertEqual((flow.year, flow.month, flow.day), (2026, 3, 1))

    def test_security_bar_with_date_column(self):
        # 日线帧：date 列 + OHLCV
        df = pd.DataFrame(
            [
                {
                    "date": pd.Timestamp("2026-03-01"),
                    "open": 10.0,
                    "close": 10.5,
                    "high": 10.8,
                    "low": 9.9,
                    "vol": 1000.0,
                    "amount": 10500.0,
                }
            ]
        )
        bars = from_dataframe(df, SecurityBar)
        self.assertEqual(len(bars), 1)
        bar = bars[0]
        self.assertEqual((bar.year, bar.month, bar.day), (2026, 3, 1))
        # 日线没有时分，按收盘时间 15:00 处理（与参考实现一致）
        self.assertEqual((bar.hour, bar.minute), (15, 0))

    def test_security_bar_with_datetime_column(self):
        # 分钟线帧：datetime 列 + OHLCV
        df = pd.DataFrame(
            [
                {
                    "datetime": pd.Timestamp("2026-03-01 09:35"),
                    "open": 10.0,
                    "close": 10.5,
                    "high": 10.8,
                    "low": 9.9,
                    "vol": 1000.0,
                    "amount": 10500.0,
                }
            ]
        )
        bars = from_dataframe(df, SecurityBar)
        bar = bars[0]
        self.assertEqual((bar.year, bar.month, bar.day), (2026, 3, 1))
        self.assertEqual((bar.hour, bar.minute), (9, 35))

    def test_security_bar_from_dict_still_works(self):
        bar = SecurityBar.from_dict(
            {
                "open": 10.0,
                "close": 10.5,
                "high": 10.8,
                "low": 9.9,
                "vol": 1000.0,
                "amount": 10500.0,
                "year": 2026,
                "month": 3,
                "day": 1,
                "hour": 15,
                "minute": 0,
            }
        )
        self.assertEqual(bar.datetime_str, "2026-03-01 15:00")


# =========================================================================== #
# A-2  HTTP 客户端支持上下文管理器
# =========================================================================== #


class TestHttpClientContextManager(unittest.TestCase):
    """`CninfoClient` / `SinaClient` 必须能用在 `with` 语句里。"""

    def test_cninfo_supports_context_manager(self):
        with CninfoClient() as client:
            self.assertIsInstance(client, CninfoClient)

    def test_sina_supports_context_manager(self):
        with SinaClient() as client:
            self.assertIsInstance(client, SinaClient)

    def test_context_manager_does_not_swallow_exceptions(self):
        with self.assertRaises(RuntimeError):
            with CninfoClient():
                raise RuntimeError("boom")


# =========================================================================== #
# A-3 / A-4  ex 示例不再崩溃
# =========================================================================== #


class _FakeExClient:
    """最小可用的 EX 客户端替身。"""

    def __init__(self, quote, recorder=None):
        self._quote = quote
        self._recorder = recorder if recorder is not None else []

    def __enter__(self):
        return self

    def __exit__(self, *exc_info):
        return None

    def get_instrument_quote(self, market, code):
        return self._quote

    def get_instrument_quote_list(self, market, category, start=0, count=80):
        self._recorder.append((market, category, start, count))
        return [{"code": "00700", "name": "腾讯控股", "price": 400.0}]


class TestExExamples(unittest.TestCase):
    """examples/10_ex 下两个脚本的回归测试。"""

    def test_instrument_quote_example_handles_zero_pre_close(self):
        module = _load_example("10_ex/ex_instrument_quote.py")
        quote = SimpleNamespace(price=10.0, pre_close=0.0)
        fake = _FakeExClient(quote)
        with mock.patch(
            "easy_tdx.ex.ExTdxClient.from_best_host", return_value=fake
        ):
            # 之前会在 (price / pre_close) 处抛 ZeroDivisionError
            module.main()

    def test_instrument_quote_list_example_uses_supported_category(self):
        module = _load_example("10_ex/ex_instrument_quote_list.py")
        recorder: list = []
        fake = _FakeExClient(None, recorder)
        with mock.patch(
            "easy_tdx.ex.ExTdxClient.from_best_host", return_value=fake
        ):
            module.main()
        self.assertEqual(len(recorder), 1)
        market, category, _start, _count = recorder[0]
        self.assertEqual(market, 31)
        # category=0 会被服务器拒绝（只支持 2=港股 / 3=期货）
        self.assertIn(category, (2, 3))


if __name__ == "__main__":
    unittest.main()
