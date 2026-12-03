"""示例：计算涨跌停价（get_price_limits）。

``get_price_limits(market, code, name, pre_close)`` 按行业规则返回
``(limit_up, limit_down)``。股票名称会影响判断（ST 股 5%、创业板/科创板 20%、
北交所 30% 等），因此需要传入 ``name``。

``limit_up`` / ``limit_down`` 在无法判断时为 ``None``。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        # 用实时行情里的昨收与名称
        df = client.get_security_quotes([(Market.SH, "600519"), (Market.SZ, "300750")])
        for _, row in df.iterrows():
            limit_up, limit_down = client.get_price_limits(
                int(row["market"]), row["code"], row.get("name", ""), float(row["pre_close"])
            )
            print(
                f"{row['code']} 昨收 {row['pre_close']:.2f} -> "
                f"涨停 {limit_up} / 跌停 {limit_down}"
            )


if __name__ == "__main__":
    main()
