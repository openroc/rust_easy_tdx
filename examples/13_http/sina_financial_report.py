"""示例：新浪财经 - 财务报表（get_financial_report）。

``SinaClient`` 是纯 Python 的 HTTP 客户端（不需要 Rust 扩展）。

``get_financial_report(code, report_type="lrb", num=8)``：

- ``report_type``：``lrb`` 利润表 / ``fzb`` 资产负债表 / ``llb`` 现金流量表，
  也接受中文或英文别名（``利润表`` / ``income`` ...）；
- ``num``：取最近 N 期。

返回 DataFrame：第一列是 ``报告期``，其余是科目名（值为 float），
有同比数据的科目会附带 ``{科目}_同比`` 列。
"""

from easy_tdx.sina import SinaClient


def main() -> None:
    with SinaClient() as client:
        for report_type in ("lrb", "fzb", "llb"):
            df = client.get_financial_report("600519", report_type=report_type, num=4)
            print(f"=== {report_type}（{len(df)} 期）===")
            print(df.head(4).to_string(index=False))
            print()


if __name__ == "__main__":
    main()
