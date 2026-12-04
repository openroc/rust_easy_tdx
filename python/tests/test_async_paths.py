"""异步分页路径必须与同步版逐字一致。

覆盖两个异步实现：

* :func:`easy_tdx._fundflow.collect_transaction_records_async`
  （逐笔成交分页抓取 + 按内容去重）；
* :func:`easy_tdx.ex._hk_transaction.fetch_hk_transactions_async` /
  :func:`easy_tdx.ex._hk_transaction.fetch_all_hk_transactions_async`
  （港股逐笔成交翻页）。

做法是给同步版与异步版喂同一批模拟分页数据，断言结果完全一致，
这样任何一边改了翻页 / 去重规则都会立刻被发现。
"""

from __future__ import annotations

import asyncio
import unittest
from datetime import date

from easy_tdx._fundflow import collect_transaction_records, collect_transaction_records_async
from easy_tdx.ex._hk_transaction import (
    fetch_all_hk_transactions,
    fetch_all_hk_transactions_async,
    fetch_hk_transactions,
    fetch_hk_transactions_async,
)

# --------------------------------------------------------------------------- #
# 逐笔成交（fundflow）
# --------------------------------------------------------------------------- #


def _make_records(start: int, count: int) -> list[dict[str, object]]:
    """构造 ``count`` 条逐笔成交记录（字段与 A 股逐笔一致）。

    ``start`` 是记录在整条流里的起始序号（必须唯一，否则会被去重）。
    """
    return [
        {
            "hour": 9 + (i // 60),
            "minute": i % 60,
            "price": 10.0 + i,
            "vol": 100 + i,
            "buyorsell": i % 2,
            "unknown_last": 0,
        }
        for i in range(start, start + count)
    ]


class _FakePaginator:
    """模拟服务器分页：按 offset 取记录流，越界时重复返回最后一页。"""

    def __init__(self, records: list[dict[str, object]]):
        self.records = records
        self.calls: list[tuple[int, int]] = []

    def _page(self, start: int, page_size: int) -> list[dict[str, object]]:
        self.calls.append((start, page_size))
        if not self.records:
            return []
        if start >= len(self.records):
            # 真实服务器翻页越界时会重复返回最后一页。
            return self.records[-page_size:]
        return self.records[start : start + page_size]

    def fetch(self, start: int, page_size: int) -> list[dict[str, object]]:
        return self._page(start, page_size)

    async def fetch_async(self, start: int, page_size: int) -> list[dict[str, object]]:
        return self._page(start, page_size)


class TestFundFlowAsyncMatchesSync(unittest.TestCase):
    """``collect_transaction_records_async`` 必须与同步版结果一致。"""

    def _run_both(self, records: list[dict[str, object]], page_size: int = 100):
        sync_paginator = _FakePaginator(records)
        async_paginator = _FakePaginator(records)
        sync_result = collect_transaction_records(sync_paginator.fetch, page_size)
        async_result = asyncio.run(
            collect_transaction_records_async(async_paginator.fetch_async, page_size)
        )
        return sync_result, async_result, sync_paginator, async_paginator

    def test_same_result_on_normal_pagination(self):
        records = _make_records(0, 100) + _make_records(100, 100) + _make_records(200, 40)
        sync_result, async_result, sync_pag, async_pag = self._run_both(records)

        self.assertEqual(sync_result, async_result)
        self.assertEqual(len(sync_result), 240)
        self.assertEqual(len(sync_pag.calls), len(async_pag.calls))

    def test_repeated_page_is_deduplicated(self):
        # 第二页与第一页内容相同：应只保留一份记录。
        first = _make_records(0, 100)
        sync_result, async_result, _, _ = self._run_both(first + list(first))

        self.assertEqual(sync_result, async_result)
        self.assertEqual(len(sync_result), 100, "重复页的记录不应重复计入")

    def test_server_repeating_last_page_stops_early(self):
        # 服务器越界时重复最后一页：两种实现都应在同一位置停下。
        records = _make_records(0, 100) + _make_records(100, 100)
        sync_result, async_result, sync_pag, async_pag = self._run_both(records)

        self.assertEqual(sync_result, async_result)
        self.assertEqual(len(sync_result), 200)
        self.assertEqual(
            len(sync_pag.calls),
            len(async_pag.calls),
            "两种实现的请求次数必须一致",
        )


# --------------------------------------------------------------------------- #
# 港股逐笔成交（ex 协议）
# --------------------------------------------------------------------------- #


def _make_hk_records(start: int, count: int) -> list[dict[str, object]]:
    """构造 ``count`` 条港股逐笔记录（ex 协议原始字段）。

    ``start`` 是记录在整条流里的起始序号（必须唯一，否则页首特征会撞车）。
    """
    return [
        {
            "hour": 9,
            "minute": (30 + i) % 60,
            "second": i % 60,
            "price": 10000 + i,
            "volume": 200 + i,
            "zengcang": i,
            "nature": i % 3,
        }
        for i in range(start, start + count)
    ]


class _FakeExClient:
    """模拟 ex 协议客户端（同步 / 异步两套接口共用同一份记录流）。"""

    def __init__(self, records: list[dict[str, object]]):
        self.records = records
        self.calls: list[tuple[int, int, int | None]] = []

    def _page(self, offset: int, count: int, ymd: int | None):
        self.calls.append((offset, count, ymd))
        if not self.records:
            return []
        if offset >= len(self.records):
            return self.records[-count:]
        return self.records[offset : offset + count]

    def get_transaction_data(self, market, code, offset, count):
        return self._page(offset, count, None)

    def get_history_transaction_data(self, market, code, ymd, offset, count):
        return self._page(offset, count, ymd)


class _AsyncExClient(_FakeExClient):
    """异步版 ex 客户端（方法名与同步版一致，但返回协程）。"""

    async def get_transaction_data(self, market, code, offset, count):  # type: ignore[override]
        return self._page(offset, count, None)

    async def get_history_transaction_data(self, market, code, ymd, offset, count):  # type: ignore[override]
        return self._page(offset, count, ymd)


class TestHkTransactionAsyncMatchesSync(unittest.TestCase):
    """港股逐笔的异步版必须与同步版结果一致。"""

    def test_fetch_hk_transactions_matches(self):
        records = _make_hk_records(0, 10) + _make_hk_records(10, 10)
        sync_client = _FakeExClient(records)
        async_client = _AsyncExClient(records)

        sync_result = fetch_hk_transactions(sync_client, 31, "00700", None, 0, 15)
        async_result = asyncio.run(
            fetch_hk_transactions_async(async_client, 31, "00700", None, 0, 15)
        )

        self.assertEqual(sync_result, async_result)
        self.assertEqual(len(sync_result), 15)
        # 价格由整数换算成港元浮点。
        self.assertAlmostEqual(sync_result[0].price, 10.0)

    def test_fetch_hk_transactions_with_history_date_matches(self):
        records = _make_hk_records(0, 5)
        sync_client = _FakeExClient(records)
        async_client = _AsyncExClient(records)

        sync_result = fetch_hk_transactions(
            sync_client, 31, "00700", date(2024, 5, 6), 0, 5
        )
        async_result = asyncio.run(
            fetch_hk_transactions_async(async_client, 31, "00700", date(2024, 5, 6), 0, 5)
        )

        self.assertEqual(sync_result, async_result)
        self.assertEqual(sync_client.calls[0][2], 20240506)
        self.assertEqual(async_client.calls[0][2], 20240506)

    def test_fetch_all_hk_transactions_matches(self):
        records = _make_hk_records(0, 10) + _make_hk_records(10, 10)
        sync_client = _FakeExClient(records)
        async_client = _AsyncExClient(records)

        sync_result = fetch_all_hk_transactions(sync_client, 31, "00700", None)
        async_result = asyncio.run(
            fetch_all_hk_transactions_async(async_client, 31, "00700", None)
        )

        self.assertEqual(sync_result, async_result)
        self.assertEqual(len(sync_result), 20)

    def test_repeated_page_stops_pagination(self):
        # 第一页装满（页大小 1800），第二页的首条与第一页相同：
        # 必须停止翻页（否则同一页会被累积多份）。
        page_size = 1800
        first = _make_hk_records(0, page_size)
        records = first + [first[0]] + _make_hk_records(page_size + 1, 10)
        sync_client = _FakeExClient(records)
        async_client = _AsyncExClient(records)

        sync_result = fetch_all_hk_transactions(sync_client, 31, "00700", None)
        async_result = asyncio.run(
            fetch_all_hk_transactions_async(async_client, 31, "00700", None)
        )

        self.assertEqual(sync_result, async_result)
        self.assertEqual(len(sync_result), page_size, "重复页不应被累积")


if __name__ == "__main__":
    unittest.main()
