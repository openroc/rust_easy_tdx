"""示例：MAC 协议 - K 线偏移量信息（get_kline_offset）。

``get_kline_offset(offset=0, count=128000)`` 返回 K 线数据的偏移量表，
用于计算"往前数第 N 根"这类查询的起始位置。
"""

from easy_tdx import MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_kline_offset(offset=0, count=20)
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
