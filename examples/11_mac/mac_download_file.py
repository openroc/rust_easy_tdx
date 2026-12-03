"""示例：MAC 协议 - 远程文件元信息与下载。

- ``get_file_meta(filename)`` —— 查询远程文件大小等元信息；
- ``download_file_chunk(filename, index, offset, size)`` —— 下载文件的一个分片
  （``index`` 是分片序号，1-based）；
- ``download_file(filename, filesize=0)`` —— 一次性下载整个文件，
  ``filesize=0`` 表示自动获取。
"""

from easy_tdx import MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        meta = client.get_file_meta("tdxhy.cfg")
        print("=== 文件元信息 ===")
        print(meta.to_string(index=False))

        # 下载第一个分片
        chunk = client.download_file_chunk("tdxhy.cfg", 1, 0, 1024)
        print(f"\n分片 1（1024 字节）: {chunk[:32]!r}")

        # 整体下载
        data = client.download_file("tdxhy.cfg")
        print(f"\n完整文件 {len(data)} 字节")


if __name__ == "__main__":
    main()
