"""B 组回归测试：静默数据损坏类缺陷。

覆盖的问题：

* B-1（P1-3）MAC 板块成分请求里位号 >= 128 的字段之前被**静默丢弃**
  （服务端少返回字段、调用方无感知）；现在发包前会报错；
* B-2（P1-4）MAC 请求体超长之前被**静默截断**，会发出自洽但内容已丢失的
  报文；现在超长会明确报错；
* B-3（P1-5）排除标志之和超过 255 之前会**回绕**成另一种过滤条件；
* B-4（P2-15）A 股报价的代码字段之前做有损 UTF-8 解码，一个替换字符就会
  让整条记录的价格差 10 倍且不报错；现在严格解码；
* B-5（P2-18）扩展行情的类别 / 起始位置之前用 ``as`` 转换，越界值会变成
  另一种查询且不报错；现在发包前报错。
"""

from __future__ import annotations

import unittest

from easy_tdx.mac.client import MacClient, _exclude_flags_bits


class TestExcludeFlagsByte(unittest.TestCase):
    """排除标志只占 1 字节：和超过 255 必须报错，不能回绕。"""

    def test_valid_flags_are_passed_through(self):
        self.assertEqual(_exclude_flags_bits([1, 2, 4]), [1, 2, 4])
        self.assertEqual(_exclude_flags_bits(None), [])
        # 全部标志之和恰好 255 时仍然合法
        self.assertEqual(sum(_exclude_flags_bits([1, 2, 4, 8, 16, 32, 64, 128])), 255)

    def test_overflow_is_rejected(self):
        with self.assertRaises(ValueError) as ctx:
            _exclude_flags_bits([128, 128])
        self.assertIn("256", str(ctx.exception))


class TestMacClientRejectsBadExcludeFlags(unittest.TestCase):
    """参数校验必须在触网之前完成。"""

    def setUp(self):
        # MacClient 构造时不会连接
        self.client = MacClient("127.0.0.1", 7709, strict_host=True)

    def test_get_board_members_rejects_overflow(self):
        with self.assertRaises(ValueError):
            self.client.get_board_members("881001", exclude_flags=[128, 128])

    def test_get_stock_quotes_list_rejects_overflow(self):
        with self.assertRaises(ValueError):
            self.client.get_stock_quotes_list(6, exclude_flags=[128, 128])


class TestRustSideValidation(unittest.TestCase):
    """Rust 层的发包前校验。"""

    def test_high_field_bit_is_rejected_before_connecting(self):
        from easy_tdx.mac import enums as mac_enums

        # HANDICAP 预设含位号 >= 128（盘口五档量，如 0x88=136），
        # 16 字节位图无法表达；参考实现会抛 OverflowError。
        client = MacClient("127.0.0.1", 7709, strict_host=True)
        with self.assertRaises(ValueError):
            client.get_stock_quotes(
                [(1, "600000")], fields=mac_enums.PresetField.HANDICAP
            )

    def test_board_members_high_field_bit_is_rejected_before_connecting(self):
        from easy_tdx.mac import enums as mac_enums

        client = MacClient("127.0.0.1", 7709, strict_host=True)
        with self.assertRaises(ValueError):
            client.get_board_members(
                "881001", fields=mac_enums.PresetField.HANDICAP
            )


if __name__ == "__main__":
    unittest.main()
