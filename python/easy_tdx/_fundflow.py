"""资金流统计（基于逐笔成交加权）。

与 `easy_tdx` 原实现的 ``_classify_fund_flow`` / ``_historical_fund_flow_from_records``
/ ``_collect_transaction_records`` 保持一致。
"""

from __future__ import annotations

from typing import Any, Awaitable, Callable

__all__ = [
    "FUND_FLOW_COLUMNS",
    "HISTORICAL_FUND_FLOW_COLUMNS",
    "classify_fund_flow",
    "collect_transaction_records",
    "collect_transaction_records_async",
    "historical_fund_flow",
]

# FundFlow 列顺序（与原实现 dataclass 字段顺序一致）
FUND_FLOW_COLUMNS: list[str] = [
    "super_in",
    "large_in",
    "medium_in",
    "small_in",
    "super_out",
    "large_out",
    "medium_out",
    "small_out",
]

# HistoricalFundFlow 列顺序（date 之后的部分）
HISTORICAL_FUND_FLOW_COLUMNS: list[str] = [
    "super_in",
    "super_out",
    "large_in",
    "large_out",
    "medium_in",
    "medium_out",
    "small_in",
    "small_out",
]


def _record_signature(record: dict[str, Any]) -> tuple[int, int, float, int, int, int]:
    return (
        record["hour"],
        record["minute"],
        record["price"],
        record["vol"],
        record["buyorsell"],
        record["unknown_last"],
    )


def classify_fund_flow(records: list[dict[str, Any]]) -> dict[str, float]:
    """按成交金额把逐笔成交归类为大中小单流入/流出。

    金额 = price * vol * 100（vol 单位为手，1 手 = 100 股）。
    """
    stats = {key: 0.0 for key in FUND_FLOW_COLUMNS}

    for record in records:
        amount = record["price"] * record["vol"] * 100.0
        if record["buyorsell"] == 0:
            direction = "in"
        elif record["buyorsell"] == 1:
            direction = "out"
        else:
            continue

        if amount > 1_000_000:
            stats[f"super_{direction}"] += amount
        elif amount > 200_000:
            stats[f"large_{direction}"] += amount
        elif amount > 40_000:
            stats[f"medium_{direction}"] += amount
        else:
            stats[f"small_{direction}"] += amount

    return stats


def historical_fund_flow(date: int, records: list[dict[str, Any]]) -> dict[str, Any]:
    """按日期汇总逐笔成交为历史日线资金流条目。"""
    flow = classify_fund_flow(records)
    return {
        "year": date // 10000,
        "month": (date // 100) % 100,
        "day": date % 100,
        **flow,
    }


def collect_transaction_records(
    fetch_page: Callable[[int, int], list[dict[str, Any]]],
    page_size: int,
    max_start: int = 10000,
) -> list[dict[str, Any]]:
    """分页抓取逐笔成交并按内容去重。

    服务器在翻页越界时会重复返回最后一页，故这里按记录内容去重，
    并在页面内容重复时提前结束。
    """
    all_records: list[dict[str, Any]] = []
    seen: set[tuple[int, int, float, int, int, int]] = set()
    seen_pages: set[tuple[Any, Any]] = set()
    start = 0

    while start < max_start:
        records = fetch_page(start, page_size)
        if not records:
            break

        page_sig = (
            _record_signature(records[0]),
            _record_signature(records[-1]),
        )
        if page_sig in seen_pages:
            break
        seen_pages.add(page_sig)

        new_count = 0
        for record in records:
            sig = _record_signature(record)
            if sig not in seen:
                seen.add(sig)
                all_records.append(record)
                new_count += 1

        if new_count == 0:
            break

        start += len(records)
        if len(records) < 100:
            break

    return all_records


async def collect_transaction_records_async(
    fetch_page: Callable[[int, int], Awaitable[list[dict[str, Any]]]],
    page_size: int,
    max_start: int = 10000,
) -> list[dict[str, Any]]:
    """异步版 :func:`collect_transaction_records`（逐笔成交分页抓取 + 去重）。

    逻辑与同步版完全一致，只是 ``fetch_page`` 是协程函数。
    """
    all_records: list[dict[str, Any]] = []
    seen: set[tuple[int, int, float, int, int, int]] = set()
    seen_pages: set[tuple[Any, Any]] = set()
    start = 0

    while start < max_start:
        records = await fetch_page(start, page_size)
        if not records:
            break

        page_sig = (
            _record_signature(records[0]),
            _record_signature(records[-1]),
        )
        if page_sig in seen_pages:
            break
        seen_pages.add(page_sig)

        new_count = 0
        for record in records:
            sig = _record_signature(record)
            if sig not in seen:
                seen.add(sig)
                all_records.append(record)
                new_count += 1

        if new_count == 0:
            break

        start += len(records)
        if len(records) < 100:
            break

    return all_records
