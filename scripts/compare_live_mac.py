"""实盘对比：MAC 协议与 easy_tdx 原实现的结果。

分两步运行（两个包同名 `easy_tdx`，需分别在不同进程里导入）::

    set PYTHONPATH=<easy_tdx>/src
    python scripts/compare_live_mac.py --side ref --out ref.json
    set PYTHONPATH=<rust-easy-tdx>/python
    python scripts/compare_live_mac.py --side rust --out rust.json
    python scripts/compare_live_mac.py --compare ref.json rust.json

注意：部分 MAC 命令在服务器上会超时（chart_sampling / goods_list），原实现同样
超时；脚本对每个命令单独捕获异常，把异常类型名一并纳入对比。
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

HOST = "121.36.248.138"
PORT = 7709
TIMEOUT = 10.0

MARKET = 1  # 上海
CODE = "600000"


def _dump(df: Any) -> Any:
    """DataFrame → 可 JSON 序列化的 {columns, rows}。"""
    if df is None:
        return None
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


def _call(fn, *args, **kwargs) -> Any:
    """执行一次请求；异常时返回 {"__error__": 类型名}。"""
    try:
        return _dump(fn(*args, **kwargs))
    except Exception as exc:  # noqa: BLE001 - 对比脚本需要记录失败原因
        return {"__error__": type(exc).__name__}


def collect_ref() -> dict:
    from easy_tdx.mac.client import MacClient
    from easy_tdx.mac.enums import BoardType, Period

    out: dict = {}
    with MacClient(HOST, PORT, TIMEOUT) as c:
        out["stock_quotes"] = _call(c.get_stock_quotes, [(MARKET, CODE)])
        out["stock_kline"] = _call(
            c.get_stock_kline, MARKET, CODE, Period.DAILY, 0, 30
        )
        out["tick_chart"] = _call(c.get_tick_chart, MARKET, CODE)
        out["transactions"] = _call(c.get_transactions, MARKET, CODE, 50)
        out["symbol_info"] = _call(c.get_symbol_info, MARKET, CODE)
        out["board_list"] = _call(c.get_board_list, BoardType.ALL, 20)
        out["capital_flow"] = _call(c.get_capital_flow, MARKET, CODE)
        out["auction"] = _call(c.get_auction, MARKET, CODE)
        out["unusual"] = _call(c.get_unusual, MARKET, 0, 20)
        out["server_info"] = _call(c.get_server_info)
        out["goods_list"] = _call(c.get_goods_list, 31, 0, 5)
    return out


def collect_rust() -> dict:
    from easy_tdx.mac import BoardType, MacClient, Period

    out: dict = {}
    with MacClient(HOST, PORT, TIMEOUT) as c:
        out["stock_quotes"] = _call(c.get_stock_quotes, [(MARKET, CODE)])
        out["stock_kline"] = _call(
            c.get_stock_kline, MARKET, CODE, Period.DAILY, 0, 30
        )
        out["tick_chart"] = _call(c.get_tick_chart, MARKET, CODE)
        out["transactions"] = _call(c.get_transactions, MARKET, CODE, 50)
        out["symbol_info"] = _call(c.get_symbol_info, MARKET, CODE)
        out["board_list"] = _call(c.get_board_list, BoardType.ALL, 20)
        out["capital_flow"] = _call(c.get_capital_flow, MARKET, CODE)
        out["auction"] = _call(c.get_auction, MARKET, CODE)
        out["unusual"] = _call(c.get_unusual, MARKET, 0, 20)
        out["server_info"] = _call(c.get_server_info)
        out["goods_list"] = _call(c.get_goods_list, 31, 0, 5)
    return out


def _summary(value: Any) -> str:
    if isinstance(value, dict):
        if "__error__" in value:
            return f"异常 {value['__error__']}"
        return f"{len(value.get('rows', []))} 行 / {len(value.get('columns', []))} 列"
    return str(value)


def compare(ref_path: str, mine_path: str) -> int:
    ref = json.loads(Path(ref_path).read_text(encoding="utf-8"))
    mine = json.loads(Path(mine_path).read_text(encoding="utf-8"))

    failures: list[str] = []
    for name, ref_item in ref.items():
        my_item = mine.get(name)
        if my_item is None:
            failures.append(f"{name}: 缺少对应结果")
            continue
        if ref_item != my_item:
            failures.append(
                f"{name}: 不一致\n  原: {json.dumps(ref_item, ensure_ascii=False)[:600]}"
                f"\n  新: {json.dumps(my_item, ensure_ascii=False)[:600]}"
            )
        else:
            print(f"{name}: 一致 ({_summary(ref_item)})")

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
