"""示例：异常体系与错误处理。

``easy_tdx`` 的异常都继承自 ``TdxError``，可以按需捕获更细的类型：

.. code-block:: text

    TdxError
    ├── TdxConnectionError   连接失败 / 断开
    ├── TdxDecodeError       响应解析失败
    ├── TdxCommandError      服务端返回了错误码
    ├── TdxOfflineError      服务端返回「离线」（股票停牌等）
    ├── TdxFileNotFoundError 文件不存在
    └── TdxIOError           本地文件读写失败（同时也是 OSError）

其中 ``TdxIOError`` 同时继承 ``OSError``，因此普通的 ``except OSError``
也能捕获配置写入失败等本地 I/O 错误。
"""

from easy_tdx import Market, TdxClient
from easy_tdx.exceptions import (
    TdxCommandError,
    TdxConnectionError,
    TdxDecodeError,
    TdxError,
    TdxFileNotFoundError,
    TdxIOError,
    TdxOfflineError,
)


def main() -> None:
    # 1) 统一捕获：所有 easy_tdx 异常都是 TdxError 的子类。
    try:
        with TdxClient("127.0.0.1", port=1, timeout=1.0) as client:
            client.get_security_count(Market.SH)
    except TdxError as exc:
        print(f"[统一捕获] {type(exc).__name__}: {exc}")

    # 2) 只捕获连接类异常。
    try:
        with TdxClient("127.0.0.1", port=1, timeout=1.0) as client:
            client.get_security_count(Market.SH)
    except TdxConnectionError as exc:
        print(f"[连接失败] {exc}")

    # 3) TdxIOError 同时是 OSError，可以用统一的写法捕获本地 I/O 错误。
    try:
        with TdxClient() as client:
            client.get_security_count(Market.SH)
    except (TdxConnectionError, TdxDecodeError, TdxCommandError) as exc:
        print(f"[协议错误] {exc}")
    except TdxOfflineError as exc:
        print(f"[离线] {exc}")
    except TdxFileNotFoundError as exc:
        print(f"[文件缺失] {exc}")
    except OSError as exc:
        print(f"[本地 I/O] {exc}")

    # 4) 异常体系一览（便于文档 / 日志分类）。
    for exc_type in (
        TdxConnectionError,
        TdxDecodeError,
        TdxCommandError,
        TdxOfflineError,
        TdxFileNotFoundError,
        TdxIOError,
    ):
        print(f"{exc_type.__name__}: TdxError={issubclass(exc_type, TdxError)} "
              f"OSError={issubclass(exc_type, OSError)}")


if __name__ == "__main__":
    main()
