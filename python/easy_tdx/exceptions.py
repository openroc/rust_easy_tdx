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

:exc:`TdxIOError` 是 Rust 扩展额外提供的类型，它同时继承 :exc:`TdxError`
与 :exc:`OSError`：既能被 ``except TdxError`` 捕获，也能保持与原实现
（配置写入失败直接抛 ``OSError``）的兼容性。

异常类由 Rust 扩展定义（与协议实现同源），此处仅做再导出。
"""

from ._core import (
    TdxCommandError,
    TdxConnectionError,
    TdxDecodeError,
    TdxError,
    TdxFileNotFoundError,
    TdxIOError,
    TdxOfflineError,
)

# 异常类实体在 Rust 扩展里，`__module__` 指向 `easy_tdx._core`。
# 这里改写为 `easy_tdx.exceptions`，与原实现一致：
# 1. `repr` / 文档生成显示正确的模块路径；
# 2. 异常对象可以跨进程传递（pickle 按 `模块.类名` 找回同一个类）。
for _exc in (
    TdxError,
    TdxConnectionError,
    TdxDecodeError,
    TdxCommandError,
    TdxFileNotFoundError,
    TdxOfflineError,
    TdxIOError,
):
    _exc.__module__ = __name__
del _exc

__all__ = [
    "TdxError",
    "TdxConnectionError",
    "TdxDecodeError",
    "TdxCommandError",
    "TdxFileNotFoundError",
    "TdxOfflineError",
    "TdxIOError",
]
