"""A 组兼容性测试：数据模型、顶层符号与模块路径。

覆盖：
* ``easy_tdx.models`` 的 14 个 dataclass 字段（名称/顺序/默认值）与原实现一致；
* ``from_dict`` 能把 ``*_from_bytes()`` 的字典转成模型对象；
* 顶层符号（``KNOWN_HOSTS`` / ``CALC_HOSTS`` / ``MAC_HOSTS`` / ``ping_mac_all`` /
  ``save_best_ex_host``）与模型类可直接 import；
* 模块路径兼容层（``easy_tdx.config`` / ``easy_tdx.transport.sync`` /
  ``easy_tdx.ex.mac_client``）。
"""

import dataclasses
import importlib
import inspect
import unittest
from pathlib import Path

from easy_tdx import (
    CALC_HOSTS,
    KNOWN_HOSTS,
    MAC_HOSTS,
    CompanyInfoCategory,
    FinanceInfo,
    FundFlow,
    HistoricalFundFlow,
    Market,
    MarketStat,
    MinuteBar,
    SecurityBar,
    SecurityInfo,
    SecurityQuote,
    TdxBlock,
    TransactionRecord,
    XdxrRecord,
    from_dataframe,
    ping_mac_all,
    save_best_ex_host,
)

FIXTURES = Path(__file__).resolve().parents[2] / "tests" / "fixtures"
SH = 1
DAY = 4


def fixture(name: str) -> bytes:
    return bytes.fromhex((FIXTURES / f"{name}.hex").read_text().strip())


def field_names(cls) -> list[str]:
    return [f.name for f in dataclasses.fields(cls)]


class ModelSchemaTest(unittest.TestCase):
    """模型字段与 `easy_tdx` 原实现保持一致。"""

    def test_security_bar_fields(self):
        self.assertEqual(
            field_names(SecurityBar),
            [
                "open",
                "close",
                "high",
                "low",
                "vol",
                "amount",
                "year",
                "month",
                "day",
                "hour",
                "minute",
                "_raw",
            ],
        )
        self.assertEqual(dataclasses.fields(SecurityBar)[-1].default, b"")

    def test_security_quote_fields(self):
        names = field_names(SecurityQuote)
        self.assertEqual(names[:12], [
            "market",
            "code",
            "price",
            "pre_close",
            "open",
            "high",
            "low",
            "vol",
            "cur_vol",
            "amount",
            "s_vol",
            "b_vol",
        ])
        self.assertIn("limit_up", names)
        self.assertIn("server_time", names)
        self.assertIn("open_amount", names)
        self.assertIn("_raw", names)
        # 带默认值的字段必须在无默认字段之后
        defaults = [f.name for f in dataclasses.fields(SecurityQuote) if f.default is not dataclasses.MISSING]
        self.assertEqual(defaults[0], "decimal_point")

    def test_security_info_fields(self):
        self.assertEqual(
            field_names(SecurityInfo),
            [
                "market",
                "code",
                "name",
                "volunit",
                "decimal_point",
                "pre_close",
                "industry_tdx",
                "industry_sw",
                "_raw",
            ],
        )

    def test_finance_fields(self):
        self.assertEqual(
            field_names(FinanceInfo)[:4],
            ["market", "code", "liutong_guben", "zong_guben"],
        )
        self.assertIn("reserve2", field_names(FinanceInfo))
        self.assertEqual(
            field_names(XdxrRecord)[:7],
            ["market", "code", "year", "month", "day", "category", "name"],
        )
        self.assertEqual(
            field_names(CompanyInfoCategory),
            ["name", "filename", "start", "length"],
        )

    def test_stats_fields(self):
        self.assertEqual(
            field_names(MarketStat),
            [
                "up_count",
                "down_count",
                "neutral_count",
                "suspended_count",
                "total_count",
                "total_amount",
                "total_volume",
                "total_market_cap",
                "limit_up_count",
                "limit_down_count",
            ],
        )
        self.assertEqual(
            field_names(FundFlow),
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
        self.assertEqual(
            field_names(HistoricalFundFlow)[:3],
            ["year", "month", "day"],
        )

    def test_timeseries_fields(self):
        self.assertEqual(field_names(MinuteBar), ["price", "vol", "_unknown_1", "_raw"])
        self.assertEqual(
            field_names(TransactionRecord),
            ["hour", "minute", "price", "vol", "buyorsell", "unknown_last", "_raw"],
        )

    def test_block_model(self):
        self.assertEqual(
            field_names(TdxBlock),
            ["name", "category", "count", "codes"],
        )

    def test_properties(self):
        flow = FundFlow(
            super_in=100.0,
            large_in=50.0,
            medium_in=10.0,
            small_in=1.0,
            super_out=40.0,
            large_out=20.0,
            medium_out=5.0,
            small_out=0.0,
        )
        self.assertAlmostEqual(flow.main_net_inflow, 90.0)
        self.assertAlmostEqual(flow.total_net_inflow, 96.0)

        hist = HistoricalFundFlow(
            year=2026,
            month=1,
            day=2,
            super_in=1.0,
            super_out=2.0,
            large_in=3.0,
            large_out=4.0,
            medium_in=5.0,
            medium_out=6.0,
            small_in=7.0,
            small_out=8.0,
        )
        self.assertAlmostEqual(hist.main_net_inflow, -2.0)

    def test_datetime_str(self):
        bar = SecurityBar(
            open=1.0,
            close=2.0,
            high=3.0,
            low=0.5,
            vol=10.0,
            amount=20.0,
            year=2026,
            month=3,
            day=4,
            hour=9,
            minute=30,
        )
        self.assertEqual(bar.datetime_str, "2026-03-04 09:30")


class ModelConversionTest(unittest.TestCase):
    """`*_from_bytes(as_models=True)` 与 `from_dict` 的行为。"""

    def test_bars_as_models(self):
        from easy_tdx import bars_from_bytes

        rows = bars_from_bytes(fixture("security_bars"), DAY)
        models = bars_from_bytes(fixture("security_bars"), DAY, as_models=True)
        self.assertEqual(len(models), len(rows))
        self.assertTrue(all(isinstance(m, SecurityBar) for m in models))
        self.assertEqual(models[0].open, rows[0]["open"])
        self.assertEqual(models[0].datetime_str, rows[0]["datetime_str"])

    def test_quotes_as_models(self):
        from easy_tdx import quotes_from_bytes

        rows = quotes_from_bytes(fixture("security_quotes"))
        models = quotes_from_bytes(fixture("security_quotes"), as_models=True)
        self.assertTrue(all(isinstance(m, SecurityQuote) for m in models))
        self.assertIsInstance(models[0].market, Market)
        self.assertEqual(models[0].market, Market(rows[0]["market"]))
        self.assertEqual(models[0].code, rows[0]["code"])

    def test_security_list_as_models(self):
        from easy_tdx import security_list_from_bytes

        models = security_list_from_bytes(fixture("security_list"), SH, as_models=True)
        self.assertTrue(all(isinstance(m, SecurityInfo) for m in models))
        self.assertIsInstance(models[0].market, Market)

    def test_minute_and_transaction_as_models(self):
        from easy_tdx import (
            history_transaction_data_from_bytes,
            minute_time_from_bytes,
            transaction_data_from_bytes,
        )

        minutes = minute_time_from_bytes(fixture("minute_time"), as_models=True)
        self.assertTrue(all(isinstance(m, MinuteBar) for m in minutes))

        deals = transaction_data_from_bytes(fixture("transaction"), as_models=True)
        self.assertTrue(all(isinstance(t, TransactionRecord) for t in deals))

        history = history_transaction_data_from_bytes(
            fixture("history_transaction"), as_models=True
        )
        self.assertTrue(all(isinstance(t, TransactionRecord) for t in history))

    def test_xdxr_and_finance_as_models(self):
        from easy_tdx import finance_info_from_bytes, xdxr_info_from_bytes

        records = xdxr_info_from_bytes(fixture("xdxr_info"), as_models=True)
        self.assertTrue(all(isinstance(r, XdxrRecord) for r in records))

        info = finance_info_from_bytes(fixture("finance_info"), as_models=True)
        self.assertIsInstance(info, FinanceInfo)
        self.assertIsInstance(info.market, Market)

    def test_company_category_as_models(self):
        from easy_tdx import company_info_category_from_bytes

        rows = company_info_category_from_bytes(fixture("company_info_category"))
        models = company_info_category_from_bytes(
            fixture("company_info_category"), as_models=True
        )
        self.assertTrue(all(isinstance(m, CompanyInfoCategory) for m in models))
        self.assertEqual(models[0].filename, rows[0]["filename"])

    def test_from_dataframe(self):
        import pandas as pd

        df = pd.DataFrame(
            [
                {
                    "name": "行业A",
                    "category": 1,
                    "count": 2,
                    "codes": ["600000", "000001"],
                }
            ]
        )
        blocks = from_dataframe(df, TdxBlock)
        self.assertEqual(len(blocks), 1)
        self.assertEqual(blocks[0].name, "行业A")
        self.assertEqual(blocks[0].codes, ["600000", "000001"])
        self.assertEqual(from_dataframe(pd.DataFrame(), TdxBlock), [])


class TopLevelSymbolTest(unittest.TestCase):
    """顶层符号与模块路径兼容。"""

    def test_host_constants(self):
        self.assertIsInstance(KNOWN_HOSTS, list)
        self.assertTrue(KNOWN_HOSTS)
        self.assertTrue(all(isinstance(h, str) for h in KNOWN_HOSTS))
        self.assertIsInstance(CALC_HOSTS, list)
        self.assertIsInstance(MAC_HOSTS, list)
        self.assertTrue(MAC_HOSTS)

    def test_ping_mac_all_is_callable(self):
        self.assertTrue(callable(ping_mac_all))
        params = list(inspect.signature(ping_mac_all).parameters)
        self.assertEqual(params, ["hosts", "port", "timeout"])

    def test_save_best_ex_host_is_callable(self):
        self.assertTrue(callable(save_best_ex_host))

    def test_config_module(self):
        mod = importlib.import_module("easy_tdx.config")
        for name in (
            "get_best_host",
            "get_known_hosts",
            "get_calc_hosts",
            "get_mac_hosts",
            "get_ex_hosts",
            "get_mac_ex_hosts",
            "get_best_ex_host",
            "get_best_mac_ex_host",
            "get_port",
            "get_timeout",
            "save_best_host",
            "save_best_ex_host",
            "save_best_mac_ex_host",
        ):
            self.assertTrue(hasattr(mod, name), name)

    def test_transport_sync_module(self):
        mod = importlib.import_module("easy_tdx.transport.sync")
        self.assertEqual(mod.HEADER_SIZE, 16)
        self.assertEqual(len(mod.SETUP_COMMANDS), 2)
        self.assertTrue(all(isinstance(c, bytes) for c in mod.SETUP_COMMANDS))
        self.assertEqual(mod.SETUP_COMMANDS[0].hex(), "0c0218930001030003000d0001")
        self.assertEqual(mod.SETUP_COMMANDS[1].hex(), "0c0218940001030003000d0002")
        self.assertTrue(callable(mod.ping_all))
        self.assertTrue(callable(mod.ping_host))
        self.assertTrue(callable(mod.ping_mac_all))

    def test_ex_mac_client_module(self):
        mod = importlib.import_module("easy_tdx.ex.mac_client")
        from easy_tdx.ex import MacExClient

        self.assertIs(mod.MacExClient, MacExClient)

    def test_client_connect_method(self):
        from easy_tdx import TdxClient

        self.assertTrue(hasattr(TdxClient, "connect"))
        self.assertTrue(callable(TdxClient.connect))


if __name__ == "__main__":
    unittest.main()
