"""示例：下载通达信配置文件（get_report_file / get_report_file_chunk）。

``get_report_file(filename)`` 返回文件原始字节，``get_report_file_chunk`` 用于
手动分块下载。

可用文件（来自行情服务器）：

- ``tdxhy.cfg`` —— 行业分类配置；
- ``block_zs.dat`` / ``block_gn.dat`` / ``block_fg.dat`` —— 板块文件。

财报文件（``tdxfin/gpcw*.zip``）走的是计算服务器，请用
``get_financial_file``，见 ``06_finance/financial_file.py``。
"""

from pathlib import Path

from easy_tdx import TdxClient

OUTPUT_DIR = Path(__file__).parent / "downloads"
FILES = ["tdxhy.cfg", "block_zs.dat", "block_gn.dat", "block_fg.dat"]


def main() -> None:
    OUTPUT_DIR.mkdir(exist_ok=True)

    with TdxClient.from_best_host() as client:
        for filename in FILES:
            try:
                data = client.get_report_file(filename)
            except Exception as exc:  # noqa: BLE001
                print(f"{filename:<16} 下载失败: {exc}")
                continue

            path = OUTPUT_DIR / filename
            path.write_bytes(data)
            print(f"{filename:<16} {len(data):>9} 字节 -> {path}")

        # 分块下载（只取前 512 字节看看）
        chunk = client.get_report_file_chunk("tdxhy.cfg", 0, 512)
        print(f"\ntdxhy.cfg 前 512 字节: {chunk[:64]!r}")


if __name__ == "__main__":
    main()
