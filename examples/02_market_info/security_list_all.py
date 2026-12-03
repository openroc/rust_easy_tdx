"""示例：获取全部市场的证券列表（get_security_list_all）。

``get_security_list_all(pages="all")`` 会依次翻页拉取深圳/上海/北京三个市场的
全部证券，并补充通达信行业（``industry_tdx``）与申万行业（``industry_sw``）
字段；耗时较长，建议缓存到本地使用。

``pages`` 也可以传整数，只取前 N 页。
"""

import time

from easy_tdx import TdxClient


def main() -> None:
    with TdxClient.from_best_host() as client:
        start = time.time()
        df = client.get_security_list_all()
        print(f"共 {len(df)} 条，耗时 {time.time() - start:.1f}s")
        print(df.head(10).to_string(index=False))

        # 只取前 2 页（快一点）
        small = client.get_security_list_all(pages=2)
        print(f"\n前 2 页共 {len(small)} 条")


if __name__ == "__main__":
    main()
