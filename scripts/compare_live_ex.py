"""实盘对比：扩展行情（ex 协议，端口 7727）与 easy_tdx 原实现的结果。

分两步运行（两个包同名 `easy_tdx`，需分别在不同进程里导入）::

    set PYTHONPATH=<easy_tdx>/src
    python scripts/compare_live_ex.py --side ref --out ref.json
    set PYTHONPATH=<rust-easy-tdx>/python
    python scripts/compare_live_ex.py --side rust --out rust.json
    python scripts/compare_live_ex.py --compare ref.json rust.json

注意：扩展行情服务器要求连接后先发一次登录命令（msg 0x2454），未登录的会话里
只有 ``get_instrument_count`` 会得到应答。原实现没有发登录，因此除
``get_instrument_count`` 外的命令原实现会一直超时；本项目在连接阶段自动登录，
所以对比结果里"原实现超时、新实现成功"属于预期的功能改进，不算不一致。
"""

from __future__ import annotations

import argparse
import json
import sys
from dataclasses import asdict, is_dataclass
from pathlib import Path
from typing import Any

HOST = "112.74.214.43"
PORT = 7727
TIMEOUT = 10.0

MARKET = 31  # 香港主板
CODE = "00700"
CATEGORY = 3  # 期货类别（用于 quote_list）
DATE = 20250108


def _plain(value: Any) -> Any:
    """把 dataclass / 嵌套结构转成可 JSON 序列化的形式。"""
    if is_dataclass(value) and not isinstance(value, type):
        return {k: _plain(v) for k, v in asdict(value).items() if not k.startswith("_")}
    if isinstance(value, dict):
        return {k: _plain(v) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return [_plain(v) for v in value]
    if hasattr(value, "strftime"):
        return value.strftime("%Y-%m-%d %H:%M:%S")
    if isinstance(value, (int, float, str, bool)) or value is None:
        return value
    return str(value)


def _call(fn, *args, **kwargs) -> Any:
    """执行一次请求；异常时返回 {"__error__": 类型名}。"""
    try:
        return _plain(fn(*args, **kwargs))
    except Exception as exc:  # noqa: BLE001 - 对比脚本需要记录失败原因
        return {"__error__": type(exc).__name__}


def collect_ref() -> dict:
    from easy_tdx.ex.client import ExTdxClient

    out: dict = {}
    with ExTdxClient(HOST, PORT, TIMEOUT) as c:
        out["instrument_count"] = _call(c.get_instrument_count)
        out["markets"] = _call(c.get_markets)
        out["instrument_info"] = _call(c.get_instrument_info, 0, 5)
        out["instrument_quote"] = _call(c.get_instrument_quote, MARKET, CODE)
        out["instrument_quote_list"] = _call(
            c.get_instrument_quote_list, MARKET, CATEGORY, 0, 5
        )
        out["instrument_bars"] = _call(c.get_instrument_bars, 9, MARKET, CODE, 0, 5)
        out["history_bars_range"] = _call(
            c.get_history_instrument_bars_range, MARKET, CODE, DATE, DATE
        )
        out["minute_time"] = _call(c.get_minute_time_data, MARKET, CODE)
        out["history_minute_time"] = _call(
            c.get_history_minute_time_data, MARKET, CODE, DATE
        )
        out["transaction"] = _call(c.get_transaction_data, MARKET, CODE, 0, 5)
        out["history_transaction"] = _call(
            c.get_history_transaction_data, MARKET, CODE, DATE, 0, 5
        )
    return out


def collect_rust() -> dict:
    from easy_tdx.ex import ExTdxClient

    out: dict = {}
    with ExTdxClient(HOST, PORT, TIMEOUT) as c:
        out["instrument_count"] = _call(c.get_instrument_count)
        out["markets"] = _call(c.get_markets)
        out["instrument_info"] = _call(c.get_instrument_info, 0, 5)
        out["instrument_quote"] = _call(c.get_instrument_quote, MARKET, CODE)
        out["instrument_quote_list"] = _call(
            c.get_instrument_quote_list, MARKET, CATEGORY, 0, 5
        )
        out["instrument_bars"] = _call(c.get_instrument_bars, 9, MARKET, CODE, 0, 5)
        out["history_bars_range"] = _call(
            c.get_history_instrument_bars_range, MARKET, CODE, DATE, DATE
        )
        out["minute_time"] = _call(c.get_minute_time_data, MARKET, CODE)
        out["history_minute_time"] = _call(
            c.get_history_minute_time_data, MARKET, CODE, DATE
        )
        out["transaction"] = _call(c.get_transaction_data, MARKET, CODE, 0, 5)
        out["history_transaction"] = _call(
            c.get_history_transaction_data, MARKET, CODE, DATE, 0, 5
        )
    return out


def _is_error(value: Any) -> bool:
    return isinstance(value, dict) and "__error__" in value


def compare(ref_path: str, mine_path: str) -> int:
    ref = json.loads(Path(ref_path).read_text(encoding="utf-8"))
    mine = json.loads(Path(mine_path).read_text(encoding="utf-8"))

    failures: list[str] = []
    improved: list[str] = []
    for name, ref_item in ref.items():
        my_item = mine.get(name)
        if my_item is None:
            failures.append(f"{name}: 缺少对应结果")
            continue
        if ref_item == my_item:
            print(f"{name}: 一致 ({_summary(ref_item)})")
        elif _is_error(ref_item) and not _is_error(my_item):
            # 原实现没有发登录命令，服务器不应答；本实现登录后可以正常取数。
            improved.append(name)
            print(
                f"{name}: 新实现可用（原实现 {ref_item['__error__']}，"
                f"新实现 {_summary(my_item)}）"
            )
        else:
            failures.append(
                f"{name}: 不一致\n  原: {json.dumps(ref_item, ensure_ascii=False)[:400]}"
                f"\n  新: {json.dumps(my_item, ensure_ascii=False)[:400]}"
            )

    if improved:
        print(f"\n提示：{len(improved)} 条命令原实现因缺少登录而不可用，新实现已修复")
    if failures:
        print("\n=== 不一致 ===")
        for f in failures:
            print(f)
        return 1
    print("\n全部一致")
    return 0


def _summary(value: Any) -> str:
    if isinstance(value, list):
        return f"{len(value)} 条"
    if isinstance(value, dict):
        if "__error__" in value:
            return f"异常 {value['__error__']}"
        return f"{len(value)} 字段"
    return str(value)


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
