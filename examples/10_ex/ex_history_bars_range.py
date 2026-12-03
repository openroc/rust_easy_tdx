"""示例：扩展行情 - 按日期范围取历史 K 线（get_history_instrument_bars_range）。

``get_history_instrument_bars_range(market, code, start_date, end_date)``，
``start_date`` / ``end_date`` 均为 ``YYYYMMDD`` 整数。

返回 ``list[ExInstrumentBar]``（字段同 ``get_instrument_bars``）。

注意：该接口不携带周期信息，因此 ``bar_time="end"`` 无法推断 bar 长度，
传入时会给出 warning 并原样返回通达信原始的开始时间。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        bars = client.get_history_instrument_bars_range(
            31, "00700", 20260101, 20260331
        )
        print(f"共 {len(bars)} 根：")
        for bar in bars[:10]:
            print(
                f"  {bar.year}-{bar.month:02d}-{bar.day:02d} "
                f"O={bar.open} H={bar.high} L={bar.low} C={bar.close} 量={bar.trade}"
            )


if __name__ == "__main__":
    main()
