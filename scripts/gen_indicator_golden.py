"""生成指标层的黄金值（golden values），供 python/tests/test_indicators.py 使用。

在参考实现一侧运行，把结果写进 JSON；测试里硬编码这份数据，
这样 CI 不需要安装参考实现也能守住指标数值。

    set PYTHONPATH=<easy_tdx>/src
    python scripts/gen_indicator_golden.py --out python/tests/indicator_golden.json
"""

from __future__ import annotations

import argparse
import json
import sys
import warnings
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))

from compare_indicators import SYNTHETIC_ROWS, synthetic_bars  # noqa: E402


def collect() -> dict:
    from easy_tdx.indicator import compute_indicators, list_indicators

    df = synthetic_bars()
    out: dict = {"rows": SYNTHETIC_ROWS, "registry": list_indicators(), "indicators": {}}
    for spec in list_indicators():
        name = spec["name"]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            result = compute_indicators(df, [name])
        row = result.iloc[-1]
        out["indicators"][name] = {
            col: (None if _isnan(row[col]) else round(float(row[col]), 6))
            for col in result.columns
            if col not in ("date", "datetime")
        }
    return out


def _isnan(value) -> bool:
    try:
        return value != value  # NaN 自比较不相等
    except Exception:  # noqa: BLE001
        return False


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    args = parser.parse_args()

    data = collect()
    Path(args.out).write_text(
        json.dumps(data, ensure_ascii=False, indent=1, sort_keys=True), encoding="utf-8"
    )
    print(f"已写入 {args.out}（{len(data['indicators'])} 个指标）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
