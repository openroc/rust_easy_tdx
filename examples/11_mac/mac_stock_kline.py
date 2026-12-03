"""示例：MAC 协议 - 获取 K 线（get_stock_kline）。

``get_stock_kline(market, code, period, start=0, count=800, times=1,
adjust=Adjust.NONE)``。

- ``period`` 取自 ``easy_tdx.Period``（MIN_5=0 / MIN_15=1 / MIN_30=2 /
  MIN_60=3 / DAILY=4 / WEEKLY=5 / MONTHLY=6 / MIN_1=7 / MINS=8 / DAYS=9 /
  QUARTERLY=10 / YEARLY=11 / SECONDS=13）；
- ``adjust`` 取自 ``easy_tdx.Adjust``（NONE=0 不复权 / QFQ=1 前复权 /
  HFQ=2 后复权）；
- ``times`` 在 ``Period.MINS`` / ``Period.DAYS`` 时生效（倍数）。

返回 DataFrame 的列为 ``datetime, open, high, low, close, vol, amount``。
"""

from easy_tdx import Adjust, MacClient, Market, Period


def main() -> None:
    with MacClient.from_best_host() as client:
        # 日线：不复权 / 前复权 / 后复权
        for adjust in (Adjust.NONE, Adjust.QFQ, Adjust.HFQ):
            df = client.get_stock_kline(
                Market.SH, "600519", Period.DAILY, count=5, adjust=adjust
            )
            print(f"=== 日线 {adjust.name} ===")
            print(df.to_string(index=False))
            print()

        # 5 分钟线
        df5 = client.get_stock_kline(Market.SH, "600519", Period.MIN_5, count=5)
        print("=== 5 分钟线 ===")
        print(df5.to_string(index=False))


if __name__ == "__main__":
    main()
