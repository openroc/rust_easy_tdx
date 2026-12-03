"""对比 Rust 包装层与 easy_tdx 原实现的 DataFrame schema/取值。

分两步运行（两个包同名 `easy_tdx`，需分别在不同进程里导入）::

    set PYTHONPATH=<easy_tdx>/src
    python scripts/compare_df_schema.py --side ref --out ref.json
    set PYTHONPATH=<rust-easy-tdx>/python
    python scripts/compare_df_schema.py --side rust --out rust.json
    python scripts/compare_df_schema.py --compare ref.json rust.json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "tests" / "fixtures"


def fixture(name: str) -> bytes:
    return bytes.fromhex((FIXTURES / f"{name}.hex").read_text().strip())


# --------------------------------------------------------------------------- #
# 参考实现（easy_tdx 原包）
# --------------------------------------------------------------------------- #
def collect_ref() -> dict[str, dict]:
    from easy_tdx._df import (
        _add_minute_datetime,
        _merge_bar_datetime,
        _merge_txn_datetime,
        _to_df,
    )
    from easy_tdx.commands.security_bars import GetSecurityBarsCmd
    from easy_tdx.commands.company_info import GetCompanyInfoCategoryCmd
    from easy_tdx.commands.finance_info import GetFinanceInfoCmd
    from easy_tdx.commands.minute_time import (
        GetHistoryMinuteTimeDataCmd,
        GetMinuteTimeDataCmd,
    )
    from easy_tdx.commands.security_list import GetSecurityListCmd
    from easy_tdx.commands.security_quotes import GetSecurityQuotesCmd
    from easy_tdx.commands.transaction import (
        GetHistoryTransactionDataCmd,
        GetTransactionDataCmd,
    )
    from easy_tdx.commands.xdxr_info import GetXdxrInfoCmd
    from easy_tdx.models.enums import Market

    out: dict[str, dict] = {}

    body = fixture("security_bars")
    out["bars(day)"] = _dump(
        _merge_bar_datetime(
            _to_df(GetSecurityBarsCmd(Market.SH, "600000", 4, 0, 800).parse_response(body)),
            True,
        )
    )

    body = fixture("security_quotes")
    out["quotes"] = _dump(
        _to_df(GetSecurityQuotesCmd([(Market.SH, "600000")]).parse_response(body))
    )

    body = fixture("security_list")
    out["security_list"] = _dump(
        _to_df(GetSecurityListCmd(Market.SH, 0).parse_response(body))
    )

    body = fixture("finance_info")
    out["finance"] = _dump(
        _to_df(GetFinanceInfoCmd(Market.SH, "600000").parse_response(body))
    )

    body = fixture("xdxr_info")
    out["xdxr"] = _dump(_to_df(GetXdxrInfoCmd(Market.SH, "600000").parse_response(body)))

    body = fixture("history_minute_time")
    date = 20250108
    out["history_minute"] = _dump(
        _add_minute_datetime(
            _to_df(
                GetHistoryMinuteTimeDataCmd(Market.SH, "600000", date).parse_response(body)
            ),
            date,
        )
    )

    body = fixture("minute_time")
    out["minute_today"] = _dump(
        _add_minute_datetime(
            _to_df(GetMinuteTimeDataCmd(Market.SH, "600000").parse_response(body)), date
        )
    )

    body = fixture("transaction")
    out["transaction"] = _dump(
        _merge_txn_datetime(
            _to_df(GetTransactionDataCmd(Market.SH, "600000", 0, 800).parse_response(body)),
            date,
        )
    )

    body = fixture("history_transaction")
    out["history_transaction"] = _dump(
        _merge_txn_datetime(
            _to_df(
                GetHistoryTransactionDataCmd(Market.SH, "600000", date, 0, 800).parse_response(
                    body
                )
            ),
            date,
        )
    )

    body = fixture("company_info_category")
    out["company_category"] = _dump(
        _to_df(GetCompanyInfoCategoryCmd(Market.SH, "600000").parse_response(body))
    )

    return out


# --------------------------------------------------------------------------- #
# Rust 包装层
# --------------------------------------------------------------------------- #
def collect_rust() -> dict[str, dict]:
    from easy_tdx import (
        bars_df_from_bytes,
        company_info_category_df_from_bytes,
        finance_info_df_from_bytes,
        history_minute_time_df_from_bytes,
        history_transaction_data_df_from_bytes,
        minute_time_df_from_bytes,
        quotes_df_from_bytes,
        security_list_df_from_bytes,
        transaction_data_df_from_bytes,
        xdxr_info_df_from_bytes,
    )

    date = 20250108
    out: dict[str, dict] = {}

    body = fixture("security_bars")
    out["bars(day)"] = _dump(bars_df_from_bytes(body, 4))

    body = fixture("security_quotes")
    out["quotes"] = _dump(quotes_df_from_bytes(body))

    body = fixture("security_list")
    out["security_list"] = _dump(security_list_df_from_bytes(body, 1))

    body = fixture("finance_info")
    out["finance"] = _dump(finance_info_df_from_bytes(body))

    body = fixture("xdxr_info")
    out["xdxr"] = _dump(xdxr_info_df_from_bytes(body))

    body = fixture("history_minute_time")
    out["history_minute"] = _dump(history_minute_time_df_from_bytes(body, date))

    body = fixture("minute_time")
    out["minute_today"] = _dump(minute_time_df_from_bytes(body, date))

    body = fixture("transaction")
    out["transaction"] = _dump(transaction_data_df_from_bytes(body, date))

    body = fixture("history_transaction")
    out["history_transaction"] = _dump(history_transaction_data_df_from_bytes(body, date))

    body = fixture("company_info_category")
    out["company_category"] = _dump(company_info_category_df_from_bytes(body))

    return out


def _dump(df) -> dict:
    """DataFrame → 可 JSON 序列化的 {columns, rows}。"""
    columns = [str(c) for c in df.columns]
    rows = []
    for _, row in df.iterrows():
        rows.append([_jsonable(v) for v in row.tolist()])
    return {"columns": columns, "rows": rows}


def _jsonable(value):
    import pandas as pd

    if isinstance(value, pd.Timestamp):
        return value.strftime("%Y-%m-%d %H:%M:%S")
    if hasattr(value, "isoformat"):
        return value.isoformat()
    if isinstance(value, (int, float, str, bool)) or value is None:
        return value
    return str(value)


# --------------------------------------------------------------------------- #
def compare(ref_path: str, mine_path: str) -> int:
    ref = json.loads(Path(ref_path).read_text(encoding="utf-8"))
    mine = json.loads(Path(mine_path).read_text(encoding="utf-8"))

    failures: list[str] = []
    for name, ref_item in ref.items():
        my_item = mine.get(name)
        if my_item is None:
            failures.append(f"{name}: 缺少对应结果")
            continue
        if ref_item["columns"] != my_item["columns"]:
            failures.append(
                f"{name}: 列不一致\n  原: {ref_item['columns']}\n  新: {my_item['columns']}"
            )
            continue
        if len(ref_item["rows"]) != len(my_item["rows"]):
            failures.append(
                f"{name}: 行数不一致 {len(ref_item['rows'])} != {len(my_item['rows'])}"
            )
            continue
        for i, (a, b) in enumerate(zip(ref_item["rows"], my_item["rows"])):
            for col, x, y in zip(ref_item["columns"], a, b):
                if isinstance(x, (int, float)) and isinstance(y, (int, float)):
                    if abs(float(x) - float(y)) > 1e-6:
                        failures.append(f"{name}: 第 {i} 行 {col} 不一致 {x} != {y}")
                elif x != y:
                    failures.append(f"{name}: 第 {i} 行 {col} 不一致 {x!r} != {y!r}")
        print(f"{name}: 列={ref_item['columns']} 行数={len(ref_item['rows'])}")

    if failures:
        print("\n=== 不一致 ===")
        for f in failures:
            print(f)
        return 1
    print("\n全部一致")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--side", choices=["ref", "rust"])
    parser.add_argument("--out")
    parser.add_argument("--compare", nargs=2, metavar=("REF", "MINE"))
    args = parser.parse_args()

    if args.compare:
        return compare(*args.compare)

    data = collect_ref() if args.side == "ref" else collect_rust()
    if args.out:
        Path(args.out).write_text(
            json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8"
        )
    else:
        print(json.dumps(data, ensure_ascii=False, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
