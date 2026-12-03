"""示例：使用数据模型对象（easy_tdx.models）。

所有 ``get_*`` 方法都返回 DataFrame；如果需要 dataclass 风格的强类型对象，
可以：

1. 用 ``from_dataframe(df, cls)`` 把 DataFrame 转成模型对象列表；
2. 用 ``*_from_bytes(..., as_models=True)`` 从原始响应体直接得到模型对象。

模型类与原实现字段完全一致（``SecurityBar`` / ``SecurityQuote`` /
``SecurityInfo`` / ``MinuteBar`` / ``TransactionRecord`` / ``XdxrRecord`` /
``FinanceInfo`` / ``CompanyInfoCategory`` / ``FinancialFileInfo`` /
``FinancialRecord`` / ``TdxBlock`` / ``MarketStat`` / ``FundFlow`` /
``HistoricalFundFlow``）。
"""

from pathlib import Path

import easy_tdx
from easy_tdx import (
    Market,
    MarketStat,
    SecurityQuote,
    TdxBlock,
    TdxClient,
    from_dataframe,
)

FIXTURES = Path(__file__).resolve().parents[2] / "tests" / "fixtures"


def live_part() -> None:
    with TdxClient.from_best_host() as client:
        # 1. DataFrame -> 模型对象
        quotes = from_dataframe(
            client.get_security_quotes([(Market.SH, "600519")]), SecurityQuote
        )
        quote = quotes[0]
        print(f"{quote.code} 现价 {quote.price} 昨收 {quote.pre_close}")
        print(f"买一 {quote.bid1} x {quote.bid_vol1}")

        # 2. 市场统计 -> 模型对象
        stat = from_dataframe(client.get_market_stat(), MarketStat)[0]
        print(f"\n上涨 {stat.up_count} 家，涨停 {stat.limit_up_count} 家")

        # 3. 板块 -> 模型对象
        blocks = from_dataframe(client.get_block_info("block_gn.dat"), TdxBlock)
        print(f"\n共 {len(blocks)} 个板块")
        for block in blocks[:5]:
            print(f"  {block.name}（{block.category}）{block.count} 只")


def offline_part() -> None:
    # 4. 原始响应体 -> 模型对象（无需联网，用仓库里的黄金样本）
    body = bytes.fromhex((FIXTURES / "security_quotes.hex").read_text().strip())
    quotes = easy_tdx.quotes_from_bytes(body, as_models=True)
    quote = quotes[0]
    print(f"\n[离线] {quote.market} {quote.code} 现价 {quote.price} 涨停 {quote.limit_up}")


def main() -> None:
    live_part()
    offline_part()


if __name__ == "__main__":
    main()
