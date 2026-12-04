"""模型行归一化辅助。

本库产出的 DataFrame 用 ``date`` / ``datetime`` 列表示时间，而模型字段是
``year`` / ``month`` / ``day``（分钟级还有 ``hour`` / ``minute``）。这里把
前者拆成后者，使 ``from_dataframe`` 能直接把本库产出的 DataFrame 还原成
模型对象。
"""

from __future__ import annotations

import numbers
from typing import Any

__all__ = ["normalize_row"]

#: 合法的 ``YYYYMMDD`` 整数日期范围（用于识别整数型日期列）。
_MIN_YMD = 10000101
_MAX_YMD = 99991231


def _parse_timestamp(value: Any) -> Any:
    """把 ``date`` / ``datetime`` 列的值解析成 ``pd.Timestamp``。

    整数按 ``YYYYMMDD`` 显式拆分年月日：``pd.Timestamp(20240510)`` 会把数字
    当成纳秒时间戳（得到 1970-01-01），静默产生错误日期，这里提前拦掉。

    Returns:
        ``pd.Timestamp``；无法解析时返回 ``None``。
    """
    import pandas as pd

    if isinstance(value, bool):
        return None

    if isinstance(value, numbers.Integral):
        ymd = int(value)
    elif isinstance(value, numbers.Real) and float(value).is_integer():
        ymd = int(value)
    else:
        try:
            return pd.Timestamp(value)
        except (TypeError, ValueError):
            return None

    if not (_MIN_YMD <= ymd <= _MAX_YMD):
        return None
    return pd.Timestamp(year=ymd // 10000, month=(ymd // 100) % 100, day=ymd % 100)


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
        stamp = _parse_timestamp(row[key])
        if stamp is None:
            continue
        if pd.isna(stamp):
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
