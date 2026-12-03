"""示例：获取除权除息记录（get_xdxr_info）。

``get_xdxr_info(market, code)`` 返回 DataFrame，列为
``market, code, category, name, fenhong, peigujia, songzhuangu, peigu,
suogu, xingquanjia, fenshu, panqian_liutong, panhou_liutong,
qian_zongguben, hou_zongguben``。

``category`` 是事件类型，可用 ``easy_tdx.XDXR_CATEGORY_NAMES`` 翻译成中文。
"""

from easy_tdx import XDXR_CATEGORY_NAMES, Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_xdxr_info(Market.SH, "600519")
        print(f"共 {len(df)} 条")
        print(df.to_string(index=False))

        # 加上中文事件名
        df["category_name"] = df["category"].map(XDXR_CATEGORY_NAMES).fillna("未知")
        print()
        print(df[["date", "category_name", "name", "fenhong"]].to_string(index=False))


if __name__ == "__main__":
    main()
