"""港股逐笔成交的协议路由辅助。

背景（issue #14）：MAC 协议 ``SymbolTransactionCmd``（0x122F）的数据源只覆盖沪深京
A 股 + 部分扩展市场（美股 / 中金所期货恰好接入），**唯独港股未接入**，服务器对港股
market 一律返回 39 字节空响应（count=0）。

港股逐笔成交的正确协议是 ex 扩展行情层：

  - 当日（``query_date is None``）→ ``GetExTransactionDataCmd``（0x23FC）
  - 历史（指定 ``query_date``）→ ``GetExHistoryTransactionDataCmd``（0x2406）

返回的 ``ExTransactionRecord`` 字段（hour/minute/second/price:int/volume/zengcang/
nature）需映射为与 A 股 ``MacTransaction`` 兼容的 schema，并把整数价格换算为港元
浮点（单位 0.001 HKD，与港股分时图 float 价格一致）。
"""

from __future__ import annotations

from dataclasses import dataclass
from datetime import date, time as time_cls
from typing import Any

# 港股股票类市场（走 ex 协议 0x23FC / 0x2406）。
# 不含衍生品（HK_FINANCIAL_FUTURES=23 / HK_FINANCIAL_OPTIONS=24 / HK_STOCK_FUTURES=25 /
# HK_STOCK_OPTIONS=26）：期货 / 期权逐笔语义不同。
HK_STOCK_MARKETS: frozenset[int] = frozenset(
    {
        27,  # HK_INDEX 香港指数
        31,  # HK_MAIN_BOARD 香港主板
        48,  # HK_GEM 香港创业板
        49,  # HK_FUND 香港基金
        71,  # HK_STOCK_GGT 港股-港股通
        98,  # HK_DARK_POOL 港股暗盘
    }
)

# ex 协议单页最大返回条数（与 GetExTransactionDataCmd 默认 count 一致）。
_HK_TRANSACTION_PAGE_SIZE = 1800

# 港股价格整数单位：1 港元 = 1000，即返回的 price_int / 1000 = 港元。
_HK_PRICE_DIVISOR = 1000.0

# 全量翻页的安全上限：50 页 × 1800 = 90000 条，覆盖港股单日成交峰值绰绰有余。
_HK_TRANSACTION_MAX_PAGES = 50


@dataclass
class HkTransaction:
    """港股逐笔成交（与 A 股 ``MacTransaction`` 字段一致）。"""

    time: time_cls
    price: float
    vol: int
    trade_count: int
    bs_flag: int


def is_hk_stock_market(market: int) -> bool:
    """判断给定市场代码是否属于港股股票类（需走 ex 协议取逐笔成交）。"""
    return market in HK_STOCK_MARKETS


def _to_ymd(query_date: date | None) -> int | None:
    """date → YYYYMMDD int（ex 历史命令的日期参数格式）。"""
    if query_date is None:
        return None
    return query_date.year * 10000 + query_date.month * 100 + query_date.day


def _map_record(rec: dict[str, Any]) -> HkTransaction:
    """把 ex 协议的成交记录映射为与 A 股一致的 schema。

    - price: 整数 → 港元浮点（÷1000）
    - vol: volume 原样
    - trade_count: ex 协议无此字段，置 0
    - bs_flag: 取 nature（买卖方向标志，语义近似；0=买/1=卖/2=中性 等）
    """
    return HkTransaction(
        time=time_cls(int(rec["hour"]), int(rec["minute"]), int(rec["second"])),
        price=rec["price"] / _HK_PRICE_DIVISOR,
        vol=rec["volume"],
        trade_count=0,
        bs_flag=rec["nature"],
    )


def _fetch_batch(
    client: Any,
    market: int,
    code: str,
    ymd: int | None,
    offset: int,
    page_size: int,
) -> list[dict[str, Any]]:
    """执行一次 ex 协议逐笔成交请求。"""
    if ymd is None:
        return client.get_transaction_data(market, code, offset, page_size)
    return client.get_history_transaction_data(market, code, ymd, offset, page_size)


async def _fetch_batch_async(
    client: Any,
    market: int,
    code: str,
    ymd: int | None,
    offset: int,
    page_size: int,
) -> list[dict[str, Any]]:
    """执行一次 ex 协议逐笔成交请求（异步版）。"""
    if ymd is None:
        return await client.get_transaction_data(market, code, offset, page_size)
    return await client.get_history_transaction_data(market, code, ymd, offset, page_size)


def _raw_signature(rec: dict[str, Any]) -> tuple[Any, ...]:
    """原始逐笔成交记录的内容特征。"""
    return (
        rec["hour"],
        rec["minute"],
        rec["second"],
        rec["price"],
        rec["volume"],
        rec["zengcang"],
        rec["nature"],
    )


def _page_head(batch: list[dict[str, Any]]) -> tuple[Any, ...]:
    """页首记录的内容特征（用于识别服务器重复返回同一页）。"""
    return _raw_signature(batch[0])


def fetch_hk_transactions(
    client: Any,
    market: int,
    code: str,
    query_date: date | None,
    start: int,
    count: int,
) -> list[HkTransaction]:
    """获取港股逐笔成交（自动分页）。"""
    ymd = _to_ymd(query_date)

    raw_records: list[dict[str, Any]] = []
    seen_page_heads: set[tuple[Any, ...]] = set()
    fetched = 0
    offset = start
    while fetched < count:
        page_size = min(count - fetched, _HK_TRANSACTION_PAGE_SIZE)
        batch = _fetch_batch(client, market, code, ymd, offset, page_size)
        if not batch:
            break
        head = _page_head(batch)
        if head in seen_page_heads:
            # 服务器翻页越界时会重复返回同一页：整页内容重复，据此停止翻页，
            # 避免把同一页累积多份。注意只按“页首重复”判断，页面内内容完全
            # 相同的两笔**真实**成交（同秒同价同量）不会被合并。
            break
        seen_page_heads.add(head)
        raw_records.extend(batch)
        fetched += len(batch)
        offset += len(batch)
        if len(batch) < page_size:
            break
    return [_map_record(r) for r in raw_records]


def fetch_all_hk_transactions(
    client: Any,
    market: int,
    code: str,
    query_date: date | None,
    start: int = 0,
) -> list[HkTransaction]:
    """获取港股某日**全部**逐笔成交（自动翻页直至末页）。"""
    ymd = _to_ymd(query_date)

    raw_records: list[dict[str, Any]] = []
    seen_page_heads: set[tuple[Any, ...]] = set()
    offset = start
    for _ in range(_HK_TRANSACTION_MAX_PAGES):
        batch = _fetch_batch(client, market, code, ymd, offset, _HK_TRANSACTION_PAGE_SIZE)
        if not batch:
            break
        head = _page_head(batch)
        if head in seen_page_heads:
            # 同上：服务器重复返回同一页时停止翻页。
            break
        seen_page_heads.add(head)
        raw_records.extend(batch)
        offset += len(batch)
        if len(batch) < _HK_TRANSACTION_PAGE_SIZE:
            break
    return [_map_record(r) for r in raw_records]


async def fetch_hk_transactions_async(
    client: Any,
    market: int,
    code: str,
    query_date: date | None,
    start: int,
    count: int,
) -> list[HkTransaction]:
    """获取港股逐笔成交（自动分页）——异步版。

    与 :func:`fetch_hk_transactions` 逻辑逐行一致，仅把协议调用改成 ``await``。
    """
    ymd = _to_ymd(query_date)

    raw_records: list[dict[str, Any]] = []
    seen_page_heads: set[tuple[Any, ...]] = set()
    fetched = 0
    offset = start
    while fetched < count:
        page_size = min(count - fetched, _HK_TRANSACTION_PAGE_SIZE)
        batch = await _fetch_batch_async(client, market, code, ymd, offset, page_size)
        if not batch:
            break
        head = _page_head(batch)
        if head in seen_page_heads:
            # 服务器翻页越界时会重复返回同一页：整页内容重复，据此停止翻页，
            # 避免把同一页累积多份。注意只按“页首重复”判断，页面内内容完全
            # 相同的两笔**真实**成交（同秒同价同量）不会被合并。
            break
        seen_page_heads.add(head)
        raw_records.extend(batch)
        fetched += len(batch)
        offset += len(batch)
        if len(batch) < page_size:
            break
    return [_map_record(r) for r in raw_records]


async def fetch_all_hk_transactions_async(
    client: Any,
    market: int,
    code: str,
    query_date: date | None,
    start: int = 0,
) -> list[HkTransaction]:
    """获取港股某日**全部**逐笔成交（自动翻页直至末页）——异步版。

    与 :func:`fetch_all_hk_transactions` 逻辑逐行一致，仅把协议调用改成 ``await``。
    """
    ymd = _to_ymd(query_date)

    raw_records: list[dict[str, Any]] = []
    seen_page_heads: set[tuple[Any, ...]] = set()
    offset = start
    for _ in range(_HK_TRANSACTION_MAX_PAGES):
        batch = await _fetch_batch_async(
            client, market, code, ymd, offset, _HK_TRANSACTION_PAGE_SIZE
        )
        if not batch:
            break
        head = _page_head(batch)
        if head in seen_page_heads:
            # 同上：服务器重复返回同一页时停止翻页。
            break
        seen_page_heads.add(head)
        raw_records.extend(batch)
        offset += len(batch)
        if len(batch) < _HK_TRANSACTION_PAGE_SIZE:
            break
    return [_map_record(r) for r in raw_records]
