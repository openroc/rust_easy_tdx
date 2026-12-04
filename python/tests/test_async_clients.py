"""G 批回归测试：异步客户端（asyncio 薄封装层）。

覆盖的用例：

* 异步客户端的公开方法都是协程，``from_best_host`` / ``ping_all`` 保持同步
  （与参考实现一致：节点测速本身就是阻塞调用）；
* 异步客户端能正常完成握手并拿到数据（本地 mock 服务器，独立进程）；
* ``async with`` 上下文管理器退出后连接被关闭；
* 同一客户端的并发调用在连接内串行执行（结果都正确）；
* 统一客户端按方法名路由到 A 股 / 扩展市场子客户端。
"""

from __future__ import annotations

import asyncio
import inspect
import os
import subprocess
import sys
import unittest

from easy_tdx.client import AsyncTdxClient, TdxClient
from easy_tdx.ex.client import AsyncExTdxClient, AsyncMacExClient
from easy_tdx.mac.client import AsyncMacClient
from easy_tdx.models import Market
from easy_tdx.unified import AsyncUnifiedTdxClient, UnifiedTdxClient

_MOCK_SERVER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "_mock_tdx_server.py")

#: mock 服务器返回的 security_count。
_EXPECTED_COUNT = 26885


class _MockServer:
    """启动独立进程里的 mock 行情服务器。"""

    def __init__(self, mode: str):
        self.proc = subprocess.Popen(
            [sys.executable, _MOCK_SERVER, mode],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        line = self.proc.stdout.readline()
        if not line.startswith("PORT"):
            raise RuntimeError(f"mock 服务器启动失败: {line!r}")
        self.port = int(line.split()[1])

    def close(self) -> None:
        try:
            self.proc.terminate()
            self.proc.wait(timeout=5)
        except Exception:  # noqa: BLE001 - 清理用的兜底
            self.proc.kill()
        finally:
            if self.proc.stdout is not None:
                self.proc.stdout.close()


class TestAsyncApiSurface(unittest.TestCase):
    """异步接口的形状必须与参考实现一致。"""

    _CLIENTS = (
        AsyncTdxClient,
        AsyncExTdxClient,
        AsyncMacClient,
        AsyncMacExClient,
    )

    def test_public_methods_are_coroutines(self):
        for cls in self._CLIENTS:
            with self.subTest(client=cls.__name__):
                for name in dir(cls):
                    if name.startswith("_"):
                        continue
                    attr = inspect.getattr_static(cls, name)
                    if isinstance(attr, (classmethod, staticmethod, property)):
                        continue
                    self.assertTrue(
                        inspect.iscoroutinefunction(getattr(cls, name)),
                        f"{cls.__name__}.{name} 应当是协程",
                    )

    def test_factory_methods_stay_synchronous(self):
        """``from_best_host`` / ``ping_all`` 是阻塞的节点测速，保持同步。"""
        for cls in self._CLIENTS:
            with self.subTest(client=cls.__name__):
                self.assertFalse(inspect.iscoroutinefunction(cls.from_best_host))
                self.assertFalse(inspect.iscoroutinefunction(cls.ping_all))

    def test_async_methods_cover_the_sync_client(self):
        """异步客户端必须覆盖同步客户端的全部公开方法。"""
        pairs = (
            (AsyncTdxClient, TdxClient),
            (AsyncMacClient, __import__("easy_tdx.mac.client", fromlist=["x"]).MacClient),
            (
                AsyncExTdxClient,
                __import__("easy_tdx.ex.client", fromlist=["x"]).ExTdxClient,
            ),
            (
                AsyncMacExClient,
                __import__("easy_tdx.ex.client", fromlist=["x"]).MacExClient,
            ),
        )
        for async_cls, sync_cls in pairs:
            with self.subTest(client=async_cls.__name__):
                sync_names = {
                    name
                    for name, _ in inspect.getmembers(sync_cls, callable)
                    if not name.startswith("_")
                }
                async_names = {
                    name
                    for name, _ in inspect.getmembers(async_cls, callable)
                    if not name.startswith("_")
                }
                missing = sync_names - async_names
                self.assertEqual(missing, set(), f"{async_cls.__name__} 缺少方法: {missing}")

    def test_unified_client_exposes_both_routes(self):
        for cls in (UnifiedTdxClient, AsyncUnifiedTdxClient):
            with self.subTest(client=cls.__name__):
                self.assertTrue(callable(cls.get_stock_kline))
                self.assertTrue(callable(cls.goods_kline))
                self.assertTrue(callable(cls.download_file))
                self.assertTrue(callable(cls.get_goods_list))

    def test_async_clients_use_rust_async_backend(self):
        """异步客户端必须直接使用 Rust 的 tokio 异步客户端（而不是线程池包装）。"""
        from easy_tdx import _core

        pairs = (
            (AsyncTdxClient, _core.PyAsyncTdxClient),
            (AsyncMacClient, _core.PyAsyncMacClient),
            (AsyncExTdxClient, _core.PyAsyncExTdxClient),
            (AsyncMacExClient, _core.PyAsyncExTdxClient),
        )
        for async_cls, core_cls in pairs:
            with self.subTest(client=async_cls.__name__):
                client = async_cls(host="127.0.0.1", port=1, timeout=0.5)
                self.assertIsInstance(client._inner, core_cls)


class TestAsyncClientAgainstMockServer(unittest.TestCase):
    """异步客户端的实盘链路（本地 mock 服务器）。"""

    def _run(self, coro_factory):
        async def main():
            return await coro_factory()

        return asyncio.run(main())

    def test_get_security_count(self):
        server = _MockServer("count")
        try:

            async def run():
                client = AsyncTdxClient(
                    host="127.0.0.1",
                    port=server.port,
                    timeout=5.0,
                    heartbeat_interval=0,
                )
                try:
                    return await client.get_security_count(Market.SH)
                finally:
                    await client.close()

            self.assertEqual(asyncio.run(run()), _EXPECTED_COUNT)
        finally:
            server.close()

    def test_async_context_manager_closes_the_connection(self):
        server = _MockServer("count")
        try:

            async def run():
                async with AsyncTdxClient(
                    host="127.0.0.1",
                    port=server.port,
                    timeout=5.0,
                    heartbeat_interval=0,
                ) as client:
                    count = await client.get_security_count(Market.SH)
                    connected = await client.is_connected()
                return count, connected, await client.is_connected()

            count, connected, after = asyncio.run(run())
            self.assertEqual(count, _EXPECTED_COUNT)
            self.assertTrue(connected)
            self.assertFalse(after, "退出 async with 后连接应当关闭")
        finally:
            server.close()

    def test_concurrent_calls_are_serialized(self):
        """并发调用在连接内串行执行，结果都必须正确。"""
        server = _MockServer("count")
        try:

            async def run():
                client = AsyncTdxClient(
                    host="127.0.0.1",
                    port=server.port,
                    timeout=5.0,
                    heartbeat_interval=0,
                )
                try:
                    return await asyncio.gather(
                        client.get_security_count(Market.SH),
                        client.get_security_count(Market.SH),
                        client.get_security_count(Market.SH),
                    )
                finally:
                    await client.close()

            self.assertEqual(list(asyncio.run(run())), [_EXPECTED_COUNT] * 3)
        finally:
            server.close()


class TestUnifiedRouting(unittest.TestCase):
    """统一客户端按方法名路由到正确的子客户端。"""

    def test_stock_methods_go_to_mac_client(self):
        calls: list[tuple] = []

        class _FakeMac:
            def get_stock_kline(self, *args, **kwargs):
                calls.append(("mac", args, kwargs))
                return "kline"

        client = UnifiedTdxClient()
        client._mac = _FakeMac()
        try:
            self.assertEqual(client.get_stock_kline(0, "600000"), "kline")
            self.assertEqual(len(calls), 1)
            self.assertEqual(calls[0][0], "mac")
        finally:
            client._mac = None

    def test_goods_methods_go_to_mac_ex_client(self):
        calls: list[tuple] = []

        class _FakeMacEx:
            def goods_kline(self, *args, **kwargs):
                calls.append(("mac_ex", args, kwargs))
                return "goods"

        client = UnifiedTdxClient()
        client._mac_ex = _FakeMacEx()
        try:
            self.assertEqual(client.goods_kline(1, "TSLA"), "goods")
            self.assertEqual(len(calls), 1)
            self.assertEqual(calls[0][0], "mac_ex")
        finally:
            client._mac_ex = None

    def test_async_routing(self):
        calls: list[tuple] = []

        class _FakeAsyncMac:
            async def get_stock_quotes(self, *args, **kwargs):
                calls.append(("mac", args, kwargs))
                return "quotes"

        async def run():
            client = AsyncUnifiedTdxClient()
            client._mac = _FakeAsyncMac()
            try:
                return await client.get_stock_quotes([(0, "600000")])
            finally:
                client._mac = None

        self.assertEqual(asyncio.run(run()), "quotes")
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0][0], "mac")


if __name__ == "__main__":
    unittest.main()
