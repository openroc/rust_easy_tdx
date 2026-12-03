"""示例：巨潮资讯 - 下载公告 PDF（download_pdf）。

``download_pdf(announcement, dest_dir=".", filename=None)`` 接受
``get_announcements()`` 返回的单条记录（dict 或 ``pd.Series``），
把 PDF 附件下载到本地并返回文件绝对路径。

没有 PDF 附件（``pdf_url`` 为空）时会抛出 ``CninfoError``。
"""

from easy_tdx.cninfo import CninfoClient
from easy_tdx.exceptions import TdxError

OUTPUT_DIR = "./downloads"


def main() -> None:
    with CninfoClient() as client:
        df = client.get_announcements("600519", count=20)
        if df.empty:
            print("无公告")
            return

        downloaded = 0
        for _, row in df.iterrows():
            if not row["pdf_url"]:
                continue
            try:
                path = client.download_pdf(row, dest_dir=OUTPUT_DIR)
            except TdxError as exc:
                print(f"下载失败 [{row['title'][:30]}]: {exc}")
                continue
            print(f"已下载: {path}")
            downloaded += 1
            if downloaded >= 3:
                break


if __name__ == "__main__":
    main()
