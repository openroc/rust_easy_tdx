"""示例：MAC 协议 - 扩展市场品种列表（get_goods_list）。

``get_goods_list(market, start=0, count=600)`` 返回某个扩展市场
（期货、港股、美股、基金等，``market`` 取 ``easy_tdx.ExMarket`` 枚举值）
下的品种列表。
"""

from easy_tdx import ExMarket, MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_goods_list(ExMarket.HK_MAIN_BOARD, count=20)
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))


if __name__ == "__main__":
    main()
