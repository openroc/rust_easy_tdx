"""深度 code review 中 P1 / P2 项的回归测试。

覆盖的问题：

* P1-13 MAC 字段位 >= 128 无法由 16 字节位图表达，必须在选字段时报错；
* P1-19 ``normalize_fields`` 支持字符串预设名；
* P1-28 ``client.py`` 不再重复实现 ``config.py`` 的配置函数；
* P1-30 MAC 前复权本地重算不再触发全节点测速；
* P1-31 XDXR 缓存有上限，不会无限增长；
* P1-35 IO 错误同时是 ``TdxError`` 与 ``OSError``；
* P2 分时时间戳超过 240 根时不再崩溃。
"""

from __future__ import annotations

import unittest
from typing import Any
from unittest import mock

from easy_tdx import _core
from easy_tdx import client as client_mod
from easy_tdx import config as config_mod
from easy_tdx.exceptions import TdxError, TdxIOError
from easy_tdx.mac import client as mac_client
from easy_tdx.mac import enums as mac_enums


# =========================================================================== #
# P1-13 MAC 字段位图
# =========================================================================== #


class TestMacFieldBits(unittest.TestCase):
    """位图只有 16 字节，位号 >= 128 的字段必须提前报错。"""

    @staticmethod
    def _client():
        # strict_host + 不可达地址：连接会立刻失败，测试不触网。
        return mac_client.MacClient(
            host="127.0.0.1", port=1, timeout=0.5, strict_host=True
        )

    def test_bit_above_127_is_rejected(self):
        client = self._client()
        with self.assertRaises(ValueError):
            client._inner.symbol_quotes([(1, "600000")], [136])

    def test_bit_127_is_not_rejected_as_value_error(self):
        # 127 是位图能表达的最大位号，构造命令不应报 ValueError。
        client = self._client()
        with self.assertRaises(Exception) as ctx:
            client._inner.symbol_quotes([(1, "600000")], [127])
        self.assertNotIsInstance(ctx.exception, ValueError)

    def test_preset_with_high_bits_is_rejected(self):
        # BOARD_STATS 含位 136，参考实现同样会报 OverflowError。
        bits = _core.mac_preset_field_bits("BOARD_STATS")
        self.assertTrue(any(b > 127 for b in bits))
        client = self._client()
        with self.assertRaises(ValueError):
            client._inner.symbol_quotes([(1, "600000")], list(bits))


# =========================================================================== #
# P1-19 字符串预设
# =========================================================================== #


class TestNormalizeFieldsString(unittest.TestCase):
    def test_preset_name_is_accepted(self):
        selection = mac_enums.normalize_fields("basic")
        self.assertEqual(
            selection.bits(),
            sorted({b.value for b in mac_enums.PresetField.BASIC.value}),
        )

    def test_field_bit_name_is_accepted(self):
        selection = mac_enums.normalize_fields("close")
        self.assertEqual(selection.bits(), [mac_enums.FieldBit.CLOSE.value])

    def test_unknown_name_raises_value_error(self):
        with self.assertRaises(ValueError):
            mac_enums.normalize_fields("no_such_preset")


# =========================================================================== #
# P1-28 配置函数去重
# =========================================================================== #


class TestConfigDelegation(unittest.TestCase):
    def test_client_reexports_config_functions(self):
        self.assertIs(client_mod.get_best_host, config_mod.get_best_host)
        self.assertIs(client_mod.get_known_hosts, config_mod.get_known_hosts)
        self.assertIs(client_mod.get_port, config_mod.get_port)
        self.assertIs(client_mod.get_timeout, config_mod.get_timeout)
        self.assertIs(client_mod.save_best_host, config_mod.save_best_host)

    def test_ping_all_delegates_to_core(self):
        with mock.patch.object(_core, "ping_all", return_value=[]) as ping:
            client_mod.ping_all(["1.2.3.4"], 7709, 1.0)
        ping.assert_called_once_with(["1.2.3.4"], 7709, 1.0)


# =========================================================================== #
# P1-30 / P1-31 MAC 前复权与 XDXR 缓存
# =========================================================================== #


class _FakeTdxClient:
    """记录连接参数与调用次数的 TdxClient 替身。"""

    instances: list["_FakeTdxClient"] = []

    def __init__(self, host=None, **kwargs: Any) -> None:
        self.host = host
        self.kwargs = kwargs
        self.calls = 0
        _FakeTdxClient.instances.append(self)

    def __enter__(self):
        return self

    def __exit__(self, *exc_info):
        return None

    def get_xdxr_info(self, market, code):
        self.calls += 1
        import pandas as pd

        return pd.DataFrame([{"date": pd.Timestamp("2024-01-01"), "fenhong": 1.0}])


class TestMacQfqXdXr(unittest.TestCase):
    def setUp(self):
        _FakeTdxClient.instances.clear()
        import easy_tdx.client as client_pkg

        self._orig = client_pkg.TdxClient
        client_pkg.TdxClient = _FakeTdxClient
        self.addCleanup(setattr, client_pkg, "TdxClient", self._orig)

    def test_qfq_recompute_does_not_ping_all_hosts(self):
        with mock.patch.object(_core, "ping_all", side_effect=AssertionError("不应测速")):
            client = mac_client.MacClient()
            df = client._fetch_xdxr_records(1, "600000")
        self.assertIsNotNone(df)
        self.assertEqual(len(_FakeTdxClient.instances), 1)
        # 必须是**标准协议**节点（MAC 节点不响应 XDXR），
        # 且不需要全节点测速。
        self.assertIn(_FakeTdxClient.instances[0].host, _core.get_known_hosts())

    def test_xdxr_cache_is_bounded(self):
        client = mac_client.MacClient()
        limit = mac_client._XDXR_CACHE_MAX_ENTRIES
        for i in range(limit + 5):
            client._fetch_xdxr_records(1, f"6000{i:02d}")
        self.assertLessEqual(len(client._xdxr_cache), limit)


# =========================================================================== #
# P1-35 IO 异常类型
# =========================================================================== #


class TestIoErrorType(unittest.TestCase):
    def test_io_error_is_tdx_error_and_os_error(self):
        self.assertTrue(issubclass(TdxIOError, TdxError))
        self.assertTrue(issubclass(TdxIOError, OSError))

    def test_config_write_error_is_io_error(self):
        import os
        import tempfile
        from pathlib import Path

        with tempfile.TemporaryDirectory() as tmp:
            blocker = Path(tmp) / "not-a-dir"
            blocker.write_text("x", encoding="utf-8")
            old = os.environ.get("EASY_TDX_CONFIG_DIR")
            os.environ["EASY_TDX_CONFIG_DIR"] = str(blocker)
            try:
                with self.assertRaises(TdxIOError):
                    _core.save_best_host("1.2.3.4")
            finally:
                if old is None:
                    os.environ.pop("EASY_TDX_CONFIG_DIR", None)
                else:
                    os.environ["EASY_TDX_CONFIG_DIR"] = old


# =========================================================================== #
# P2 分时时间戳
# =========================================================================== #


class TestMinuteOffsets(unittest.TestCase):
    def test_240_rows_cover_one_trading_day(self):
        from easy_tdx import _df

        offsets = _df.minute_offsets(240)
        self.assertEqual(len(offsets), 240)
        self.assertEqual(offsets[0], 9 * 60 + 30)
        self.assertEqual(offsets[119], 11 * 60 + 29)
        self.assertEqual(offsets[120], 13 * 60)
        self.assertEqual(offsets[239], 14 * 60 + 59)

    def test_more_than_240_rows_does_not_crash(self):
        import pandas as pd

        from easy_tdx import _df

        records = [{"price": 1.0, "vol": 1} for _ in range(250)]
        df = _df.minute_df(records, 20240102)
        self.assertEqual(len(df), 250)
        self.assertEqual(df["datetime"].iloc[0], pd.Timestamp("2024-01-02 09:30"))
        self.assertEqual(df["datetime"].iloc[239], pd.Timestamp("2024-01-02 14:59"))


if __name__ == "__main__":  # pragma: no cover
    unittest.main()
