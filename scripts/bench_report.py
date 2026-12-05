"""从 bench/results/*.json 生成性能对比 markdown 表格。

用法::

    python scripts/bench_report.py            # 打印全部三张表
    python scripts/bench_report.py --markdown  # 输出可直接粘进文档的 markdown
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RESULTS = ROOT / "bench" / "results"


def _load(name: str) -> dict:
    return json.loads((RESULTS / name).read_text(encoding="utf-8"))


def decode_table(ref_file: str, rust_file: str) -> str:
    ref = _load(ref_file)["results"]
    rust = _load(rust_file)["results"]
    lines = [
        "| 协议 | 记录数 | 响应字节 | 原 Python | Rust | 加速 | 原 Python 吞吐 | Rust 吞吐 |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, a in ref.items():
        b = rust.get(name)
        if not b:
            continue
        ratio = a["us_per_call"] / b["us_per_call"]
        lines.append(
            f"| `{name}` | {a['records']} | {a['bytes']} B | "
            f"{a['us_per_call']:.1f} us | {b['us_per_call']:.1f} us | "
            f"**{ratio:.1f}x** | {a['records_per_sec']:,.0f} rec/s | "
            f"{b['records_per_sec']:,.0f} rec/s |"
        )
    return "\n".join(lines)


def live_table(ref_file: str, rust_file: str) -> str:
    ref = _load(ref_file)["results"]
    rust = _load(rust_file)["results"]
    lines = [
        "| 协议 | 原 Python 中位 | Rust 中位 | 加速 | 原 Python 最小 / P90 | Rust 最小 / P90 |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, a in ref.items():
        b = rust.get(name)
        if not b:
            continue
        ratio = a["median_ms"] / b["median_ms"]
        lines.append(
            f"| `{name}` | {a['median_ms']:.1f} ms | {b['median_ms']:.1f} ms | "
            f"**{ratio:.2f}x** | {a['min_ms']:.1f} / {a['p90_ms']:.1f} ms | "
            f"{b['min_ms']:.1f} / {b['p90_ms']:.1f} ms |"
        )
    return "\n".join(lines)


def main() -> int:
    print("### decode\n")
    print(decode_table("ref.json", "rust.json"))
    print("\n### df\n")
    print(decode_table("ref_df.json", "rust_df.json"))
    print("\n### live\n")
    print(live_table("ref_live.json", "rust_live.json"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
