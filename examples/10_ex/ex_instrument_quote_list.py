"""示例：扩展行情 - 分类行情列表（get_instrument_quote_list）。

``get_instrument_quote_list(market, category, start=0, count=80)`` 按市场 +
类别分页拉取行情列表，返回 ``list[dict]``。

``market`` 见 ``easy_tdx.ex.KNOWN_EX_MARKETS``，``category`` 是市场内部的
子类别（可先用 ``get_instrument_info`` 观察）。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        # 香港主板（market=31）的行情列表
        quotes = client.get_instrument_quote_list(31, category=0, start=0, count=10)
        print(f"共 {len(quotes)} 条：")
        for q in quotes:
            print(f"  {q.get('code'):<8} {q.get('name', '')}  现价 {q.get('price')}")


if __name__ == "__main__":
    main()
