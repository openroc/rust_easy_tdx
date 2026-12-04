"""底层 TCP 传输层（与 `easy_tdx` 原实现的 transport 目录对应）。

本移植版只提供同步实现；异步传输由 Rust 扩展模块的 tokio 实现提供
（见 ``easy_tdx._core.PyAsyncTdxClient`` 等）。
"""

from .sync import (
    CALC_HOSTS,
    HEADER_SIZE,
    KNOWN_HOSTS,
    MAC_HOSTS,
    SETUP_COMMANDS,
    ping_all,
    ping_host,
    ping_mac_all,
)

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
