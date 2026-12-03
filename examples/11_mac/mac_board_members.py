"""示例：MAC 协议 - 板块成分股（get_board_members）。

``get_board_members(board_symbol, count=100000, sort_type=..., sort_order=...,
fields=None, exclude_flags=None)``，``board_symbol`` 是板块代码（如
``"881001"``，行业板块 881xxx / 概念板块 885xxx）。

``exclude_flags`` 可以排除 ``FilterType`` 标记的股票，例如
``[FilterType.ST, FilterType.NEW]``（剔除 ST 与次新）。
"""

from easy_tdx import FilterType, MacClient, SortOrder, SortType


def main() -> None:
    with MacClient.from_best_host() as client:
        # 先看板块列表拿到板块代码
        boards = client.get_board_list(count=5)
        print("板块列表:")
        print(boards.head(5).to_string(index=False))

        symbol = str(boards.iloc[0]["code"])

        print(f"\n=== 板块 {symbol} 成分股（剔除 ST）===")
        df = client.get_board_members(
            symbol,
            count=20,
            sort_type=SortType.CHANGE_PCT,
            sort_order=SortOrder.DESC,
            exclude_flags=[FilterType.ST],
        )
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
