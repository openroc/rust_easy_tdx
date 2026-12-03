"""示例：MAC 协议 - 服务器信息（get_server_info）。

``get_server_info()`` 返回当前连接的服务器信息（时间、版本、交易时段等）。
"""

from easy_tdx import MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_server_info()
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
