"""E 组回归测试：解析层（日期 / 哈希 / 序号）。

覆盖的问题：

* E-1（P2-13）解码阶段对日期做了「月份 1-12 / 日 1-31 / 时 0-23」的校验，
  比参考实现严格：参考实现会原样返回这些字段。更糟的是，K 线解析把
  「解码失败」当成「响应被截断」，会**静默丢掉**该条之后的全部 K 线记录。
  现在解码阶段不再校验日期（与参考实现一致），非法日期原样透出；
* E-2（P2-14）板块文件元数据的 MD5 哈希用「有损 UTF-8 + 只去尾部 NUL」
  解码，遇到非 ASCII 字节会被替换成 ``U+FFFD``；参考实现是严格 ASCII 解码
  （直接抛错）并去掉两端 NUL；
* E-3（P2-17）扩展行情历史 K 线的请求序号是 1 字节计数器，超过 255 后
  参考实现会抛 ``struct.error``（整个进程再也无法发请求），我们则回绕成 0。
  现在在 ``1..=255`` 内循环，且不会发出 0；
* E-4（新增）公司信息正文用 WHATWG 的 GBK 解码器解码，遇到 CPython 视为
  非法的双字节序列会解成私用区字符；现在改用与 CPython 一致的解码器。
"""

from __future__ import annotations

import struct
import unittest

from easy_tdx.client import bars_from_bytes, block_info_meta_from_bytes
from easy_tdx.exceptions import TdxDecodeError

# K 线周期：日线
KLINE_CATEGORY_DAY = 4


def _day_record(date: int) -> bytes:
    """构造一条日线记录：日期(4) + 4 个单字节价格 + 成交量(4) + 成交额(4)。"""
    return (
        struct.pack("<I", date)
        + bytes([0x00, 0x00, 0x00, 0x00])
        + struct.pack("<I", 0)
        + struct.pack("<I", 0)
    )


class TestDatePassthrough(unittest.TestCase):
    """E-1：非法日期不再导致后续 K 线记录被静默丢弃。"""

    def test_invalid_date_keeps_following_records(self):
        body = struct.pack("<H", 2) + _day_record(20260403) + _day_record(20260230)
        bars = bars_from_bytes(body, KLINE_CATEGORY_DAY)
        self.assertEqual(len(bars), 2)
        self.assertEqual(
            (bars[1]["year"], bars[1]["month"], bars[1]["day"]), (2026, 2, 30)
        )

    def test_invalid_date_is_reported_by_pandas_not_by_the_decoder(self):
        from easy_tdx.client import bars_df_from_bytes

        body = struct.pack("<H", 1) + _day_record(20260230)
        # 解码阶段不报错（与参考实现一致），由 pandas 层报告非法日期。
        with self.assertRaises(ValueError):
            bars_df_from_bytes(body, KLINE_CATEGORY_DAY)
        # 确认不是解码层抛的错。
        self.assertEqual(len(bars_from_bytes(body, KLINE_CATEGORY_DAY)), 1)

    def test_zero_date_is_passed_through(self):
        body = struct.pack("<H", 1) + _day_record(0)
        bars = bars_from_bytes(body, KLINE_CATEGORY_DAY)
        self.assertEqual(len(bars), 1)
        self.assertEqual((bars[0]["year"], bars[0]["month"], bars[0]["day"]), (0, 0, 0))


class TestBlockInfoHash(unittest.TestCase):
    """E-2：哈希按严格 ASCII 解码，并去掉两端 NUL。"""

    @staticmethod
    def _body(hash_bytes: bytes) -> bytes:
        body = bytearray(38)
        body[0:4] = struct.pack("<I", 1234)
        body[5:37] = hash_bytes
        return bytes(body)

    def test_nul_is_stripped_on_both_ends(self):
        body = self._body(b"\x00" + b"a" * 30 + b"\x00")
        size, digest = block_info_meta_from_bytes(body)
        self.assertEqual(size, 1234)
        self.assertEqual(digest, "a" * 30)

    def test_non_ascii_hash_raises(self):
        body = self._body(b"a" * 31 + b"\xff")
        with self.assertRaises(TdxDecodeError):
            block_info_meta_from_bytes(body)


class TestCompanyInfoContentGbk(unittest.TestCase):
    """E-4：公司信息正文的 GBK 解码与 CPython 一致。"""

    def test_unmapped_gbk_pair_becomes_replacement_char(self):
        from easy_tdx.client import company_info_content_from_bytes

        payload = b"\xa1\x40ab"
        body = bytearray(12)
        body[10:12] = len(payload).to_bytes(2, "little")
        body += payload
        # 0xA1 0x40 在 CPython 的 gbk 里是未映射序列 -> U+FFFD，
        # 不能解成 WHATWG 解码器给出的私用区字符。
        self.assertEqual(company_info_content_from_bytes(bytes(body)), "\ufffd@ab")


if __name__ == "__main__":  # pragma: no cover
    unittest.main()
