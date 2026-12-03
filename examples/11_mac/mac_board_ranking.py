"""示例：MAC 协议 - 板块涨跌幅排行（get_board_ranking）。

``get_board_ranking(board_type=BoardType.HY, top_n=50, sort_by="change_pct",
ascending=False)`` 返回板块排行 DataFrame，列为
``code, name, close_end, close_start, change_pct``。

``sort_by`` 可选 ``change_pct`` / ``close`` 等。
"""

from easy_tdx import BoardType, MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        # 行业板块涨幅榜
        print("=== 行业板块涨幅前 10 ===")
        df = client.get_board_ranking(
            board_type=BoardType.HY, top_n=10, sort_by="change_pct"
        )
        print(df.to_string(index=False))

        # 概念板块跌幅榜
        print("\n=== 概念板块跌幅前 10 ===")
        df = client.get_board_ranking(
            board_type=BoardType.GN,
            top_n=10,
            sort_by="change_pct",
            ascending=True,
        )
        print(df.to_string(index=False))


if __name__ == "__main__":
    main()
