"""示例：扩展行情 - 市场列表（get_markets）。

``ExTdxClient`` 走通达信"扩展行情"协议（端口 7727），覆盖期货、港股、
美股、基金等市场。``get_markets()`` 返回市场分类列表。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        markets = client.get_markets()
        print(f"共 {len(markets)} 个市场：")
        for m in markets:
            print(f"  market={m.market:<3} category={m.category:<3} {m.name} / {m.short_name}")


if __name__ == "__main__":
    main()
