"""异步客户端的公共基类。

Rust 扩展模块提供基于 tokio 的**真异步**客户端（``_core.PyAsyncTdxClient``、
``_core.PyAsyncExTdxClient``、``_core.PyAsyncMacClient``）：它们的数据方法
都是 Python 协程，``await`` 期间不阻塞调用方线程（也不占 GIL）：socket IO 由
扩展模块自带的 tokio 多线程运行时完成，数据请求不会为每次调用分配线程。

本模块只放生命周期管理（连接 / 关闭 / 上下文管理器）；各客户端的数据方法在
各自模块里显式实现，与同步版一一对应（方法名、参数、返回值完全一致）。

语义要点：

* 同一个客户端的并发调用在连接内串行执行（由 Rust 层的连接锁保证）；
* ``from_best_host`` / ``ping_all`` 仍是同步方法（节点测速本身就是阻塞
  调用，参考实现也是如此），建议在协程外调用；
* ``connect`` / ``close`` 是协程，支持 ``async with`` 用法。
"""

from __future__ import annotations

from typing import Any

__all__ = ["AsyncClientBase"]


class AsyncClientBase:
    """异步客户端基类：管理底层 Rust 异步客户端的生命周期。

    子类负责创建 ``self._inner``（Rust 扩展模块里的异步客户端对象）。
    """

    #: 底层 Rust 异步客户端（由子类设置）。
    _inner: Any

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #

    async def connect(self) -> None:
        """建立连接（已连接时保持现状，断线则重建）。"""
        await self._inner.ensure_connected()

    async def close(self) -> None:
        """关闭连接。"""
        await self._inner.close()

    async def disconnect(self) -> None:
        """close() 的别名。"""
        await self.close()

    async def ensure_connected(self) -> None:
        """确保连接存活，断线则重建。"""
        await self._inner.ensure_connected()

    async def is_connected(self) -> bool:
        """当前是否持有可用连接。"""
        return bool(self._inner.is_connected())

    async def __aenter__(self):
        await self.connect()
        return self

    async def __aexit__(self, exc_type: Any, exc_val: Any, exc_tb: Any) -> None:
        await self.close()
