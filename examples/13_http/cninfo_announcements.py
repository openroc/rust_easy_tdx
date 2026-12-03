"""示例：巨潮资讯 - 公告检索（get_announcements）。

``CninfoClient`` 是纯 Python 的 HTTP 客户端。

``get_announcements(code, count=30, page=1)`` 返回 DataFrame，列为
``title, type, date, url, code, org_id, announcement_id, announcement_time,
pdf_url``，按服务器返回顺序（最新在前）。
"""

from easy_tdx.cninfo import CninfoClient


def main() -> None:
    with CninfoClient() as client:
        df = client.get_announcements("600519", count=10)
        if df.empty:
            print("无公告")
            return

        print(f"共 {len(df)} 条公告：")
        print(df[["date", "type", "title", "pdf_url"]].to_string(index=False))

        # 第二页
        page2 = client.get_announcements("600519", count=10, page=2)
        print(f"\n第 2 页 {len(page2)} 条")


if __name__ == "__main__":
    main()
