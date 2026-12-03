"""示例：MAC 协议 - 板块列表（get_board_list）。

``get_board_list(board_type=BoardType.ALL, count=10000)``。

``BoardType`` 取值：``HY=0`` 行业、``HY2=1`` 行业二级、``GN=3`` 概念、
``FG=4`` 风格、``DQ=5`` 地域、``OTHER=6`` 其它、``YJ_LEVEL1/2/3=7/8/9``
（预警级别）、``ALL=255`` 全部。
"""

from easy_tdx import BoardType, MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        # 全部板块
        df = client.get_board_list(BoardType.ALL, count=20)
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))

        # 只看概念板块
        print("\n=== 概念板块 ===")
        gn = client.get_board_list(BoardType.GN, count=10)
        print(gn.head(10).to_string(index=False))


if __name__ == "__main__":
    main()
