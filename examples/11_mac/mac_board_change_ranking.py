"""示例：MAC 协议 - 板块 N 日涨跌幅排行（get_board_change_ranking）。

``get_board_change_ranking(board_type=BoardType.HY, target_date=None,
days=20, top_n=None, ascending=False)`` 返回板块在最近 ``days`` 天内的
累计涨跌幅排行。

``target_date`` 为 ``YYYYMMDD`` 整数，``None`` 表示以最近交易日为基准。
"""

from easy_tdx import BoardType, MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        # 近 5 日行业板块涨幅榜
        df = client.get_board_change_ranking(
            board_type=BoardType.HY, days=5, top_n=10
        )
        print("=== 行业板块近 5 日涨幅前 10 ===")
        print(df.to_string(index=False))

        # 近 20 日跌幅榜
        print("\n=== 行业板块近 20 日跌幅前 10 ===")
        df = client.get_board_change_ranking(
            board_type=BoardType.HY, days=20, top_n=10, ascending=True
        )
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
