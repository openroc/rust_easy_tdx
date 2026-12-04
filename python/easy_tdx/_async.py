"""异步客户端的薄封装层。

Rust 内核是同步的（一条 TCP 连接上按序收发），因此这里的异步客户端把同步
客户端包在 :func:`asyncio.to_thread` 里：调用方写 ``await``，真正的网络 IO
跑在线程池里，不会阻塞事件循环。

语义与参考实现 ``easy_tdx`` 的异步客户端保持一致：

* 同一个客户端的并发调用在连接内串行执行（内部用 ``asyncio.Lock``）；
* ``from_best_host`` / ``ping_all`` 仍是同步方法（节点测速本身就是阻塞
  调用，参考实现也是如此），建议在协程外调用；
* ``connect`` / ``close`` 是协程，支持 ``async with`` 用法。
"""

from __future__ import annotations

import asyncio
import functools
import inspect
from typing import Any

__all__ = ["AsyncClientBase", "async_client"]

#: 由基类自己实现、不从同步类自动生成的方法。
_LIFECYCLE = frozenset({"connect", "close", "disconnect", "ensure_connected"})


def _public_functions(sync_cls: type) -> list[str]:
    """列出同步类上需要包装成协程的公开方法。"""
    names: list[str] = []
    for name in dir(sync_cls):
        if name.startswith("_") or name in _LIFECYCLE:
            continue
        attr = inspect.getattr_static(sync_cls, name)
        # 属性、类方法、静态方法保持原样（测速类方法本身就是同步的）。
        if isinstance(attr, (classmethod, staticmethod, property)):
            continue
        if not inspect.isfunction(attr):
            continue
        names.append(name)
    return names


def _make_async_method(sync_cls: type, name: str):
    """把同步方法包成协程（保留原方法的签名与文档）。"""

    func = getattr(sync_cls, name)

    @functools.wraps(func)
    async def method(self, *args: Any, **kwargs: Any):
        return await self._call(name, *args, **kwargs)

    return method


def async_client(sync_cls: type):
    """类装饰器：把同步客户端的公开方法自动包装成协程。"""

    def decorate(cls):
        for name in _public_functions(sync_cls):
            setattr(cls, name, _make_async_method(sync_cls, name))
        return cls

    return decorate


def _default_arg(func, name: str):
    """取函数参数的默认值（没有默认值则返回 ``None``）。"""
    param = inspect.signature(func).parameters.get(name)
    if param is None or param.default is inspect.Parameter.empty:
        return None
    return param.default


def _call_with_supported(func, **kwargs):
    """调用 ``func``，只传它支持的参数；``None`` 表示「沿用默认值」。"""
    params = inspect.signature(func).parameters
    return func(**{k: v for k, v in kwargs.items() if k in params and v is not None})


class AsyncClientBase:
    """同步客户端的 asyncio 包装基类。

    子类只需设置 ``_sync_cls``（被包装的同步客户端类）。
    """

    #: 被包装的同步客户端类（子类覆盖）。
    _sync_cls: type

    def __init__(self, *args: Any, **kwargs: Any) -> None:
        self._sync = self._sync_cls(*args, **kwargs)
        self._lock = asyncio.Lock()

    # ------------------------------------------------------------------ #
    # 内部
    # ------------------------------------------------------------------ #
    async def _call(self, name: str, *args: Any, **kwargs: Any) -> Any:
        """在线程池里执行同步客户端的方法（同一客户端串行执行）。"""
        method = getattr(self._sync, name)
        async with self._lock:
            return await asyncio.to_thread(method, *args, **kwargs)

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #
    async def connect(self) -> None:
        """建立连接。"""
        await self._call("connect")

    async def close(self) -> None:
        """关闭连接。"""
        await self._call("close")

    async def disconnect(self) -> None:
        """close() 的别名。"""
        await self._call("disconnect")

    async def ensure_connected(self) -> None:
        """确保连接存活，断线则重建。"""
        await self._call("ensure_connected")

    async def __aenter__(self):
        await self.connect()
        return self

    async def __aexit__(self, exc_type, exc_val, exc_tb) -> None:
        await self.close()

    # ------------------------------------------------------------------ #
    # 工厂方法
    # ------------------------------------------------------------------ #
    @classmethod
    def from_best_host(
        cls,
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float | None = None,
        ping_timeout: float = 5.0,
        auto_reconnect: bool = True,
        heartbeat_interval: float = 15.0,
    ):
        """测速候选节点，返回连接延迟最低的异步客户端。

        节点测速本身是阻塞调用（与参考实现一致），建议在协程外调用。
        """
        sync = _call_with_supported(
            cls._sync_cls.from_best_host,
            hosts=hosts,
            port=port,
            timeout=timeout,
            ping_timeout=ping_timeout,
            auto_reconnect=auto_reconnect,
            heartbeat_interval=heartbeat_interval,
        )
        return cls._from_sync(sync)

    @classmethod
    def _from_sync(cls, sync_client):
        """用已有的同步客户端构造异步客户端。"""
        obj = cls.__new__(cls)
        obj._sync = sync_client
        obj._lock = asyncio.Lock()
        return obj

    @classmethod
    def ping_all(
        cls,
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
        if port is None:
            port = _default_arg(cls._sync_cls.ping_all, "port")
        return cls._sync_cls.ping_all(hosts, port, timeout)

    # ------------------------------------------------------------------ #
    # 属性
    # ------------------------------------------------------------------ #
    @property
    def host(self) -> str:
        """当前连接的服务器地址。"""
        return self._sync.host
