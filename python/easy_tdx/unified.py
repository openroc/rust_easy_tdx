"""统一通达信客户端 —— 自动路由 A 股 / 扩展市场。

A 股方法代理到 :class:`~easy_tdx.mac.client.MacClient`，扩展市场方法代理到
:class:`~easy_tdx.ex.client.MacExClient`；两个子客户端都是按需创建的
（第一次调用对应方法时才连接）。

用法::

    with UnifiedTdxClient() as client:
        df = client.get_stock_kline(0, "600000", Period.DAILY, count=10)
        df2 = client.goods_kline(ExMarket.US_STOCK, "TSLA", Period.DAILY, count=10)
"""

from __future__ import annotations

import asyncio
import inspect
from types import TracebackType
from typing import Any

from .ex.client import AsyncMacExClient, MacExClient
from .mac.client import AsyncMacClient, MacClient

__all__ = ["UnifiedTdxClient", "AsyncUnifiedTdxClient"]


#: 路由到 MacClient（A 股）的方法。
_MAC_METHODS = (
    "get_stock_quotes",
    "get_stock_quotes_list",
    "get_stock_kline",
    "get_stock_kline_with_indicators",
    "get_tick_chart",
    "get_tick_charts",
    "get_chart_sampling",
    "get_transactions",
    "get_symbol_info",
    "get_board_list",
    "get_board_members",
    "get_belong_board",
    "get_board_summary",
    "get_board_ranking",
    "get_board_change_ranking",
    "get_capital_flow",
    "get_auction",
    "get_unusual",
    "get_server_info",
    "get_kline_offset",
    "get_file_meta",
    "download_file_chunk",
    "download_file",
)

#: 路由到 MacExClient（扩展市场）的方法。
_MAC_EX_METHODS = (
    "goods_count",
    "goods_list",
    "goods_quotes",
    "goods_quotes_list",
    "goods_kline",
    "goods_tick_chart",
    "goods_chart_sampling",
    "goods_transaction",
    "goods_transaction_all",
)


def _make_proxy(name: str, is_async: bool, owner: str):
    """生成转发到子客户端的方法（签名与文档取自子客户端）。"""
    source_cls = AsyncMacClient if is_async else MacClient
    if name in _MAC_EX_METHODS:
        source_cls = AsyncMacExClient if is_async else MacExClient
    source = getattr(source_cls, name)
    ensure = "_ensure_mac_ex" if name in _MAC_EX_METHODS else "_ensure_mac"

    if is_async:

        async def proxy(self, *args: Any, **kwargs: Any):
            target = await getattr(self, ensure)()
            return await getattr(target, name)(*args, **kwargs)

    else:

        def proxy(self, *args: Any, **kwargs: Any):  # type: ignore[misc]
            target = getattr(self, ensure)()
            return getattr(target, name)(*args, **kwargs)

    proxy.__name__ = name
    proxy.__qualname__ = f"{owner}.{name}"
    proxy.__doc__ = source.__doc__
    proxy.__signature__ = inspect.signature(source)  # type: ignore[attr-defined]
    return proxy


class UnifiedTdxClient:
    """统一通达信行情客户端（同步）。

    自动路由：A 股方法代理到 MacClient，扩展市场方法代理到 MacExClient。
    """

    def __init__(self, heartbeat_interval: float = 15.0, timeout: float = 15.0) -> None:
        self._heartbeat_interval = heartbeat_interval
        self._timeout = timeout
        self._mac: MacClient | None = None
        self._mac_ex: MacExClient | None = None

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #
    def connect(self) -> None:
        """连接 A 股节点（扩展市场节点按需连接）。"""
        self._ensure_mac()

    def close(self) -> None:
        """关闭全部子客户端。"""
        if self._mac is not None:
            self._mac.close()
            self._mac = None
        if self._mac_ex is not None:
            self._mac_ex.close()
            self._mac_ex = None

    def disconnect(self) -> None:
        """close() 的别名。"""
        self.close()

    def __enter__(self) -> "UnifiedTdxClient":
        self.connect()
        return self

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_val: BaseException | None,
        exc_tb: TracebackType | None,
    ) -> None:
        self.close()

    # ------------------------------------------------------------------ #
    # 内部路由
    # ------------------------------------------------------------------ #
    def _ensure_mac(self) -> MacClient:
        if self._mac is None:
            self._mac = MacClient.from_best_host(
                heartbeat_interval=self._heartbeat_interval,
                timeout=self._timeout,
            )
            self._mac.connect()
        return self._mac

    def _ensure_mac_ex(self) -> MacExClient:
        if self._mac_ex is None:
            self._mac_ex = MacExClient.from_best_host(timeout=self._timeout)
            self._mac_ex.connect()
        return self._mac_ex

    # ------------------------------------------------------------------ #
    # 扩展市场：get_goods_list 是 goods_list 的历史别名
    # ------------------------------------------------------------------ #
    def get_goods_list(
        self,
        market: int,
        start: int = 0,
        count: int = 600,
    ) -> Any:
        """.. deprecated:: 1.16.2

        与 :meth:`goods_list` 完全相同（历史遗留的重复代理方法）。
        """
        import warnings

        warnings.warn(
            "get_goods_list 是重复方法，请改用 goods_list",
            DeprecationWarning,
            stacklevel=2,
        )
        return self._ensure_mac_ex().goods_list(market, start, count)


class AsyncUnifiedTdxClient:
    """统一通达信行情客户端（asyncio）。

    用法::

        async with AsyncUnifiedTdxClient() as client:
            df = await client.get_stock_kline(0, "600000", Period.DAILY, count=10)
    """

    def __init__(self, heartbeat_interval: float = 15.0, timeout: float = 15.0) -> None:
        self._heartbeat_interval = heartbeat_interval
        self._timeout = timeout
        self._mac: AsyncMacClient | None = None
        self._mac_ex: AsyncMacExClient | None = None

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #
    async def connect(self) -> None:
        """连接 A 股节点（扩展市场节点按需连接）。"""
        await self._ensure_mac()

    async def close(self) -> None:
        """关闭全部子客户端。"""
        if self._mac is not None:
            await self._mac.close()
            self._mac = None
        if self._mac_ex is not None:
            await self._mac_ex.close()
            self._mac_ex = None

    async def disconnect(self) -> None:
        """close() 的别名。"""
        await self.close()

    async def __aenter__(self) -> "AsyncUnifiedTdxClient":
        await self.connect()
        return self

    async def __aexit__(
        self,
        exc_type: type[BaseException] | None,
        exc_val: BaseException | None,
        exc_tb: TracebackType | None,
    ) -> None:
        await self.close()

    # ------------------------------------------------------------------ #
    # 内部路由
    # ------------------------------------------------------------------ #
    async def _ensure_mac(self) -> AsyncMacClient:
        if self._mac is None:
            # 节点测速是阻塞调用（参考实现也是如此），放进线程池，
            # 避免卡住事件循环上的其它协程。
            self._mac = await asyncio.to_thread(
                AsyncMacClient.from_best_host,
                heartbeat_interval=self._heartbeat_interval,
                timeout=self._timeout,
            )
            await self._mac.connect()
        return self._mac

    async def _ensure_mac_ex(self) -> AsyncMacExClient:
        if self._mac_ex is None:
            self._mac_ex = await asyncio.to_thread(
                AsyncMacExClient.from_best_host,
                timeout=self._timeout,
            )
            await self._mac_ex.connect()
        return self._mac_ex

    # ------------------------------------------------------------------ #
    # 扩展市场：get_goods_list 是 goods_list 的历史别名
    # ------------------------------------------------------------------ #
    async def get_goods_list(
        self,
        market: int,
        start: int = 0,
        count: int = 600,
    ) -> Any:
        """.. deprecated:: 1.16.2

        与 :meth:`goods_list` 完全相同（历史遗留的重复代理方法）。
        """
        import warnings

        warnings.warn(
            "get_goods_list 是重复方法，请改用 goods_list",
            DeprecationWarning,
            stacklevel=2,
        )
        mac_ex = await self._ensure_mac_ex()
        return await mac_ex.goods_list(market, start, count)


# 把各方法挂到两个客户端上（签名与文档取自底层的 Mac/MacEx 客户端）。
for _name in _MAC_METHODS + _MAC_EX_METHODS:
    setattr(UnifiedTdxClient, _name, _make_proxy(_name, False, "UnifiedTdxClient"))
    setattr(
        AsyncUnifiedTdxClient, _name, _make_proxy(_name, True, "AsyncUnifiedTdxClient")
    )
del _name
