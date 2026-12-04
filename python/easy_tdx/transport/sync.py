"""同步 TCP 传输层（与 `easy_tdx` 原实现 `transport/sync.py` 同名同路径）。

本移植版的 socket 实现在 Rust 扩展里，本模块提供与原实现一致的模块级常量
与测速函数，便于 ``from easy_tdx.transport.sync import KNOWN_HOSTS`` 这类用法。

注意：原实现的 ``TdxConnection`` 类依赖 Python 侧的命令对象（``easy_tdx.commands``），
本移植版没有对应的公开命令对象层，因此不再提供该类。
"""

from __future__ import annotations

from typing import Any

from ..config import get_calc_hosts, get_known_hosts, get_mac_hosts, get_port

__all__ = [
    "KNOWN_HOSTS",
    "CALC_HOSTS",
    "MAC_HOSTS",
    "HEADER_SIZE",
    "SETUP_COMMANDS",
    "ping_host",
    "ping_all",
    "ping_mac_all",
]


def _core() -> Any:
    from .. import _core as core

    return core


# 响应帧头长度（magic 4 + seq 4 + method 4 + zipsize 2 + unzipsize 2）。
HEADER_SIZE = 16

# 模块级别名，供外部 `from easy_tdx.transport.sync import KNOWN_HOSTS` 使用。
# 不在 import 时写入快照（否则用户修改 config.json 后需重启生效），
# 而是通过模块级 `__getattr__`（PEP 562）在每次访问时重新读取。
_HOST_LISTS = {
    "KNOWN_HOSTS": get_known_hosts,
    "CALC_HOSTS": get_calc_hosts,
    "MAC_HOSTS": get_mac_hosts,
}


def __getattr__(name: str) -> Any:
    """惰性返回主机列表（保持与配置文件同步）。"""
    getter = _HOST_LISTS.get(name)
    if getter is None:
        raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
    return getter()

# 握手命令原始字节（连接建立后按序发送并丢弃响应）。
SETUP_COMMANDS: tuple[bytes, ...] = tuple(_core().setup_commands())


def ping_host(
    host: str,
    port: int | None = None,
    timeout: float = 5.0,
) -> float | None:
    """测量连接到指定服务器并完成握手所需的时间（秒）。

    返回延迟（秒），连接失败时返回 None。
    """
    if port is None:
        port = get_port()
    results = _core().ping_all([host], port, timeout)
    return results[0][1] if results else None


def ping_all(
    hosts: list[str] | None = None,
    port: int | None = None,
    timeout: float = 5.0,
) -> list[tuple[str, float]]:
    """并发测量多台服务器延迟，返回按延迟排序的 (host, latency_seconds) 列表。

    不可达的服务器不包含在结果中。
    """
    if hosts is None:
        hosts = get_known_hosts()
    if port is None:
        port = get_port()
    return _core().ping_all(list(hosts), port, timeout)


def ping_mac_all(
    hosts: list[str] | None = None,
    port: int | None = None,
    timeout: float = 5.0,
) -> list[tuple[str, float]]:
    """并发测量多台 MAC 服务器延迟，返回按延迟排序的 (host, latency_seconds) 列表。"""
    if hosts is None:
        hosts = get_mac_hosts()
    return ping_all(hosts=hosts, port=port, timeout=timeout)
