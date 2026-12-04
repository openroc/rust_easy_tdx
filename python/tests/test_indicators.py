"""指标层回归测试：用黄金值守住 ``indicator.py`` / ``MyTT.py`` 的数值。

``indicator.py`` 与 ``MyTT.py`` 在本项目里与参考实现逐字节相同，正常情况下
数值必然一致；这份测试的作用是**防回归**——一旦有人改动指标公式、默认参数
或注册表，这里会立刻报出来。

黄金值由参考实现一侧生成（``scripts/gen_indicator_golden.py``），因此 CI
不需要安装参考实现也能跑。
"""

from __future__ import annotations

import importlib.util
import json
import unittest
import warnings
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
GOLDEN = Path(__file__).resolve().parent / "indicator_golden.json"


def _load_synthetic_module():
    """加载 ``scripts/compare_indicators.py`` 里的合成 K 线生成器。"""
    path = REPO / "scripts" / "compare_indicators.py"
    spec = importlib.util.spec_from_file_location("_compare_indicators", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class IndicatorGoldenTest(unittest.TestCase):
    """逐指标比对最后一行的黄金值。"""

    @classmethod
    def setUpClass(cls):
        cls.golden = json.loads(GOLDEN.read_text(encoding="utf-8"))
        cls.synthetic = _load_synthetic_module()
        cls.df = cls.synthetic.synthetic_bars()

    def test_registry_matches_golden(self):
        from easy_tdx.indicator import list_indicators

        self.assertEqual(list_indicators(), self.golden["registry"])

    def test_every_indicator_matches_golden_values(self):
        from easy_tdx.indicator import compute_indicators

        for name, expected in self.golden["indicators"].items():
            with self.subTest(indicator=name):
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore")
                    result = compute_indicators(self.df, [name])
                row = result.iloc[-1]
                for col, want in expected.items():
                    got = row[col]
                    if want is None:
                        self.assertNotEqual(got, got, f"{name}.{col} 期望 NaN，实际 {got!r}")
                        continue
                    self.assertAlmostEqual(
                        float(got),
                        float(want),
                        places=6,
                        msg=f"{name}.{col} 与黄金值不一致：{got!r} != {want!r}",
                    )

    def test_indicator_columns_are_stable(self):
        """指标输出列名固定（DataFrame schema 不能漂移）。"""
        from easy_tdx.indicator import compute_indicators

        for name, expected in self.golden["indicators"].items():
            with self.subTest(indicator=name):
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore")
                    result = compute_indicators(self.df, [name])
                self.assertEqual(
                    {c for c in result.columns if c not in ("date", "datetime")},
                    set(expected.keys()),
                )


if __name__ == "__main__":
    unittest.main()
