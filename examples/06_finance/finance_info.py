"""示例：获取最新财务数据（get_finance_info）。

``get_finance_info(market, code)`` 返回单行 DataFrame，字段与原实现一致：
股本（``liutong_guben`` / ``zong_guben`` ...）、基本信息（``province`` /
``industry`` / ``updated_date`` / ``ipo_date`` / ``gudong_renshu``）、
资产负债、利润、每股指标等。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_finance_info(Market.SH, "600519")
        # 转置打印更易读
        print(df.T.to_string(header=False))

        row = df.iloc[0]
        print(f"\n总股本: {row['zong_guben']:.2f} 万股")
        print(f"净资产: {row['jing_zichan'] / 1e8:.2f} 亿元")
        print(f"净利润: {row['jing_lirun'] / 1e8:.2f} 亿元")


if __name__ == "__main__":
    main()
