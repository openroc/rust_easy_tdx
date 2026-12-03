"""示例：MAC 协议 - 板块汇总（get_board_summary）。

``get_board_summary(board_symbol, sort_type=..., sort_order=...)`` 返回一个
dict，包含 ``member_count`` / ``amount`` / ``vol`` / ``main_net_amount`` /
``main_net_3d`` / ``main_net_5d`` / ``up_count`` / ``down_count`` /
``members``。
"""

from easy_tdx import MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        boards = client.get_board_list(count=5)
        symbol = str(boards.iloc[0]["code"])

        summary = client.get_board_summary(symbol)
        print(f"=== 板块 {symbol} 汇总 ===")
        for key, value in summary.items():
            if key == "members":
                print(f"  {key}: {len(value)} 只成分股")
                continue
            print(f"  {key}: {value}")


if __name__ == "__main__":
    main()
