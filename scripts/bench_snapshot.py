"""从原 Python 实现（site-packages easy-tdx）导出语料快照，用于 Rust 侧回归比对。

用法（ref 侧进程）：
    python scripts/bench_protocol.py snapshot --out tests/fixtures/bench/expected.json
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from bench_protocol import PROTOCOLS, _df_parsers, load_bodies  # noqa: E402


def main() -> int:
    out_path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(
        "tests/fixtures/bench/expected.json"
    )
    bodies = load_bodies()
    parsers = _df_parsers("ref")

    snapshot: dict[str, dict] = {}
    for name in PROTOCOLS:
        df = parsers[name](bodies[name])
        snapshot[name] = {
            "records": int(len(df)),
            "columns": [str(c) for c in df.columns],
            "head": df.head(2).astype(str).values.tolist(),
            "tail": df.tail(1).astype(str).values.tolist(),
        }
        print(f"{name}: {len(df)} 条")

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(
        json.dumps(snapshot, ensure_ascii=False, indent=1), encoding="utf-8"
    )
    print(f"写入 {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
