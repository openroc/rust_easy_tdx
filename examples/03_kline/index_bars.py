"""示例：获取指数 K 线（get_index_bars）。

``get_index_bars(market, code, category, start, count)`` 与个股 K 线接口
参数一致，只是服务器返回的指数记录末尾多 4 字节（由 Rust 端自动跳过）。

常见指数代码：上证指数 ``000001``、深证成指 ``399001``、创业板指 ``399006``
（均在 ``Market.SH`` / ``Market.SZ``）。
"""

from easy_tdx import KlineCategory, Market, TdxClient

INDEXES = [
    (Market.SH, "000001"),  # 上证指数
    (Market.SZ, "399001"),  # 深证成指
    (Market.SZ, "399006"),  # 创业板指
]


def main() -> None:
    with TdxClient.from_best_host() as client:
        for market, code in INDEXES:
            df = client.get_index_bars(market, code, KlineCategory.DAY, start=0, count=5)
            print(f"=== {code} 日线 ===")
            print(df.to_string(index=False))
            print()


if __name__ == "__main__":
    main()
