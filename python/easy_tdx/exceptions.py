"""异常层次。

与 `easy_tdx` 原实现的 `exceptions.py` 同名同义：所有协议相关异常都继承自
:class:`TdxError`，可以按需捕获具体类型::

    from easy_tdx.exceptions import TdxConnectionError, TdxDecodeError

    try:
        client.get_security_bars(Market.SH, "600000", KlineCategory.DAY, 0, 100)
    except TdxConnectionError:
        ...   # 连接/超时问题
    except TdxDecodeError:
        ...   # 响应解析失败

异常类由 Rust 扩展定义（与协议实现同源），此处仅做再导出。
"""

try:
    from ._core import (
        TdxCommandError,
        TdxConnectionError,
        TdxDecodeError,
        TdxError,
        TdxFileNotFoundError,
        TdxOfflineError,
    )
except ImportError:  # pragma: no cover - 未编译扩展时的兜底定义
    class TdxError(Exception):
        """所有 easy-tdx 异常的基类"""

    class TdxConnectionError(TdxError):
        """TCP 连接失败或超时"""

    class TdxDecodeError(TdxError):
        """响应报文解析失败"""

    class TdxCommandError(TdxError):
        """命令执行失败（服务器返回错误）"""

    class TdxFileNotFoundError(TdxError):
        """本地数据文件不存在"""

    class TdxOfflineError(TdxError):
        """离线数据读取失败（路径未配置、文件格式错误等）"""

__all__ = [
    "TdxError",
    "TdxConnectionError",
    "TdxDecodeError",
    "TdxCommandError",
    "TdxFileNotFoundError",
    "TdxOfflineError",
]
