"""示例脚本的静态校验。

保证 ``examples/`` 下的每个脚本：

1. 语法可编译；
2. ``from easy_tdx... import X`` 中的每个名字都真实存在；
3. 客户端方法调用（``client.get_xxx()``）在对应的客户端类上真实存在。
"""

from __future__ import annotations

import ast
import importlib
import unittest
from pathlib import Path

EXAMPLES = Path(__file__).resolve().parents[2] / "examples"

# 示例里用来接住客户端的变量名
_RECEIVER_NAMES = {"client", "c"}


def _client_members() -> set[str]:
    from easy_tdx import TdxClient
    from easy_tdx.cninfo import CninfoClient
    from easy_tdx.ex import ExTdxClient, MacExClient
    from easy_tdx.mac import MacClient
    from easy_tdx.sina import SinaClient

    members: set[str] = set()
    for cls in (
        TdxClient,
        ExTdxClient,
        MacClient,
        MacExClient,
        SinaClient,
        CninfoClient,
    ):
        members.update(n for n in dir(cls) if not n.startswith("_"))
    return members


class ExampleScriptTest(unittest.TestCase):
    def setUp(self):
        self.scripts = sorted(EXAMPLES.rglob("*.py"))
        if not self.scripts:
            self.skipTest("examples/ 目录为空")

    def test_examples_exist(self):
        self.assertGreaterEqual(len(self.scripts), 60)

    def test_scripts_compile(self):
        for path in self.scripts:
            with self.subTest(script=path.name):
                source = path.read_text(encoding="utf-8")
                compile(source, str(path), "exec")

    def test_imported_names_exist(self):
        for path in self.scripts:
            tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
            for node in ast.walk(tree):
                if not isinstance(node, ast.ImportFrom):
                    continue
                if node.module is None or not node.module.startswith("easy_tdx"):
                    continue
                mod = importlib.import_module(node.module)
                for alias in node.names:
                    if alias.name == "*":
                        continue
                    with self.subTest(script=path.name, name=alias.name):
                        self.assertTrue(
                            hasattr(mod, alias.name),
                            f"{path.name}: {node.module} 没有 {alias.name}",
                        )

    def test_client_methods_exist(self):
        members = _client_members()
        for path in self.scripts:
            tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
            for node in ast.walk(tree):
                if not isinstance(node, ast.Call):
                    continue
                func = node.func
                if not isinstance(func, ast.Attribute):
                    continue
                if not isinstance(func.value, ast.Name):
                    continue
                if func.value.id not in _RECEIVER_NAMES:
                    continue
                with self.subTest(script=path.name, method=func.attr):
                    self.assertIn(
                        func.attr,
                        members,
                        f"{path.name}: 客户端没有方法 {func.attr}",
                    )


if __name__ == "__main__":
    unittest.main()
