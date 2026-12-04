"""对比 Rust 包装层与 easy_tdx 原实现的技术指标数值。

两个包同名 `easy_tdx`，需要分别在不同进程里导入::

    set PYTHONPATH=<easy_tdx>/src
    python scripts/compare_indicators.py --side ref  --out ref.json
    set PYTHONPATH=<rust-easy-tdx>/python
    python scripts/compare_indicators.py --side rust --out rust.json
    python scripts/compare_indicators.py --compare ref.json rust.json

脚本比对两段输入：

* ``fixture``：用固定响应字节解码出来的真实 K 线（参考实现走 ``_df``，
  本项目走 Rust 扩展）——守住「解码 → DataFrame → 指标」整条链路；
* ``synthetic``：两侧用同一份确定性公式生成的 300 根 K 线——让 EMA / MA
  类指标真正收敛，比对才有意义（真实样本只有 5 根，EMA 还在预热）。

指标层的代码本项目与参考实现逐字节相同，正常情况下必然一致；这条脚本的
作用是**防回归**：一旦有人改动 ``indicator.py`` / ``MyTT.py`` 或 DataFrame
列，这里会立刻报出来。
"""

from __future__ import annotations

import argparse
import json
import math
import sys
import warnings
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "tests" / "fixtures"

#: 浮点比较容差（绝对误差）。
TOL = 1e-9

#: 合成 K 线的长度（够 EMA 收敛）。
SYNTHETIC_ROWS = 300


def fixture(name: str) -> bytes:
    return bytes.fromhex((FIXTURES / f"{name}.hex").read_text().strip())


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


def synthetic_bars(n: int = SYNTHETIC_ROWS):
    """两侧共用的确定性 K 线（纯公式，不用随机数，保证逐位一致）。"""
    import pandas as pd

    rows = []
    for i in range(n):
        base = 10 + (i % 20) * 0.3 + ((i * 7) % 11) * 0.05
        rows.append(
            {
                "date": pd.Timestamp("2024-01-01") + pd.Timedelta(days=i),
                "open": base,
                "close": base + ((i * 3) % 7) * 0.02 - 0.05,
                "high": base + 0.15,
                "low": base - 0.15,
                "vol": 1000 + (i % 37) * 13,
                "amount": 10000 + (i % 53) * 271,
            }
        )
    return pd.DataFrame(rows)


def _collect(df) -> dict:
    """在给定 K 线 DataFrame 上逐个计算全部已注册指标。"""
    from easy_tdx.indicator import compute_indicators, list_indicators

    out: dict = {}
    for spec in list_indicators():
        name = spec["name"]
        try:
            with warnings.catch_warnings():
                # 行数不足时指标层会警告（EMA 预热），两侧都会警告，不影响比对。
                warnings.simplefilter("ignore")
                result = compute_indicators(df, [name])
        except Exception as exc:  # noqa: BLE001 - 指标自身报错也要两边一致
            out[name] = {"error": f"{type(exc).__name__}: {exc}"}
            continue
        out[name] = _dump(result)
    return out


def _registry() -> list[dict]:
    from easy_tdx.indicator import list_indicators

    return list_indicators()


# --------------------------------------------------------------------------- #
# 参考实现（easy_tdx 原包）
# --------------------------------------------------------------------------- #
def collect_ref() -> dict:
    from easy_tdx._df import _merge_bar_datetime, _to_df
    from easy_tdx.commands.security_bars import GetSecurityBarsCmd
    from easy_tdx.models.enums import Market

    body = fixture("security_bars")
    df = _merge_bar_datetime(
        _to_df(GetSecurityBarsCmd(Market.SH, "600000", 4, 0, 800).parse_response(body)),
        True,
    )
    return {
        "registry": _registry(),
        "fixture": _collect(df),
        "synthetic": _collect(synthetic_bars()),
    }


# --------------------------------------------------------------------------- #
# Rust 包装层
# --------------------------------------------------------------------------- #
def collect_rust() -> dict:
    from easy_tdx import bars_df_from_bytes

    df = bars_df_from_bytes(fixture("security_bars"), 4)
    return {
        "registry": _registry(),
        "fixture": _collect(df),
        "synthetic": _collect(synthetic_bars()),
    }


# --------------------------------------------------------------------------- #
def _equal(a, b) -> bool:
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        a_f, b_f = float(a), float(b)
        if math.isnan(a_f) or math.isnan(b_f):
            return math.isnan(a_f) and math.isnan(b_f)
        return abs(a_f - b_f) <= TOL
    return a == b


def _compare_section(name: str, ref: dict, mine: dict, failures: list[str]) -> None:
    for ind_name, ref_item in ref.items():
        my_item = mine.get(ind_name)
        if my_item is None:
            failures.append(f"{name}/{ind_name}: 本项目缺少该指标的输出")
            continue
        if ("error" in ref_item) != ("error" in my_item):
            failures.append(
                f"{name}/{ind_name}: 一边报错一边不报错 "
                f"ref={ref_item.get('error')} rust={my_item.get('error')}"
            )
            continue
        if "error" in ref_item:
            if ref_item["error"] != my_item["error"]:
                failures.append(
                    f"{name}/{ind_name}: 报错信息不一致 "
                    f"{ref_item['error']} != {my_item['error']}"
                )
            continue
        if ref_item["columns"] != my_item["columns"]:
            failures.append(
                f"{name}/{ind_name}: 列不一致\n"
                f"  原: {ref_item['columns']}\n  新: {my_item['columns']}"
            )
            continue
        if len(ref_item["rows"]) != len(my_item["rows"]):
            failures.append(
                f"{name}/{ind_name}: 行数不一致 "
                f"{len(ref_item['rows'])} != {len(my_item['rows'])}"
            )
            continue
        for i, (a, b) in enumerate(zip(ref_item["rows"], my_item["rows"])):
            for col, x, y in zip(ref_item["columns"], a, b):
                if not _equal(x, y):
                    failures.append(
                        f"{name}/{ind_name}: 第 {i} 行 {col} 不一致 {x!r} != {y!r}"
                    )


def compare(ref_path: str, mine_path: str) -> int:
    ref = json.loads(Path(ref_path).read_text(encoding="utf-8"))
    mine = json.loads(Path(mine_path).read_text(encoding="utf-8"))

    failures: list[str] = []

    # 1) 指标注册表（名称 / 输入 / 输出 / 默认参数）
    if ref.get("registry") != mine.get("registry"):
        failures.append("指标注册表不一致（名称、输入、输出或默认参数有差异）")
        ref_names = {s["name"] for s in ref.get("registry", [])}
        my_names = {s["name"] for s in mine.get("registry", [])}
        if ref_names - my_names:
            failures.append(f"  本项目缺少指标: {sorted(ref_names - my_names)}")
        if my_names - ref_names:
            failures.append(f"  本项目多出指标: {sorted(my_names - ref_names)}")
        for r, m in zip(ref.get("registry", []), mine.get("registry", [])):
            if r != m and r["name"] == m["name"]:
                failures.append(f"  {r['name']}: 元数据不一致 {r} != {m}")

    # 2) 每个指标在两段输入上的输出
    for section in ("fixture", "synthetic"):
        ref_sec = ref.get(section, {})
        my_sec = mine.get(section, {})
        _compare_section(section, ref_sec, my_sec, failures)

    total = sum(len(ref.get(s, {})) for s in ("fixture", "synthetic"))
    print(f"指标数量: {len(ref.get('registry', []))}，比对项: {total}")
    if failures:
        print("\n=== 不一致 ===")
        for f in failures:
            print(f)
        return 1
    print("全部一致")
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
