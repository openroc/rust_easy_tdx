"""示例：MAC 协议 - 个股资金流（get_capital_flow）。

``get_capital_flow(market, code)`` 返回个股的资金流数据（按日），列包含
``date``、主力流入/流出（``main_in`` / ``main_out`` 等）与超大单、大单、
中单、小单的分档金额。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_capital_flow(Market.SH, "600519")
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.tail(10).to_string(index=False))


if __name__ == "__main__":
    main()
