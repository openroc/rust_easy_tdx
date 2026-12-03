"""示例：获取公司信息目录与正文（get_company_info_category / get_company_info_content）。

两步走：

1. ``get_company_info_category(market, code)`` 返回目录 DataFrame，
   列为 ``name, filename, start, length``；
2. ``get_company_info_content(market, code, filename, offset, length)``
   按偏移量读取正文（GBK 编码，已解码成 str）。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        # 1. 目录
        catalog = client.get_company_info_category(Market.SH, "600519")
        print("=== 公司信息目录 ===")
        print(catalog.to_string(index=False))

        # 2. 取第一条目录的正文
        row = catalog.iloc[0]
        content = client.get_company_info_content(
            Market.SH,
            "600519",
            row["filename"],
            int(row["start"]),
            int(row["length"]),
        )
        print(f"\n=== {row['name']}（前 500 字）===")
        print(content[:500])


if __name__ == "__main__":
    main()
