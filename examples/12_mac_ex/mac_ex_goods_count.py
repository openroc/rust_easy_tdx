"""示例：MAC 协议扩展行情 - 品种总数（goods_count）。

``goods_count(market=None)`` 返回指定市场的品种数量；
``market=None`` 时返回所有市场的总数。
"""

from easy_tdx import ExMarket, MacExClient


def main() -> None:
    with MacExClient.from_best_host() as client:
        print(f"全部市场品种总数: {client.goods_count()}")
        print(f"港股主板品种数: {client.goods_count(ExMarket.HK_MAIN_BOARD)}")
        print(f"美股品种数: {client.goods_count(ExMarket.US_STOCK)}")


if __name__ == "__main__":
    main()
