"""性能基准语料的回归测试。

``tests/fixtures/bench/`` 是真实服务器返回的响应 body（随仓库提交），
``expected.json`` 是原 Python 实现（PyPI ``easy-tdx``）解析同一批 body 的结果快照。

这里做两件事：

1. Rust 侧解析结果必须与原实现的快照逐字段一致——保证基准语料没有失真，
   也保证两侧比的是同一份工作量；
2. 基准脚本的离线 ``decode`` 阶段必须能在无网络、无原 Python 包的环境下跑通
   （CI 里只装 wheel 的场景）。
"""

from __future__ import annotations

import contextlib
import io
import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from scripts.bench_protocol import (  # noqa: E402
    PROTOCOLS,
    _df_parsers,
    decode,
    load_bodies,
)

BENCH_FIXTURES = ROOT / "tests" / "fixtures" / "bench"


class TestBenchCorpus(unittest.TestCase):
    """语料完整性与 Rust / 原实现的一致性。"""

    @classmethod
    def setUpClass(cls) -> None:
        cls.bodies = load_bodies(BENCH_FIXTURES)
        cls.expected = json.loads(
            (BENCH_FIXTURES / "expected.json").read_text(encoding="utf-8")
        )

    def test_all_protocols_have_a_sample(self) -> None:
        for name in PROTOCOLS:
            self.assertIn(name, self.bodies, f"缺少 {name} 的 body 样本")
            self.assertIn(name, self.expected, f"缺少 {name} 的快照")

    def test_rust_matches_reference_snapshot(self) -> None:
        parsers = _df_parsers("rust")
        for name in PROTOCOLS:
            with self.subTest(protocol=name):
                df = parsers[name](self.bodies[name])
                want = self.expected[name]
                self.assertEqual(int(len(df)), want["records"])
                self.assertEqual([str(c) for c in df.columns], want["columns"])
                rows = df.astype(str).values.tolist()
                self.assertEqual(rows[: len(want["head"])], want["head"])
                self.assertEqual(rows[-len(want["tail"]) :], want["tail"])


class TestBenchHarness(unittest.TestCase):
    """基准脚本自身可用（离线、不依赖原 Python 包）。"""

    def test_decode_stage_runs_offline(self) -> None:
        buffer = io.StringIO()
        with contextlib.redirect_stdout(buffer):
            result = decode("rust", iters=2, repeats=1, stage="decode")
        self.assertEqual(result["side"], "rust")
        self.assertEqual(result["mode"], "decode")
        for name in PROTOCOLS:
            self.assertIn(name, result["results"])
            self.assertGreater(result["results"][name]["us_per_call"], 0)


if __name__ == "__main__":
    unittest.main()
