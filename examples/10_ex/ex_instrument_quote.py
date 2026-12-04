"""示例：扩展行情 - 单个品种实时行情（get_instrument_quote）。

``get_instrument_quote(market, code)`` 返回单个品种的 ``ExInstrumentQuote``
（含五档买卖盘），品种不存在时返回 ``None``。

市场代码见 ``easy_tdx.ex.KNOWN_EX_MARKETS``，例如香港主板 ``31``、
美股 ``74``、上海 ``1``。
"""

from easy_tdx.ex import ExTdxClient

QUOTES = [
    (31, "00700"),  # 腾讯控股（港股主板）
    (74, "AAPL"),  # 苹果（美股）
    (1, "600000"),  # 浦发银行（上海）
]


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        for market, code in QUOTES:
            quote = client.get_instrument_quote(market, code)
            if quote is None:
                print(f"{code}: 无行情")
                continue
            if quote.pre_close:
                change = f"{(quote.price / quote.pre_close - 1) * 100:.2f}%"
            else:
                # 昨收为 0（新股 / 停牌）时无法计算涨跌幅
                change = "n/a"
            print(f"{code}: 现价 {quote.price} 昨收 {quote.pre_close} 涨跌幅 {change}")


if __name__ == "__main__":
    main()
