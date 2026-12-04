"""``from_best_host`` 的节点挑选策略必须全局一致。

策略（见 :mod:`easy_tdx._hosts`）：

* 候选列表为空 → 抛 :class:`~easy_tdx.exceptions.TdxConnectionError`；
* 测速全部失败 → 回退到第一个候选（与参考实现一致）；
* 测速成功 → 选延迟最低的那台。

8 个 ``from_best_host``（同步 / 异步 × A 股 / ex / mac-ex / mac）都必须
遵守同一策略：这里用假 ``_core`` 模块把测速与「保存最佳主机」都拦下来，
再断言被选中的主机与被保存的主机。
"""

from __future__ import annotations

import unittest
from types import SimpleNamespace
from unittest import mock

from easy_tdx._hosts import select_best_host
from easy_tdx.client import AsyncTdxClient, TdxClient
from easy_tdx.exceptions import TdxConnectionError
from easy_tdx.ex.client import AsyncExTdxClient, AsyncMacExClient, ExTdxClient, MacExClient
from easy_tdx.mac.client import AsyncMacClient, MacClient

_HOST_A = "10.0.0.1"
_HOST_B = "10.0.0.2"


class _FakeCore:
    """替代 ``easy_tdx._core`` 的假模块：记录测速结果与保存的主机。"""

    def __init__(self, ranked: list[tuple[str, float]] | None = None) -> None:
        self.ranked = ranked or []
        self.saved: list[str] = []
        self.ping_calls: list[tuple[object, ...]] = []

    # --- 候选列表 / 配置 ------------------------------------------------- #
    def get_known_hosts(self) -> list[str]:
        return [_HOST_A, _HOST_B]

    def get_ex_hosts(self) -> list[str]:
        return [_HOST_A, _HOST_B]

    def get_mac_ex_hosts(self) -> list[str]:
        return [_HOST_A, _HOST_B]

    def get_mac_hosts(self) -> list[str]:
        return [_HOST_A, _HOST_B]

    def get_port(self) -> int:
        return 7709

    def get_timeout(self) -> float:
        return 15.0

    # --- 测速 ------------------------------------------------------------ #
    def _ping_all(self, hosts: object, port: object, timeout: object):
        self.ping_calls.append((hosts, port, timeout))
        return self.ranked

    # --- 保存最佳主机 ---------------------------------------------------- #
    def _save(self, host: str) -> None:
        self.saved.append(host)

    def namespace(self) -> SimpleNamespace:
        """构造可 patch 到 ``模块._core`` 上的命名空间。"""

        class _Pinger:
            @staticmethod
            def ping_all(hosts, port, timeout):
                return self._ping_all(hosts, port, timeout)

        return SimpleNamespace(
            ping_all=self._ping_all,
            ExTdxClient=_Pinger,
            PyAsyncExTdxClient=_Pinger,
            MacClient=_Pinger,
            PyAsyncMacClient=_Pinger,
            save_best_host=self._save,
            save_best_ex_host=self._save,
            save_best_mac_ex_host=self._save,
            get_known_hosts=self.get_known_hosts,
            get_ex_hosts=self.get_ex_hosts,
            get_mac_ex_hosts=self.get_mac_ex_hosts,
            get_mac_hosts=self.get_mac_hosts,
            get_port=self.get_port,
            get_timeout=self.get_timeout,
        )


#: (客户端类, 模块路径) —— 模块路径用于 patch 该模块引用的 ``_core``。
_CLIENTS = (
    (TdxClient, "easy_tdx.client"),
    (AsyncTdxClient, "easy_tdx.client"),
    (ExTdxClient, "easy_tdx.ex.client"),
    (AsyncExTdxClient, "easy_tdx.ex.client"),
    (MacExClient, "easy_tdx.ex.client"),
    (AsyncMacExClient, "easy_tdx.ex.client"),
    (MacClient, "easy_tdx.mac.client"),
    (AsyncMacClient, "easy_tdx.mac.client"),
)


class TestSelectBestHost(unittest.TestCase):
    """共享 helper 的行为。"""

    def test_picks_fastest(self):
        saved: list[str] = []
        best = select_best_host(
            [_HOST_A, _HOST_B], [(_HOST_B, 0.1), (_HOST_A, 0.2)], saved.append
        )
        self.assertEqual(best, _HOST_B)
        self.assertEqual(saved, [_HOST_B])

    def test_falls_back_to_first_candidate(self):
        saved: list[str] = []
        best = select_best_host([_HOST_A, _HOST_B], [], saved.append)
        self.assertEqual(best, _HOST_A)
        self.assertEqual(saved, [_HOST_A])

    def test_empty_candidates_raise(self):
        with self.assertRaises(TdxConnectionError):
            select_best_host([], [], lambda host: None)


class TestFromBestHostStrategy(unittest.TestCase):
    """8 个 ``from_best_host`` 的策略必须一致。"""

    def _run(self, cls, module: str, ranked, hosts=None):
        """跑一次 ``from_best_host``，返回 (假 _core, 构造实参)。"""
        fake = _FakeCore(ranked)
        with mock.patch(f"{module}._core", fake.namespace()):
            with mock.patch.object(cls, "__init__", return_value=None) as init:
                cls.from_best_host(hosts=hosts)
        return fake, init.call_args

    def test_all_clients_fall_back_to_first_candidate(self):
        for cls, module in _CLIENTS:
            with self.subTest(client=cls.__name__):
                fake, call = self._run(cls, module, ranked=[], hosts=[_HOST_A, _HOST_B])
                self.assertEqual(fake.saved, [_HOST_A], "应回退到第一个候选")
                passed = list(call.args) + list(call.kwargs.values())
                self.assertIn(_HOST_A, passed, "客户端应连接到回退后的主机")

    def test_all_clients_pick_fastest(self):
        for cls, module in _CLIENTS:
            with self.subTest(client=cls.__name__):
                fake, call = self._run(
                    cls, module, ranked=[(_HOST_B, 0.1), (_HOST_A, 0.2)], hosts=[_HOST_A, _HOST_B]
                )
                self.assertEqual(fake.saved, [_HOST_B], "应选延迟最低的节点")
                passed = list(call.args) + list(call.kwargs.values())
                self.assertIn(_HOST_B, passed)

    def test_all_clients_raise_on_empty_candidates(self):
        for cls, module in _CLIENTS:
            with self.subTest(client=cls.__name__):
                fake = _FakeCore([])
                with mock.patch(f"{module}._core", fake.namespace()):
                    with mock.patch.object(cls, "__init__", return_value=None):
                        with self.assertRaises(TdxConnectionError):
                            cls.from_best_host(hosts=[])

    def test_default_candidates_are_used_when_hosts_is_none(self):
        """``hosts=None`` 时用配置里的候选列表（假 _core 返回两个候选）。"""
        for cls, module in _CLIENTS:
            with self.subTest(client=cls.__name__):
                fake, call = self._run(cls, module, ranked=[], hosts=None)
                self.assertEqual(fake.saved, [_HOST_A], "应回退到配置候选的第一个")
                passed = list(call.args) + list(call.kwargs.values())
                self.assertIn(_HOST_A, passed)


if __name__ == "__main__":
    unittest.main()
