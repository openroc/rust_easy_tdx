"""模型行归一化辅助。

本库产出的 DataFrame 用 ``date`` / ``datetime`` 列表示时间，而模型字段是
``year`` / ``month`` / ``day``（分钟级还有 ``hour`` / ``minute``）。这里把
前者拆成后者，使 ``from_dataframe`` 能直接把本库产出的 DataFrame 还原成
模型对象。
"""

from __future__ import annotations

from typing import Any

__all__ = ["normalize_row"]


def normalize_row(row: dict[str, Any]) -> dict[str, Any]:
    """把 ``date`` / ``datetime`` 列换算成 ``year``/``month``/``day`` 等分量。

    Args:
        row: DataFrame 的一行（``dict``）。

    Returns:
        新字典。已含 ``year`` 的行原样返回（不做任何改写）；无法解析时间列
        时也原样返回，由调用方决定如何报错。
    """
    if "year" in row:
        return row

    import pandas as pd

    for key in ("datetime", "date"):
        if key not in row:
            continue
        try:
            stamp = pd.Timestamp(row[key])
        except (TypeError, ValueError):
            continue
        if stamp is pd.NaT or pd.isna(stamp):
            continue

        out = dict(row)
        out.setdefault("year", stamp.year)
        out.setdefault("month", stamp.month)
        out.setdefault("day", stamp.day)
        if key == "datetime":
            # 只有 datetime 列才带时分；date 列（日线及以上）按收盘时间处理。
            out.setdefault("hour", stamp.hour)
            out.setdefault("minute", stamp.minute)
        return out

    return row
