"""集中管理服务器地址、端口、超时等配置。

优先级：环境变量 > ``~/.easy_tdx/config.json`` > 源码内嵌默认值。

配置文件示例::

    {
      "best_host": "180.153.18.170",
      "best_host_updated_at": "2026-05-22T10:30:00",
      "known_hosts": ["111.229.247.189", "..."],
      "calc_hosts": ["120.76.152.87"],
      "mac_hosts": ["121.36.248.138", "..."],
      "ex_hosts": ["112.74.214.43", "..."],
      "mac_ex_hosts": ["116.205.135.205", "..."],
      "port": 7709,
      "timeout": 15.0
    }

环境变量覆盖::

    EASY_TDX_HOST        -- 单台主机地址
    EASY_TDX_PORT        -- 端口
    EASY_TDX_TIMEOUT     -- 超时秒数
    EASY_TDX_KNOWN_HOSTS -- 逗号分隔的候选主机列表
    EASY_TDX_EX_HOST     -- 扩展行情主机
    EASY_TDX_MAC_EX_HOST -- MAC 协议扩展行情主机
    EASY_TDX_CONFIG_DIR  -- 配置文件目录（默认 ~/.easy_tdx）

实现位于 Rust 扩展（``easy_tdx._core``），本模块只是与原实现同名同路径的薄封装。
"""

from __future__ import annotations

from typing import Any

__all__ = [
    "get_best_host",
    "get_known_hosts",
    "get_calc_hosts",
    "get_mac_hosts",
    "get_ex_hosts",
    "get_mac_ex_hosts",
    "get_best_ex_host",
    "get_best_mac_ex_host",
    "get_port",
    "get_timeout",
    "save_best_host",
    "save_best_ex_host",
    "save_best_mac_ex_host",
]


def _core() -> Any:
    from . import _core as core

    return core


def get_best_host() -> str:
    """返回当前最佳主机地址。优先级：环境变量 > config.json > 默认列表首个。"""
    return _core().get_best_host()


def get_known_hosts() -> list[str]:
    """返回候选行情主机列表。"""
    return _core().get_known_hosts()


def get_calc_hosts() -> list[str]:
    """返回计算服务器列表。"""
    return _core().get_calc_hosts()


def get_mac_hosts() -> list[str]:
    """返回 MAC 行情服务器列表。"""
    return _core().get_mac_hosts()


def get_ex_hosts() -> list[str]:
    """返回扩展行情服务器列表。"""
    return _core().get_ex_hosts()


def get_mac_ex_hosts() -> list[str]:
    """返回 MAC 协议扩展行情服务器列表。"""
    return _core().get_mac_ex_hosts()


def get_best_ex_host() -> str:
    """返回当前最佳扩展行情主机。"""
    return _core().get_best_ex_host()


def get_best_mac_ex_host() -> str:
    """返回当前最佳 MAC 协议扩展行情主机。"""
    return _core().get_best_mac_ex_host()


def get_port() -> int:
    """返回默认端口。"""
    return _core().get_port()


def get_timeout() -> float:
    """返回默认超时秒数。"""
    return _core().get_timeout()


def save_best_host(host: str) -> None:
    """保存最佳主机到配置文件；首次写入时同时补全默认配置。"""
    _core().save_best_host(host)


def save_best_ex_host(host: str) -> None:
    """保存最佳扩展行情主机到配置文件。"""
    _core().save_best_ex_host(host)


def save_best_mac_ex_host(host: str) -> None:
    """保存最佳 MAC 协议扩展行情主机到配置文件。"""
    _core().save_best_mac_ex_host(host)
