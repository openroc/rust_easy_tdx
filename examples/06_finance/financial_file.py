"""示例：下载并解析历史专业财报文件。

三个接口：

- ``get_financial_file_list(host=None)`` —— 列出服务器上的财报 zip 文件，
  返回 DataFrame（``filename, hash, filesize``）；
- ``get_financial_file(filename, host=None)`` —— 下载 zip 原始字节；
- ``get_financial_records(filename, host=None)`` —— 下载并解析成每只股票一行
  的 DataFrame（``code, market, report_date, fields``）。

财报文件走的是"计算服务器"（``easy_tdx.get_calc_hosts()``），与行情服务器不同。
"""

from easy_tdx import TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        # 1. 文件列表
        files = client.get_financial_file_list()
        print("=== 财报文件列表 ===")
        print(files.head(10).to_string(index=False))

        if files.empty:
            print("服务器未提供财报文件列表")
            return

        # 2. 下载第一个 zip
        filename = files.iloc[0]["filename"]
        blob = client.get_financial_file(filename)
        print(f"\n{filename} 下载完成，{len(blob)} 字节")

        # 3. 解析成记录
        records = client.get_financial_records(filename)
        print(f"\n=== 解析结果（共 {len(records)} 条）===")
        print(records.head(5).to_string(index=False))


if __name__ == "__main__":
    main()
