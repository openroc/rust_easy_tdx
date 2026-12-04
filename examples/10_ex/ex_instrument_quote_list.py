"""示例：扩展行情 - 分类行情列表（get_instrument_quote_list）。

``get_instrument_quote_list(market, category, start=0, count=80)`` 按市场 +
类别分页拉取行情列表，返回 ``list[dict]``。

``market`` 见 ``easy_tdx.ex.KNOWN_EX_MARKETS``，``category`` 是市场内部的
子类别：``2`` 为港股、``3`` 为期货（其它取值服务器会拒绝）。

不同类别的字段名不同：港股（2）是 ``XianJia``/``ZuoShou``/``ZuiGao`` 等，
期货（3）是 ``XianLiang``/``ZuoJie`` 等。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        # 香港主板（market=31）的行情列表，category=2 表示港股
        quotes = client.get_instrument_quote_list(31, category=2, start=0, count=10)
        print(f"共 {len(quotes)} 条：")
        for q in quotes:
            print(
                f"  {q.get('code'):<8} 现价 {q.get('XianJia')} "
                f"昨收 {q.get('ZuoShou')} 高 {q.get('ZuiGao')} 低 {q.get('ZuiDi')} "
                f"成交量 {q.get('ZongLiang')}"
            )


if __name__ == "__main__":
    main()
