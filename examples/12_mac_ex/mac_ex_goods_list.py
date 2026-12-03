"""示例：MAC 协议扩展行情 - 品种列表（goods_list）。

``MacExClient`` 走 MAC 协议的扩展行情（端口 7727），覆盖港股、美股、
期货、基金等市场。

``goods_list(market, start=0, count=600)`` 返回该市场的品种列表，
``market`` 取 ``easy_tdx.ExMarket`` 枚举值。
"""

from easy_tdx import ExMarket, MacExClient


def main() -> None:
    with MacExClient.from_best_host() as client:
        df = client.goods_list(ExMarket.HK_MAIN_BOARD, count=20)
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))


if __name__ == "__main__":
    main()
