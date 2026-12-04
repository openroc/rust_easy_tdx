"""F 批回归测试（Python 层打磨）。

覆盖本批修复的行为：

1. ``from_dataframe`` 能还原本库自己产出的除权除息 / 逐笔成交 DataFrame；
2. ``normalize_row`` 正确解析整数型（YYYYMMDD）日期列；
3. 异常类的 ``__module__`` 与参考实现一致，且可 pickle；
4. 缓存目录随环境变量变化，且与 Rust 侧的配置目录策略一致；
5. ex（扩展行情）字段选择支持 ``DEBUG`` 预设与单个字段名；
6. MAC 协议非法日期在发包前 fail-fast（``ValueError``）；
7. 港股逐笔成交保留内容完全相同的两笔**真实**成交。
"""

from __future__ import annotations

import os
import pickle
import tempfile
import unittest
from unittest import mock

from easy_tdx import _cache, _core, _df
from easy_tdx.exceptions import (
    TdxCommandError,
    TdxConnectionError,
    TdxDecodeError,
    TdxError,
    TdxFileNotFoundError,
    TdxIOError,
    TdxOfflineError,
)
from easy_tdx.models import (
    TransactionRecord,
    XdxrRecord,
    from_dataframe,
)
from easy_tdx.models._row import normalize_row


class ModelRoundTripTest(unittest.TestCase):
    """``from_dataframe`` 与本库 DataFrame 的往返一致性。"""

    def test_xdxr_record_round_trips_own_dataframe(self):
        df = _df.xdxr_df(
            [
                {
                    "market": 1,
                    "code": "600000",
                    "year": 2024,
                    "month": 5,
                    "day": 10,
                    "category": 1,
                    "name": "分红",
                    "fenhong": 1.0,
                }
            ]
        )
        records = from_dataframe(df, XdxrRecord)
        self.assertEqual(len(records), 1)
        rec = records[0]
        self.assertEqual(rec.code, "600000")
        self.assertEqual((rec.year, rec.month, rec.day), (2024, 5, 10))
        self.assertEqual(rec.category, 1)
        self.assertEqual(rec.fenhong, 1.0)

    def test_transaction_record_round_trips_own_dataframe(self):
        df = _df.transaction_df(
            [
                {
                    "date": 20240510,
                    "hour": 9,
                    "minute": 31,
                    "price": 10.5,
                    "vol": 200,
                    "buyorsell": 0,
                    "unknown_last": 0,
                }
            ]
        )
        records = from_dataframe(df, TransactionRecord)
        self.assertEqual(len(records), 1)
        rec = records[0]
        self.assertEqual((rec.hour, rec.minute), (9, 31))
        self.assertEqual(rec.price, 10.5)
        self.assertEqual(rec.vol, 200)


class NormalizeRowTest(unittest.TestCase):
    def test_integer_date_is_parsed_as_ymd(self):
        # pd.Timestamp(20240510) 会当成纳秒时间戳（1970-01-01），必须显式拆分。
        out = normalize_row({"date": 20240510})
        self.assertEqual((out["year"], out["month"], out["day"]), (2024, 5, 10))

    def test_float_date_is_parsed_as_ymd(self):
        out = normalize_row({"date": 20240510.0})
        self.assertEqual((out["year"], out["month"], out["day"]), (2024, 5, 10))

    def test_out_of_range_integer_is_ignored(self):
        out = normalize_row({"date": 2024})
        self.assertNotIn("year", out)

    def test_datetime_column_keeps_time_parts(self):
        out = normalize_row({"datetime": "2024-05-10 09:31:00"})
        self.assertEqual((out["year"], out["month"], out["day"]), (2024, 5, 10))
        self.assertEqual((out["hour"], out["minute"]), (9, 31))


class ExceptionModuleTest(unittest.TestCase):
    _EXCEPTIONS = (
        TdxError,
        TdxConnectionError,
        TdxDecodeError,
        TdxCommandError,
        TdxFileNotFoundError,
        TdxOfflineError,
        TdxIOError,
    )

    def test_module_matches_reference(self):
        for exc in self._EXCEPTIONS:
            with self.subTest(exc=exc.__name__):
                self.assertEqual(exc.__module__, "easy_tdx.exceptions")

    def test_exceptions_are_picklable(self):
        for exc in self._EXCEPTIONS:
            with self.subTest(exc=exc.__name__):
                restored = pickle.loads(pickle.dumps(exc("boom")))
                self.assertIs(type(restored), exc)
                self.assertEqual(str(restored), "boom")

    def test_hierarchy_is_preserved(self):
        self.assertTrue(issubclass(TdxConnectionError, TdxError))
        self.assertTrue(issubclass(TdxDecodeError, TdxError))
        self.assertTrue(issubclass(TdxCommandError, TdxError))
        self.assertTrue(issubclass(TdxIOError, OSError))


class CacheDirTest(unittest.TestCase):
    def test_cache_dir_follows_config_dir_env(self):
        with mock.patch.dict(os.environ, {"EASY_TDX_CONFIG_DIR": os.path.join("x", "cfg")}):
            self.assertEqual(str(_cache.CACHE_DIR), os.path.join("x", "cfg", "cache"))
            self.assertEqual(str(_cache._cache_dir()), os.path.join("x", "cfg", "cache"))

    def test_cache_dir_falls_back_to_temp_without_home(self):
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("EASY_TDX_CONFIG_DIR", "HOME", "USERPROFILE")
        }
        with mock.patch.dict(os.environ, env, clear=True):
            expected = os.path.join(tempfile.gettempdir(), ".easy_tdx", "cache")
            self.assertEqual(str(_cache.CACHE_DIR), expected)
            self.assertEqual(str(_cache._cache_dir()), expected)

    def test_cache_dir_uses_home_by_default(self):
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("EASY_TDX_CONFIG_DIR",)
        }
        with mock.patch.dict(os.environ, env, clear=True):
            home = os.environ.get("HOME") or os.environ.get("USERPROFILE")
            if not home:
                self.skipTest("环境里没有 HOME / USERPROFILE")
            self.assertEqual(
                str(_cache.CACHE_DIR), os.path.join(home, ".easy_tdx", "cache")
            )


class ExFieldSelectionTest(unittest.TestCase):
    def test_debug_preset_uses_sentinel(self):
        from easy_tdx.ex.client import _resolve_field_bits

        self.assertEqual(_resolve_field_bits("DEBUG"), [0xFFFFFFFF])

    def test_debug_preset_object_uses_sentinel(self):
        from easy_tdx.ex.client import _resolve_field_bits
        from easy_tdx.mac import PresetField

        self.assertEqual(_resolve_field_bits(PresetField.DEBUG), [0xFFFFFFFF])

    def test_single_field_name_is_supported(self):
        from easy_tdx.ex.client import _resolve_field_bits

        self.assertEqual(_resolve_field_bits("OPEN"), [1])

    def test_unknown_preset_name_raises(self):
        from easy_tdx.ex.client import _resolve_field_bits

        with self.assertRaises(ValueError):
            _resolve_field_bits("NOT_A_PRESET")


class StandardPoolHostTest(unittest.TestCase):
    """XDXR 等标准协议请求必须连标准节点池。"""

    def test_mac_host_is_not_used_for_standard_requests(self):
        from easy_tdx.mac.client import _standard_pool_host

        mac_host = "121.36.248.138"
        with mock.patch.object(_core, "get_best_host", return_value=mac_host):
            with mock.patch.object(_core, "get_known_hosts", return_value=["10.0.0.1", "10.0.0.2"]):
                self.assertEqual(_standard_pool_host(), "10.0.0.1")

    def test_standard_best_host_is_kept(self):
        from easy_tdx.mac.client import _standard_pool_host

        with mock.patch.object(_core, "get_best_host", return_value="10.0.0.2"):
            with mock.patch.object(_core, "get_known_hosts", return_value=["10.0.0.1", "10.0.0.2"]):
                self.assertEqual(_standard_pool_host(), "10.0.0.2")


class MacDateValidationTest(unittest.TestCase):
    """MAC 协议日期非法时应在发包前 fail-fast（与参考实现的 ValueError 一致）。"""

    def _client(self):
        from easy_tdx.mac import MacClient

        # 构造不连接；日期校验发生在发包之前，因此不会触网。
        return MacClient("127.0.0.1", 7709, 0.5)

    def test_invalid_calendar_date_raises_value_error(self):
        client = self._client()
        with self.assertRaises(ValueError):
            client.get_tick_chart(0, "600000", 20230230)

    def test_zero_date_raises_value_error(self):
        client = self._client()
        with self.assertRaises(ValueError):
            client.get_transactions(0, "600000", count=1, date=0)

    def test_invalid_month_raises_value_error(self):
        client = self._client()
        with self.assertRaises(ValueError):
            client.get_tick_charts(0, "600000", 20241301)


class HkTransactionDedupTest(unittest.TestCase):
    """港股逐笔：真实重复成交要保留，服务器重复返回同一页要停止翻页。"""

    class _FakeClient:
        def __init__(self, batches):
            self.batches = list(batches)
            self.calls = 0

        def get_transaction_data(self, market, code, start, count):
            self.calls += 1
            if not self.batches:
                return []
            return self.batches.pop(0)

    @staticmethod
    def _record(second=0, price=431400, volume=100):
        return {
            "hour": 9,
            "minute": 30,
            "second": second,
            "price": price,
            "volume": volume,
            "zengcang": 0,
            "nature": 1,
        }

    def test_identical_records_are_kept(self):
        from easy_tdx.ex import _hk_transaction as hk

        # 同一秒、同一价格、同一成交量的两笔真实成交。
        page = [self._record(second=1), self._record(second=1)]
        client = self._FakeClient([page])
        with mock.patch.object(hk, "_HK_TRANSACTION_PAGE_SIZE", 2):
            result = hk.fetch_hk_transactions(client, 31, "00700", None, 0, 2)
        self.assertEqual(len(result), 2)

    def test_repeated_page_stops_pagination(self):
        from easy_tdx.ex import _hk_transaction as hk

        page = [self._record(second=1), self._record(second=2)]
        client = self._FakeClient([page, list(page)])
        with mock.patch.object(hk, "_HK_TRANSACTION_PAGE_SIZE", 2):
            result = hk.fetch_hk_transactions(client, 31, "00700", None, 0, 4)
        self.assertEqual(len(result), 2)
        self.assertEqual(client.calls, 2)


if __name__ == "__main__":
    unittest.main()
