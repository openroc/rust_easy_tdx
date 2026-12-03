"""示例：获取通达信板块信息（get_block_info / get_block_info_meta / get_block_info_chunk）。

``get_block_info(filename)`` 会自动分块下载并解析，返回 DataFrame，列为
``name, category, count, codes``。

常用文件：

- ``block_zs.dat`` —— 行业/指数板块（约 80 个）；
- ``block_gn.dat`` —— 概念板块（约 500+ 个）；
- ``block_fg.dat`` —— 风格板块（约 50 个）。

另外两个接口用于手动分块下载：``get_block_info_meta(filename)`` 返回
``(文件大小, MD5)``，``get_block_info_chunk(filename, start, length)`` 返回
指定区间的原始字节。
"""

from easy_tdx import TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        # 元信息：文件大小 + MD5
        size, md5 = client.get_block_info_meta("block_gn.dat")
        print(f"block_gn.dat 大小 {size} 字节，MD5 {md5}")

        # 解析后的板块信息
        df = client.get_block_info("block_gn.dat")
        print(f"\n共 {len(df)} 个板块：")
        print(df[["name", "category", "count"]].head(20).to_string(index=False))

        # 查看某个板块的成分股
        row = df.iloc[0]
        print(f"\n板块「{row['name']}」成分股: {row['codes'][:10]}")

        # 手动分块下载前 1KB
        chunk = client.get_block_info_chunk("block_gn.dat", 0, 1024)
        print(f"\n分块下载 {len(chunk)} 字节")


if __name__ == "__main__":
    main()
