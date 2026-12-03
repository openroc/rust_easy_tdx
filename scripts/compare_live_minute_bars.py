"""实盘对比：分钟级 K 线的 DataFrame schema/取值（Rust vs easy_tdx 原实现）。

分钟级 K 线的时间字段编码与日线不同（zipday/tminutes），离线 fixture 只覆盖
日线，因此这里实盘各取一份 1 分钟 K 线再比对。

    set PYTHONPATH=<easy_tdx>/src
    python scripts/compare_live_minute_bars.py --side ref --out ref.json
    set PYTHONPATH=<rust-easy-tdx>/python
    python scripts/compare_live_minute_bars.py --side rust --out rust.json
    python scripts/compare_live_minute_bars.py --compare ref.json rust.json
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

HOST = "110.41.147.114"
PORT = 7709
CATEGORY = 7  # MIN_1
CODE = "600000"
MARKET = 1  # SH
COUNT = 20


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
    from easy_tdx._df import _merge_bar_datetime, _to_df
    from easy_tdx.commands.security_bars import GetSecurityBarsCmd
    from easy_tdx.commands.setup import SETUP_CMD1, SETUP_CMD2
    from easy_tdx.models.enums import Market

    sync.SETUP_COMMANDS = (SETUP_CMD1, SETUP_CMD2)
    with sync.TdxConnection(HOST, PORT, 10.0) as conn:
        bars = conn.execute(
            GetSecurityBarsCmd(Market.SH, CODE, CATEGORY, 0, COUNT)
        )
    df = _merge_bar_datetime(_to_df(bars), False)
    return {"minute_bars": _dump(df)}


def collect_rust() -> dict:
    from easy_tdx import TdxClient

    with TdxClient(HOST, PORT, 10.0) as client:
        df = client.get_security_bars(MARKET, CODE, CATEGORY, 0, COUNT)
    return {"minute_bars": _dump(df)}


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
