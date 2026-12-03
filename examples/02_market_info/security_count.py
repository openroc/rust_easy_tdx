"""示例：查询各市场的证券总数（get_security_count）。

``get_security_count(market)`` 返回该市场下的证券数量。
``market`` 取值来自 ``easy_tdx.Market``：``SZ=0``（深圳）、``SH=1``（上海）、
``BJ=2``（北京）。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        for market in (Market.SZ, Market.SH, Market.BJ):
            try:
                count = client.get_security_count(market)
                print(f"{market.name:<3} 证券总数: {count}")
            except Exception as exc:  # noqa: BLE001
                print(f"{market.name:<3} 查询失败: {exc}")


if __name__ == "__main__":
    main()
