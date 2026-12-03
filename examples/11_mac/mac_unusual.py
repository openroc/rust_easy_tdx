"""示例：MAC 协议 - 异动数据（get_unusual）。

``get_unusual(market, start=0, count=0)`` 返回该市场的异动列表
（快速拉升、大笔买入等），``count=0`` 表示使用默认数量。

列包含 ``index, market, code, name, time, desc, value, unusual_type``。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_unusual(Market.SH, count=20)
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))


if __name__ == "__main__":
    main()
