"""示例：获取历史某日分时数据（get_history_minute_time_data）。

``get_history_minute_time_data(market, code, date)``，``date`` 为 ``YYYYMMDD``
整数。返回列同为 ``datetime, price, vol``。
"""

from datetime import datetime, timedelta

from easy_tdx import Market, TdxClient


def main() -> None:
    # 取昨天（跳过周末，取最近一个交易日由服务器自行判断）
    day = (datetime.now() - timedelta(days=1)).strftime("%Y%m%d")
    print(f"查询日期: {day}")

    with TdxClient.from_best_host() as client:
        df = client.get_history_minute_time_data(Market.SH, "600519", int(day))
        if df.empty:
            print("无数据（可能是非交易日）")
            return
        print(f"共 {len(df)} 条")
        print(df.head(10).to_string(index=False))


if __name__ == "__main__":
    main()
