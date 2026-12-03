"""示例：扩展行情 - 品种总数（get_instrument_count）。

``get_instrument_count()`` 返回服务器上可交易品种的总数（期货、港股、
美股等全部加起来）。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        print(f"扩展行情品种总数: {client.get_instrument_count()}")


if __name__ == "__main__":
    main()
