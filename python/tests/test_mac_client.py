"""MAC 协议客户端的离线单元测试。

所有测试**不联网**：要么直接调用 Rust 层暴露的 ``parse_mac_*`` 离线解析函数，
要么用桩客户端替换 ``easy_tdx._core.MacClient``，验证 Python 层的
DataFrame 列名/列序与参考实现一致。
"""

from __future__ import annotations

import json
import struct
import unittest
from datetime import date, datetime, time
from typing import Any

import pandas as pd

from easy_tdx import _core
from easy_tdx.mac import adjust as mac_adjust
from easy_tdx.mac import client as mac_client
from easy_tdx.mac import enums as mac_enums
from easy_tdx.mac.client import MacClient, _convert_board_code

# =========================================================================== #
# 二进制构造辅助
# =========================================================================== #


def u16(v: int) -> bytes:
    return struct.pack("<H", v)


def u32(v: int) -> bytes:
    return struct.pack("<I", v)


def i32(v: int) -> bytes:
    return struct.pack("<i", v)


def f32(v: float) -> bytes:
    return struct.pack("<f", v)


def pad(data: bytes, n: int) -> bytes:
    """右侧补 NUL 到固定长度。"""
    return data[:n] + b"\x00" * max(0, n - len(data))


def gbk(text: str) -> bytes:
    return text.encode("gbk")


def bitmap(*bits: int, size: int = 20) -> bytes:
    """构造字段位图（位号升序）。"""
    ba = bytearray(size)
    for bit in bits:
        ba[bit // 8] |= 1 << (bit % 8)
    return bytes(ba)


# =========================================================================== #
# 合成响应体
# =========================================================================== #


def symbol_quotes_body() -> bytes:
    """symbol_quotes 响应体：位图(pre_close/close/vol) + 1 行。"""
    body = bytearray(bitmap(0, 4, 5))
    body += u32(1)  # total
    body += u16(1)  # row_count
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += pad(gbk("浦发银行"), 44)
    body += f32(10.5)  # pre_close
    body += f32(10.75)  # close
    body += u32(123456)  # vol
    return bytes(body)


def board_members_quotes_body() -> bytes:
    """board_members_quotes 响应体。"""
    body = bytearray(bitmap(0, 4, 5))
    body += u32(1)  # total
    body += u16(1)  # row_count
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += pad(gbk("浦发银行"), 44)
    body += f32(10.5)
    body += f32(10.75)
    body += u32(123456)
    return bytes(body)


def symbol_bar_body() -> bytes:
    """symbol_bar 响应体：头 33 字节 + 2 根日线 bar。"""
    body = bytearray()
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += u16(4)  # category
    body += b"\x01"  # flag
    body += u16(2)  # count
    body += u32(0)  # start
    for ymd, close in ((20240102, 10.0), (20240103, 10.5)):
        body += u32(ymd)
        body += u32(0)
        body += f32(close - 0.5)  # open
        body += f32(close + 0.5)  # high
        body += f32(close - 1.0)  # low
        body += f32(close)
        body += f32(1000.0)  # amount
        body += f32(2000.0)  # vol
        body += f32(3000.0)  # float_shares
    return bytes(body)


def board_list_body() -> bytes:
    """board_list 响应体：count_all = 2 * 实际条数，记录长 160 字节。"""
    body = bytearray(u16(2))
    body += b"\x00" * 2  # 记录区起始偏移为 4
    record = bytearray()
    record += u16(1)  # market
    record += pad(b"881001", 6)  # code
    record += b"\x00" * 16
    record += pad(gbk("银行"), 44)  # name
    record += f32(100.5)  # price
    record += f32(1.25)  # rise_speed
    record += f32(99.25)  # pre_close
    record += u16(1)  # symbol_market
    record += pad(b"600000", 6)  # symbol_code
    record += b"\x00" * 16
    record += pad(gbk("浦发银行"), 44)  # symbol_name
    record += f32(10.75)  # symbol_price
    record += f32(0.5)  # symbol_rise_speed
    record += f32(10.25)  # symbol_pre_close
    assert len(record) == 160, len(record)
    body += record
    return bytes(body)


def server_info_body() -> bytes:
    """server_info 响应体。"""
    body = bytearray()
    body += u16(1)  # count
    body += b"\x00" * 8  # flags
    body += b"-1\x00"  # tag（3 字节）
    body += b"\x00" * 9  # reserved
    body += u32(20240102)  # today
    body += u32(0)  # ts1
    body += u16(570) + u16(690)  # session1 #1: 9:30-11:30
    body += u16(780) + u16(900)  # session1 #2: 13:00-15:00
    body += u16(0) + u16(0)
    body += u16(0) + u16(0)
    body += u16(570) + u16(690)  # session2 #1
    body += u16(780) + u16(900)  # session2 #2
    body += u16(0) + u16(0)
    body += u16(0) + u16(0)
    body += b"\x00"  # flag byte
    body += u32(20240101)  # last_trading_day
    body += u32(0)  # ts2
    body += u32(11)  # market_param_1
    body += u32(22)  # market_param_2
    body += b"\x00" * 8  # 补齐到 87 字节（解析要求的最短长度）
    return bytes(body)


def symbol_auction_body() -> bytes:
    """symbol_auction 响应体。"""
    body = bytearray()
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += u32(1)  # count
    body += b"\x00" * 8  # padding
    body += u32(9 * 3600 + 25 * 60)  # time_sec
    body += f32(10.6)  # price
    body += u32(1000)  # matched
    body += i32(-20)  # unmatched
    return bytes(body)


def symbol_belong_board_body() -> bytes:
    """symbol_belong_board 响应体（27 字节头 + JSON）。"""
    payload = json.dumps([[0, 1, "881001", "BANK", 10.5, 10.0, 0, 0, 0]])
    return b"\x00" * 27 + payload.encode("gbk")


def symbol_capital_flow_body() -> bytes:
    """symbol_capital_flow 响应体（27 字节头 + JSON）。"""
    payload = json.dumps([[1.0, 2.0, 3.0, 4.0], [10.0, 20.0, 30.0, 40.0, 50.0, 60.0]])
    return b"\x00" * 27 + payload.encode("gbk")


def symbol_info_body() -> bytes:
    """symbol_info 响应体。"""
    body = bytearray(b"\x00" * 8)
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += pad(gbk("浦发银行"), 44)
    body += b"\x00" * 20  # padding -> 96
    body += u32(20240102)  # date
    body += u32(150000)  # time (15:00:00)
    body += u32(1234)  # activity
    body += f32(10.25)  # pre_close
    body += f32(10.3)  # open
    body += f32(10.9)  # high
    body += f32(10.2)  # low
    body += f32(10.75)  # close
    body += f32(0.5)  # momentum
    body += u32(88888)  # vol
    body += f32(999999.0)  # amount
    body += u32(40000)  # inside_volume
    body += u32(48888)  # outside_volume
    body += b"\x00" * 38  # 148..186：decimal/a/b/c/vr
    body += f32(0.02)  # turnover
    body += f32(10.5)  # avg
    return bytes(body)


def symbol_tick_chart_body() -> bytes:
    """symbol_tick_chart 响应体：头 35 字节 + 2 个 tick + 尾部。"""
    body = bytearray()
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += u32(20240102)  # query_date
    body += b"\x00"  # reserved
    body += f32(10.25)  # ref_price
    body += u16(2)  # count
    for minutes, price, avg, vol, momentum in (
        (570, 10.3, 10.3, 100, 0.5),
        (571, 10.4, 10.35, 200, 1.5),
    ):
        body += u16(minutes)
        body += f32(price)
        body += f32(avg)
        body += u32(vol)
        body += f32(momentum)
    # 尾部
    body += pad(gbk("浦发银行"), 44)
    body += b"\x00" * 20
    body += f32(10.25)  # pre_close
    body += f32(10.3)  # open
    body += f32(10.9)  # high
    body += f32(10.2)  # low
    body += f32(10.75)  # close
    body += b"\x00" * 4
    body += u32(88888)  # vol
    body += f32(999999.0)  # amount
    body += b"\x00" * 12
    body += f32(0.02)  # turnover
    body += f32(10.5)  # avg
    return bytes(body)


def symbol_transaction_body() -> bytes:
    """symbol_transaction 响应体：头 39 字节 + 1 笔成交。"""
    body = bytearray()
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += u32(20240102)  # query_date
    body += b"\x00"  # flag
    body += u16(1)  # count
    body += u32(0)  # start
    body += u32(1)  # total
    body += u32(9 * 3600 + 30 * 60 + 5)  # time_sec
    body += f32(10.75)
    body += u32(500)
    body += u32(3)
    body += u16(0)  # bs_flag
    return bytes(body)


def tick_charts_body() -> bytes:
    """tick_charts 响应体：头 71 字节 + 2 个 tick + 尾部。"""
    body = bytearray()
    body += u16(1)  # market
    body += pad(b"600000", 22)
    body += u32(20240102)  # date[0]
    body += u32(20240103)  # date[1]
    body += u32(0)  # date[2]
    body += u32(0)  # date[3]
    body += u32(0)  # date[4]
    body += f32(10.0)  # pre_close[0]
    body += f32(11.0)  # pre_close[1]
    body += f32(0.0) * 3
    body += u16(2)  # count
    body += b"\x00"  # send_last
    body += u16(1)  # page_size
    body += u16(2)  # total
    for minutes, price in ((570, 10.3), (571, 10.4)):
        body += u16(minutes)
        body += f32(price)
        body += f32(price)
        body += u16(100)  # vol
        body += u16(0)  # reserved
    body += pad(gbk("浦发银行"), 44)
    body += b"\x00" * 20
    body += f32(10.25)  # pre_close
    body += f32(10.3)  # open
    body += f32(10.9)  # high
    body += f32(10.2)  # low
    body += f32(10.75)  # close
    body += b"\x00" * 4
    body += u32(88888)  # vol
    body += f32(999999.0)  # amount
    body += b"\x00" * 12
    body += f32(0.02)  # turnover
    body += f32(10.5)  # avg
    body += b"\x00" * 4  # 尾部预留（保证 max_ticks 能容纳 2 根 tick）
    return bytes(body)


def unusual_body() -> bytes:
    """unusual 响应体：1 条记录 + 文本段（股票名称）。"""
    body = bytearray(u16(1))
    record = bytearray()
    record += u16(1)  # market
    record += pad(b"600000", 6)
    record += b"\x00"  # 8..9
    record += b"\x04"  # 9: unusual_type
    record += b"\x00"  # 10
    record += u16(7)  # 11..13: index
    record += b"\x00" * 2  # 13..15
    record += b"\x01"  # 15: v1
    record += f32(0.0123)  # 16..20: v2 -> "1.23%"
    record += f32(0.0)  # 20..24: v3
    record += u32(0)  # 24..28: v4
    record += b"\x00"  # 28..29
    record += b"\x0a"  # 29: hour
    record += u16(3000)  # 30..32: minute_sec -> 10:30:00
    body += record
    body += gbk("浦发银行")
    return bytes(body)


def chart_sampling_body() -> bytes:
    """chart_sampling 响应体：42 字节头 + 3 个价格。"""
    body = bytearray(b"\x00" * 40)
    body += u16(3)  # count
    body += f32(10.1)
    body += f32(10.2)
    body += f32(10.3)
    return bytes(body)


def goods_list_body() -> bytes:
    """goods_list 响应体：1 条 48 字节记录。"""
    body = bytearray(u16(1))
    record = bytearray()
    record += u16(42)  # category
    record += pad(b"RB2510", 23)  # name
    record += u16(7)  # u
    record += u32(9)  # index
    record += b"\x01"  # switch
    record += f32(1.5)  # v1
    record += f32(2.5)  # v2
    record += f32(3.5)  # v3
    record += u16(11)  # c1
    record += u16(12)  # c2
    body += record
    return bytes(body)


def file_list_body() -> bytes:
    """file_list 响应体。"""
    body = bytearray()
    body += u32(1024)  # offset
    body += u32(2048)  # size
    body += b"\x01"  # flag
    body += pad(b"deadbeef", 32)
    return bytes(body)


# =========================================================================== #
# 枚举 / 字段位图一致性
# =========================================================================== #


class TestEnumConsistency(unittest.TestCase):
    """Python 枚举取值必须与 Rust 侧完全一致。"""

    ENUM_CLASSES = {
        "Period": mac_enums.Period,
        "Adjust": mac_enums.Adjust,
        "BoardType": mac_enums.BoardType,
        "ExBoardType": mac_enums.ExBoardType,
        "Category": mac_enums.Category,
        "SortType": mac_enums.SortType,
        "SortOrder": mac_enums.SortOrder,
        "FilterType": mac_enums.FilterType,
        "ExMarket": mac_enums.ExMarket,
    }

    def test_enum_values_match_rust(self):
        rust = _core.mac_enum_values()
        self.assertEqual(set(rust), set(self.ENUM_CLASSES))
        for name, cls in self.ENUM_CLASSES.items():
            expected = {member.name: int(member) for member in cls}
            self.assertEqual(
                rust[name],
                expected,
                f"{name} 与 Rust 侧取值不一致",
            )

    def test_field_bits_match_rust(self):
        rust = {d["name"]: d for d in _core.mac_field_bits()}
        self.assertEqual(len(rust), 122)
        for bit in mac_enums.FieldBit:
            self.assertIn(bit.name, rust)
            row = rust[bit.name]
            self.assertEqual(row["bit"], bit.value)
            self.assertEqual(row["field_name"], bit.field_name)
            self.assertEqual(row["fmt"], bit.fmt)
            self.assertEqual(row["desc"], bit.desc)

    def test_preset_bits_match_rust(self):
        for preset in mac_enums.PresetField:
            rust_bits = sorted(_core.mac_preset_field_bits(preset.name))
            if preset is mac_enums.PresetField.DEBUG:
                self.assertEqual(rust_bits, [])
                continue
            py_bits = sorted({b.value for b in preset.value})
            self.assertEqual(rust_bits, py_bits, f"{preset.name} 位号不一致")

    def test_build_bitmap_matches_python(self):
        bits = [0, 4, 5]
        expected = bytearray(20)
        for bit in bits:
            expected[bit // 8] |= 1 << (bit % 8)
        self.assertEqual(_core.mac_build_bitmap(bits), bytes(expected))

    def test_debug_preset_is_all_ones(self):
        self.assertEqual(
            mac_enums.build_bitmap(mac_enums.PresetField.DEBUG),
            bytearray(b"\xff" * 20),
        )


# =========================================================================== #
# 离线解析
# =========================================================================== #


class TestOfflineParsers(unittest.TestCase):
    """``parse_mac_*`` 离线解析函数。"""

    def test_parse_symbol_quotes(self):
        rows = _core.parse_mac_symbol_quotes(symbol_quotes_body())
        self.assertEqual(len(rows), 1)
        row = rows[0]
        self.assertEqual(row["market"], 1)
        self.assertEqual(row["code"], "600000")
        self.assertEqual(row["name"], "浦发银行")
        # 字段平铺在行字典顶层，且按位序升序
        self.assertEqual(
            list(row),
            ["market", "code", "name", "pre_close", "close", "vol"],
        )
        self.assertAlmostEqual(row["pre_close"], 10.5)
        self.assertAlmostEqual(row["close"], 10.75)
        self.assertEqual(row["vol"], 123456)

    def test_parse_board_members_quotes(self):
        rows = _core.parse_mac_board_members_quotes(board_members_quotes_body())
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["code"], "600000")
        self.assertEqual(
            list(rows[0]),
            ["market", "code", "name", "pre_close", "close", "vol"],
        )

    def test_parse_symbol_bar(self):
        bars = _core.parse_mac_symbol_bar(symbol_bar_body(), int(mac_enums.Period.DAILY))
        self.assertEqual(len(bars), 2)
        self.assertEqual(
            list(bars[0]),
            [
                "datetime",
                "open",
                "high",
                "low",
                "close",
                "vol",
                "amount",
                "float_shares",
            ],
        )
        self.assertEqual(bars[0]["datetime"], datetime(2024, 1, 2, 0, 0, 0))
        self.assertAlmostEqual(bars[0]["close"], 10.0)
        self.assertAlmostEqual(bars[1]["close"], 10.5)

    def test_parse_symbol_bar_intraday(self):
        body = bytearray(symbol_bar_body())
        body[33 + 4 : 33 + 8] = u32(9 * 3600 + 30 * 60)
        bars = _core.parse_mac_symbol_bar(bytes(body), int(mac_enums.Period.MIN_5))
        self.assertEqual(bars[0]["datetime"], datetime(2024, 1, 2, 9, 30, 0))

    def test_parse_board_list(self):
        rows = _core.parse_mac_board_list(board_list_body())
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["code"], "881001")
        self.assertEqual(rows[0]["name"], "银行")
        self.assertAlmostEqual(rows[0]["price"], 100.5)
        self.assertEqual(rows[0]["symbol_code"], "600000")

    def test_parse_kline_offset(self):
        body = u32(0x01020304)[::-1] + u32(77)  # total 为大端
        info = _core.parse_mac_kline_offset(body)
        self.assertEqual(info["total"], 0x01020304)
        self.assertEqual(info["returned"], 77)

    def test_parse_server_info(self):
        info = _core.parse_mac_server_info(server_info_body())
        self.assertEqual(info["today"], "2024-01-02")
        self.assertEqual(info["last_trading_day"], "2024-01-01")
        self.assertEqual(len(info["sessions_1"]), 4)
        self.assertEqual(info["sessions_1"][0], {"open": "9:30", "close": "11:30"})
        self.assertEqual(info["sessions_1"][1], {"open": "13:00", "close": "15:00"})
        self.assertEqual(info["market_param_1"], 11)
        self.assertEqual(info["market_param_2"], 22)

    def test_parse_symbol_auction(self):
        rows = _core.parse_mac_symbol_auction(symbol_auction_body())
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["time"], time(9, 25, 0))
        self.assertAlmostEqual(rows[0]["price"], 10.6, places=5)
        self.assertEqual(rows[0]["matched"], 1000)
        self.assertEqual(rows[0]["unmatched"], -20)

    def test_parse_symbol_belong_board(self):
        rows = _core.parse_mac_symbol_belong_board(symbol_belong_board_body())
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["board_code"], "881001")
        self.assertEqual(rows[0]["board_name"], "BANK")
        self.assertAlmostEqual(rows[0]["close"], 10.5)
        self.assertAlmostEqual(rows[0]["pre_close"], 10.0)

    def test_parse_symbol_capital_flow(self):
        data = _core.parse_mac_symbol_capital_flow(symbol_capital_flow_body())
        self.assertIsNotNone(data)
        self.assertAlmostEqual(data["main_in"], 1.0)
        self.assertAlmostEqual(data["main_out"], 2.0)
        self.assertAlmostEqual(data["main_net"], -1.0)
        self.assertAlmostEqual(data["small_net"], -1.0)
        self.assertAlmostEqual(data["mid_net"], 50.0)
        self.assertAlmostEqual(data["large_net"], 40.0)

    def test_parse_symbol_info(self):
        info = _core.parse_mac_symbol_info(symbol_info_body())
        self.assertEqual(info["market"], 1)
        self.assertEqual(info["code"], "600000")
        self.assertEqual(info["name"], "浦发银行")
        self.assertEqual(info["time"], datetime(2024, 1, 2, 15, 0, 0))
        self.assertAlmostEqual(info["close"], 10.75)
        self.assertEqual(info["vol"], 88888)

    def test_parse_symbol_tick_chart(self):
        chart = _core.parse_mac_symbol_tick_chart(symbol_tick_chart_body())
        self.assertEqual(chart["code"], "600000")
        self.assertEqual(len(chart["charts"]), 2)
        self.assertEqual(chart["charts"][0]["time"], time(9, 30, 0))
        self.assertAlmostEqual(chart["charts"][0]["price"], 10.3, places=5)
        self.assertAlmostEqual(chart["close"], 10.75, places=5)

    def test_parse_symbol_transaction(self):
        rows = _core.parse_mac_symbol_transaction(symbol_transaction_body())
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["time"], time(9, 30, 5))
        self.assertAlmostEqual(rows[0]["price"], 10.75)
        self.assertEqual(rows[0]["vol"], 500)
        self.assertEqual(rows[0]["trade_count"], 3)
        self.assertEqual(rows[0]["bs_flag"], 0)

    def test_parse_tick_charts(self):
        chart = _core.parse_mac_tick_charts(tick_charts_body())
        self.assertEqual(len(chart["charts"]), 2)
        self.assertEqual(chart["charts"][0]["date"], date(2024, 1, 2))
        self.assertAlmostEqual(chart["charts"][0]["pre_close"], 10.0)
        self.assertEqual(chart["charts"][1]["date"], date(2024, 1, 3))
        self.assertEqual(len(chart["charts"][0]["ticks"]), 1)
        self.assertEqual(chart["charts"][0]["ticks"][0]["time"], time(9, 30, 0))

    def test_parse_unusual(self):
        rows = _core.parse_mac_unusual(unusual_body())
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["code"], "600000")
        self.assertEqual(rows[0]["name"], "浦发银行")
        self.assertEqual(rows[0]["time"], time(10, 30, 0))
        self.assertEqual(rows[0]["unusual_type"], 4)
        self.assertEqual(rows[0]["value"], "1.23%")

    def test_parse_chart_sampling(self):
        prices = _core.parse_mac_chart_sampling(chart_sampling_body())
        self.assertEqual(len(prices), 3)
        self.assertAlmostEqual(prices[0], 10.1, places=5)
        self.assertAlmostEqual(prices[2], 10.3, places=5)

    def test_parse_goods_list(self):
        rows = _core.parse_mac_goods_list(goods_list_body())
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["name"], "RB2510")
        self.assertEqual(rows[0]["category"], 42)
        self.assertEqual(rows[0]["u"], 7)
        self.assertEqual(rows[0]["index"], 9)
        self.assertEqual(rows[0]["switch"], 1)
        self.assertEqual(len(rows[0]["code"]), 3)
        self.assertAlmostEqual(rows[0]["code"][0], 1.5)
        self.assertEqual(rows[0]["c1"], 11)
        self.assertEqual(rows[0]["c2"], 12)

    def test_parse_file_list(self):
        meta = _core.parse_mac_file_list(file_list_body())
        self.assertEqual(meta["offset"], 1024)
        self.assertEqual(meta["size"], 2048)
        self.assertEqual(meta["flag"], 1)
        self.assertEqual(meta["hash"], "deadbeef")

    def test_parse_file_download(self):
        data = _core.parse_mac_file_download(b"\x00" * 8 + b"PAYLOAD")
        self.assertEqual(data, b"PAYLOAD")

    def test_parse_file_download_empty(self):
        self.assertEqual(_core.parse_mac_file_download(b"\x00" * 4), b"")


# =========================================================================== #
# 桩客户端：验证 DataFrame 列名 / 列序
# =========================================================================== #


class _FakeMacClient:
    """替代 ``_core.MacClient`` 的桩实现（不联网）。"""

    def __init__(self, *args: Any, **kwargs: Any) -> None:
        self.host = "1.2.3.4"
        self.port = 7709

    # -- 连接管理 --
    def is_connected(self) -> bool:
        return False

    def connect(self) -> None:
        return None

    def close(self) -> None:
        return None

    def ensure_connected(self) -> None:
        return None

    # -- 报价 --
    def symbol_quotes(self, stocks, fields=None):
        return [
            {
                "market": 1,
                "code": "600000",
                "name": "浦发银行",
                "pre_close": 10.5,
                "close": 10.75,
                "vol": 123456,
            }
        ]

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
        return [
            {
                "market": 1,
                "code": "600000",
                "name": "浦发银行",
                "pre_close": 10.5,
                "close": 10.75,
                "vol": 123456,
            }
        ]

    # -- K 线 --
    def symbol_bar(self, market, code, period, times, start, count, adjust):
        return [
            {
                "datetime": datetime(2024, 1, 2),
                "open": 10.0,
                "high": 10.5,
                "low": 9.5,
                "close": 10.25,
                "vol": 1000.0,
                "amount": 2000.0,
                "float_shares": 3000.0,
            },
            {
                "datetime": datetime(2024, 1, 3),
                "open": 10.25,
                "high": 10.75,
                "low": 10.0,
                "close": 10.5,
                "vol": 1100.0,
                "amount": 2100.0,
                "float_shares": 3000.0,
            },
        ]

    def kline_offset(self, offset, count):
        return {"total": 800, "returned": 2}

    # -- 分时 --
    def symbol_tick_chart(self, market, code, query_date=None):
        return {
            "market": 1,
            "code": "600000",
            "name": "浦发银行",
            "pre_close": 10.25,
            "open": 10.3,
            "high": 10.9,
            "low": 10.2,
            "close": 10.75,
            "vol": 88888,
            "amount": 999999.0,
            "turnover": 0.02,
            "avg": 10.5,
            "charts": [
                {
                    "time": time(9, 30),
                    "price": 10.3,
                    "avg": 10.3,
                    "vol": 100,
                    "momentum": 0.5,
                }
            ],
        }

    def tick_charts(self, market, code, query_date=None, days=5):
        return {
            "market": 1,
            "code": "600000",
            "name": "浦发银行",
            "pre_close": 10.25,
            "open": 10.3,
            "high": 10.9,
            "low": 10.2,
            "close": 10.75,
            "vol": 88888,
            "amount": 999999.0,
            "turnover": 0.02,
            "avg": 10.5,
            "charts": [
                {
                    "date": date(2024, 1, 2),
                    "pre_close": 10.0,
                    "ticks": [
                        {
                            "time": time(9, 30),
                            "price": 10.3,
                            "avg": 10.3,
                            "vol": 100,
                            "momentum": 0.5,
                        }
                    ],
                }
            ],
        }

    def chart_sampling(self, market, code):
        return [10.1, 10.2, 10.3]

    # -- 逐笔 --
    def symbol_transaction(self, market, code, date=None, start=0, count=1000):
        return [
            {
                "time": time(9, 30, 5),
                "price": 10.75,
                "vol": 500,
                "trade_count": 3,
                "bs_flag": 0,
            }
        ]

    # -- 个股信息 --
    def symbol_info(self, market, code):
        return {
            "market": 1,
            "code": "600000",
            "name": "浦发银行",
            "time": datetime(2024, 1, 2, 15, 0),
            "activity": 1234,
            "pre_close": 10.25,
            "open": 10.3,
            "high": 10.9,
            "low": 10.2,
            "close": 10.75,
            "momentum": 0.5,
            "vol": 88888,
            "amount": 999999.0,
            "inside_volume": 40000,
            "outside_volume": 48888,
            "turnover": 0.02,
            "avg": 10.5,
        }

    def symbol_auction(self, market, code, start=0, count=500):
        return [
            {
                "time": time(9, 25),
                "price": 10.6,
                "matched": 1000,
                "unmatched": -20,
            }
        ]

    def symbol_capital_flow(self, market, code):
        return {
            "date": "",
            "main_in": 1.0,
            "main_out": 2.0,
            "main_net": -1.0,
            "small_in": 3.0,
            "small_out": 4.0,
            "small_net": -1.0,
            "mid_in": 0.0,
            "mid_out": 0.0,
            "mid_net": 50.0,
            "large_in": 0.0,
            "large_out": 0.0,
            "large_net": 40.0,
        }

    def symbol_belong_board(self, market, code):
        return [
            {
                "board_type": 0,
                "market": 1,
                "board_code": "881001",
                "board_name": "银行",
                "close": 10.5,
                "pre_close": 10.0,
            }
        ]

    # -- 板块 --
    def board_list(self, board_type, start=0, page_size=150):
        return [
            {
                "market": 1,
                "code": "881001",
                "name": "银行",
                "price": 100.5,
                "rise_speed": 1.25,
                "pre_close": 99.25,
                "symbol_market": 1,
                "symbol_code": "600000",
                "symbol_name": "浦发银行",
                "symbol_price": 10.75,
                "symbol_rise_speed": 0.5,
                "symbol_pre_close": 10.25,
            }
        ]

    # -- 异动 / 服务器 / 扩展市场 / 文件 --
    def unusual(self, market, start=0, count=600):
        return [
            {
                "index": 7,
                "market": 1,
                "code": "600000",
                "name": "浦发银行",
                "time": time(10, 30),
                "desc": "涨速预警",
                "value": "1.23%",
                "unusual_type": 4,
            }
        ]

    def server_info(self):
        return {
            "today": "2024-01-02",
            "last_trading_day": "2024-01-01",
            "sessions_1": [{"open": "9:30", "close": "11:30"}],
            "sessions_2": [{"open": "13:00", "close": "15:00"}],
            "market_param_1": 11,
            "market_param_2": 22,
        }

    def goods_list(self, market, start=0, count=600):
        return [
            {
                "name": "RB2510",
                "category": 42,
                "u": 7,
                "index": 9,
                "switch": 1,
                "code": [1.5, 2.5, 3.5],
                "c1": 11,
                "c2": 12,
            }
        ]

    def file_list(self, filename, offset=0):
        return {"offset": 1024, "size": 2048, "flag": 1, "hash": "deadbeef"}

    def file_download(self, filename, index=1, offset=0, size=30000):
        return b"PAYLOAD"


class _FakeCore:
    """替代 ``easy_tdx.mac.client._core`` 的桩模块。"""

    MacClient = _FakeMacClient

    @staticmethod
    def get_mac_hosts():
        return ["1.2.3.4", "5.6.7.8"]

    @staticmethod
    def get_port():
        return 7709

    @staticmethod
    def get_timeout():
        return 15.0

    @staticmethod
    def save_best_host(host):
        return None


class TestDataFrameShape(unittest.TestCase):
    """Python 层返回的 DataFrame 列名/列序必须与参考实现一致。"""

    def setUp(self):
        self._orig_core = mac_client._core
        mac_client._core = _FakeCore()
        self.addCleanup(setattr, mac_client, "_core", self._orig_core)
        self.client = MacClient()

    def test_get_stock_quotes_columns(self):
        df = self.client.get_stock_quotes([(1, "600000")])
        self.assertEqual(
            list(df.columns),
            ["market", "code", "name", "pre_close", "close", "vol"],
        )
        self.assertEqual(len(df), 1)

    def test_get_stock_quotes_list_columns(self):
        df = self.client.get_stock_quotes_list(mac_enums.Category.A)
        self.assertEqual(
            list(df.columns),
            ["market", "code", "name", "pre_close", "close", "vol"],
        )

    def test_get_board_members_columns(self):
        df = self.client.get_board_members("881001")
        self.assertEqual(
            list(df.columns),
            ["market", "code", "name", "pre_close", "close", "vol"],
        )

    def test_get_stock_kline_columns(self):
        df = self.client.get_stock_kline(1, "600000")
        self.assertEqual(
            list(df.columns),
            [
                "datetime",
                "open",
                "high",
                "low",
                "close",
                "vol",
                "amount",
                "float_shares",
            ],
        )
        self.assertEqual(len(df), 2)
        self.assertEqual(df["datetime"].iloc[0], pd.Timestamp("2024-01-02"))

    def test_get_symbol_info_columns(self):
        df = self.client.get_symbol_info(1, "600000")
        self.assertEqual(
            list(df.columns),
            [
                "market",
                "code",
                "name",
                "time",
                "activity",
                "pre_close",
                "open",
                "high",
                "low",
                "close",
                "momentum",
                "vol",
                "amount",
                "inside_volume",
                "outside_volume",
                "turnover",
                "avg",
            ],
        )

    def test_get_transactions_columns(self):
        df = self.client.get_transactions(1, "600000")
        self.assertEqual(
            list(df.columns),
            ["time", "price", "vol", "trade_count", "bs_flag"],
        )

    def test_get_auction_columns(self):
        df = self.client.get_auction(1, "600000")
        self.assertEqual(list(df.columns), ["time", "price", "matched", "unmatched"])

    def test_get_unusual_columns(self):
        df = self.client.get_unusual(1)
        self.assertEqual(
            list(df.columns),
            ["index", "market", "code", "name", "time", "desc", "value", "unusual_type"],
        )

    def test_get_board_list_columns(self):
        df = self.client.get_board_list()
        self.assertEqual(
            list(df.columns),
            [
                "market",
                "code",
                "name",
                "price",
                "rise_speed",
                "pre_close",
                "symbol_market",
                "symbol_code",
                "symbol_name",
                "symbol_price",
                "symbol_rise_speed",
                "symbol_pre_close",
            ],
        )

    def test_get_belong_board_columns(self):
        df = self.client.get_belong_board(1, "600000")
        self.assertEqual(
            list(df.columns),
            ["board_type", "market", "board_code", "board_name", "close", "pre_close"],
        )

    def test_get_capital_flow_columns(self):
        df = self.client.get_capital_flow(1, "600000")
        self.assertEqual(
            list(df.columns),
            [
                "date",
                "main_in",
                "main_out",
                "main_net",
                "small_in",
                "small_out",
                "small_net",
                "mid_in",
                "mid_out",
                "mid_net",
                "large_in",
                "large_out",
                "large_net",
            ],
        )

    def test_get_server_info_columns(self):
        df = self.client.get_server_info()
        self.assertEqual(
            list(df.columns),
            [
                "today",
                "last_trading_day",
                "sessions_1",
                "sessions_2",
                "market_param_1",
                "market_param_2",
            ],
        )

    def test_get_kline_offset_columns(self):
        df = self.client.get_kline_offset()
        self.assertEqual(list(df.columns), ["total", "returned"])

    def test_get_goods_list_columns(self):
        df = self.client.get_goods_list(42)
        self.assertEqual(
            list(df.columns),
            ["name", "category", "u", "index", "switch", "code", "c1", "c2"],
        )

    def test_get_file_meta_columns(self):
        df = self.client.get_file_meta("x.dat")
        self.assertEqual(list(df.columns), ["offset", "size", "flag", "hash"])

    def test_get_tick_chart_columns(self):
        df = self.client.get_tick_chart(1, "600000")
        self.assertEqual(
            list(df.columns),
            ["time", "price", "avg", "vol", "momentum"],
        )

    def test_get_tick_charts_columns(self):
        df = self.client.get_tick_charts(1, "600000")
        self.assertEqual(
            list(df.columns),
            ["time", "price", "avg", "vol", "momentum", "date", "pre_close"],
        )

    def test_get_chart_sampling_columns(self):
        df = self.client.get_chart_sampling(1, "600000")
        self.assertEqual(list(df.columns), ["price"])
        self.assertEqual(len(df), 3)


# =========================================================================== #
# 辅助函数
# =========================================================================== #


class TestHelpers(unittest.TestCase):
    def test_convert_board_code(self):
        self.assertEqual(_convert_board_code("US0401"), 30401)
        self.assertEqual(_convert_board_code("HK0283"), 20283)
        self.assertEqual(_convert_board_code("000686"), 31686)
        self.assertEqual(_convert_board_code("399372"), 30372)
        self.assertEqual(_convert_board_code("899050"), 32050)
        self.assertEqual(_convert_board_code("880686"), 20686)
        self.assertEqual(_convert_board_code("12345"), 12345)

    def test_period_to_minutes(self):
        from easy_tdx import _df

        self.assertEqual(_df.period_to_minutes(int(mac_enums.Period.MIN_5)), 5)
        self.assertEqual(_df.period_to_minutes(int(mac_enums.Period.MIN_15)), 15)
        self.assertEqual(_df.period_to_minutes(int(mac_enums.Period.MIN_30)), 30)
        self.assertEqual(_df.period_to_minutes(int(mac_enums.Period.MIN_60)), 60)
        self.assertEqual(_df.period_to_minutes(int(mac_enums.Period.MIN_1)), 1)
        self.assertEqual(_df.period_to_minutes(int(mac_enums.Period.MINS), 3), 15)
        self.assertIsNone(_df.period_to_minutes(int(mac_enums.Period.DAILY)))
        self.assertIsNone(_df.period_to_minutes(int(mac_enums.Period.SECONDS)))

    def test_bar_time_align_end_shifts_datetime(self):
        from easy_tdx import _df

        df = pd.DataFrame({"datetime": [pd.Timestamp("2024-01-02 09:00:00")]})
        out = _df.apply_bar_time_align_df(
            df,
            is_intraday=True,
            delta_minutes=5,
            bar_time="end",
            has_time_columns=False,
        )
        self.assertEqual(out["datetime"].iloc[0], pd.Timestamp("2024-01-02 09:05:00"))

    def test_bar_time_align_start_keeps_datetime(self):
        from easy_tdx import _df

        df = pd.DataFrame({"datetime": [pd.Timestamp("2024-01-02 09:00:00")]})
        out = _df.apply_bar_time_align_df(
            df,
            is_intraday=True,
            delta_minutes=5,
            bar_time="start",
            has_time_columns=False,
        )
        self.assertEqual(out["datetime"].iloc[0], pd.Timestamp("2024-01-02 09:00:00"))


# =========================================================================== #
# 前复权本地重算
# =========================================================================== #


class TestAdjust(unittest.TestCase):
    def test_compute_forward_factor(self):
        # 10 元除权，每股分红 1 元 → 因子 (10-1)/10 = 0.9
        self.assertAlmostEqual(
            mac_adjust.compute_forward_factor(10.0, 1.0, 0.0, 0.0, 0.0),
            0.9,
        )
        # 10 送 2：因子 10 / (10 * 1.2)
        self.assertAlmostEqual(
            mac_adjust.compute_forward_factor(10.0, 0.0, 0.0, 0.2, 0.0),
            1 / 1.2,
        )

    def test_compute_forward_factor_invalid(self):
        self.assertTrue(pd.isna(mac_adjust.compute_forward_factor(0.0, 1.0, 0.0, 0.0, 0.0)))
        self.assertTrue(
            pd.isna(mac_adjust.compute_forward_factor(-1.0, 0.0, 0.0, 0.0, 0.0))
        )

    def test_apply_forward_adjust(self):
        df = pd.DataFrame(
            {
                "datetime": [
                    pd.Timestamp("2024-01-01"),
                    pd.Timestamp("2024-01-02"),
                    pd.Timestamp("2024-01-03"),
                ],
                "open": [10.0, 10.0, 10.0],
                "high": [10.0, 10.0, 10.0],
                "low": [10.0, 10.0, 10.0],
                "close": [10.0, 10.0, 10.0],
                "vol": [1.0, 1.0, 1.0],
            }
        )
        xdxr = pd.DataFrame(
            {
                "date": [pd.Timestamp("2024-01-02")],
                "category": [1],
                "fenhong": [1.0],
                "peigujia": [0.0],
                "songzhuangu": [0.0],
                "peigu": [0.0],
            }
        )
        out = mac_adjust.apply_forward_adjust(df, xdxr)
        # 除权日（2024-01-02）的前一根（2024-01-01）乘以 0.9
        self.assertAlmostEqual(out["close"].iloc[0], 9.0)
        self.assertAlmostEqual(out["close"].iloc[1], 10.0)
        self.assertAlmostEqual(out["close"].iloc[2], 10.0)
        # vol/amount 不受影响
        self.assertAlmostEqual(out["vol"].iloc[0], 1.0)

    def test_apply_forward_adjust_no_events(self):
        df = pd.DataFrame({"datetime": [pd.Timestamp("2024-01-01")], "close": [10.0]})
        out = mac_adjust.apply_forward_adjust(df, pd.DataFrame())
        self.assertAlmostEqual(out["close"].iloc[0], 10.0)

    def test_has_bad_prices(self):
        good = pd.DataFrame({"open": [1.0], "high": [1.0], "low": [1.0], "close": [1.0]})
        self.assertFalse(mac_adjust.has_bad_prices(good))
        bad = pd.DataFrame({"open": [1.0], "high": [1.0], "low": [1.0], "close": [-1.0]})
        self.assertTrue(mac_adjust.has_bad_prices(bad))
        nan = pd.DataFrame({"open": [float("nan")], "high": [1.0], "low": [1.0], "close": [1.0]})
        self.assertTrue(mac_adjust.has_bad_prices(nan))


if __name__ == "__main__":  # pragma: no cover
    unittest.main()
