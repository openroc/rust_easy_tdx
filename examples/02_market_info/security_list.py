"""示例：分页获取证券列表（get_security_list）。

``get_security_list(market, start)`` 按偏移量返回一页证券列表
（每页 1000 条），返回 DataFrame，列为
``market, code, name, volunit, decimal_point, pre_close, industry_tdx, industry_sw``。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        # 上海市场第一页
        df = client.get_security_list(Market.SH, 0)
        print(f"共 {len(df)} 条：")
        print(df.head(10).to_string(index=False))

        # 取第 1001~1100 条（第二页）
        page2 = client.get_security_list(Market.SH, 1000)
        print(f"\n第二页 {len(page2)} 条，前 5 条：")
        print(page2.head(5).to_string(index=False))


if __name__ == "__main__":
    main()
