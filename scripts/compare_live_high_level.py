"""实盘对比：高层 API 与 easy_tdx 原实现的结果。

分两步运行（两个包同名 `easy_tdx`，需分别在不同进程里导入）::

    set PYTHONPATH=<easy_tdx>/src
    python scripts/compare_live_high_level.py --side ref --out ref.json
    set PYTHONPATH=<rust-easy-tdx>/python
    python scripts/compare_live_high_level.py --side rust --out rust.json
    python scripts/compare_live_high_level.py --compare ref.json rust.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

HOST = "110.41.147.114"
PORT = 7709
TIMEOUT = 10.0

MARKET = 1  # SH
CODE = "600000"
DATE = 20250108


def _dump(df) -> dict:
    columns = [str(c) for c in df.columns]
    rows = []
    for _, row in df.iterrows():
        values = []
        for v in row.tolist():
            if hasattr(v, "strftime"):
                values.append(v.strftime("%Y-%m-%d %H:%M:%S"))
            elif isinstance(v, (int, float, str, bool)) or v is None:
                values.append(v)
            else:
                values.append(str(v))
        rows.append(values)
    return {"columns": columns, "rows": rows}


def collect_ref() -> dict:
    import easy_tdx.transport.sync as sync
    from easy_tdx.commands.setup import SETUP_CMD1, SETUP_CMD2

    sync.SETUP_COMMANDS = (SETUP_CMD1, SETUP_CMD2)

    from easy_tdx.client import TdxClient
    from easy_tdx.models.enums import Market

    out: dict = {}
    with TdxClient(HOST, PORT, TIMEOUT) as c:
        out["security_list_all"] = _dump(c.get_security_list_all(pages=1))
        out["market_stat"] = _dump(c.get_market_stat())
        out["price_limits"] = {
            "value": list(c.get_price_limits(Market.SH, CODE, "浦发银行", 10.0))
        }
        out["fund_flow"] = _dump(c.get_fund_flow(Market.SH, CODE))
        out["history_fund_flow"] = _dump(
            c.get_history_fund_flow(Market.SH, CODE, 0, 3)
        )
        out["block_info"] = _dump(c.get_block_info("block_zs.dat"))
        report = c.get_report_file("tdxhy.cfg")
        out["report_file"] = {"md5": hashlib.md5(report).hexdigest(), "size": len(report)}
    return out


def collect_rust() -> dict:
    from easy_tdx import TdxClient
    from easy_tdx.models.enums import Market

    out: dict = {}
    with TdxClient(HOST, PORT, TIMEOUT) as c:
        out["security_list_all"] = _dump(c.get_security_list_all(pages=1))
        out["market_stat"] = _dump(c.get_market_stat())
        out["price_limits"] = {
            "value": list(c.get_price_limits(Market.SH, CODE, "浦发银行", 10.0))
        }
        out["fund_flow"] = _dump(c.get_fund_flow(Market.SH, CODE))
        out["history_fund_flow"] = _dump(
            c.get_history_fund_flow(Market.SH, CODE, 0, 3)
        )
        out["block_info"] = _dump(c.get_block_info("block_zs.dat"))
        report = c.get_report_file("tdxhy.cfg")
        out["report_file"] = {"md5": hashlib.md5(report).hexdigest(), "size": len(report)}
    return out


def compare(ref_path: str, mine_path: str) -> int:
    ref = json.loads(Path(ref_path).read_text(encoding="utf-8"))
    mine = json.loads(Path(mine_path).read_text(encoding="utf-8"))

    failures: list[str] = []
    for name, ref_item in ref.items():
        my_item = mine.get(name)
        if my_item is None:
            failures.append(f"{name}: 缺少对应结果")
            continue

        if "columns" in ref_item:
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
                            failures.append(
                                f"{name}: 第 {i} 行 {col} 不一致 {x} != {y}"
                            )
                    elif x != y:
                        failures.append(f"{name}: 第 {i} 行 {col} 不一致 {x!r} != {y!r}")
            print(f"{name}: 列={ref_item['columns']} 行数={len(ref_item['rows'])}")
        else:
            if ref_item != my_item:
                failures.append(f"{name}: 不一致\n  原: {ref_item}\n  新: {my_item}")
            else:
                print(f"{name}: {ref_item}")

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
