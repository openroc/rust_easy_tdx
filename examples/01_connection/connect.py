"""示例：TdxClient 连接方式（默认 / 自动选优 / 指定地址）。

TdxClient 构造即连接，支持 `with` 语句，退出时自动关闭连接。

三种连接方式：

1. ``TdxClient()``            —— 使用 ``~/.easy_tdx/config.json`` 里的 ``best_host``；
2. ``TdxClient.from_best_host()`` —— 并发测速候选节点，自动选延迟最低的一台，
   并把结果写入配置文件（首次使用建议跑一次）；
3. ``TdxClient(host)``        —— 直接指定 IP。

断线时 Rust 后端会按退避序列自动重连并切换候选节点。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    # 方式一：使用配置文件里的 best_host
    with TdxClient() as client:
        print(f"[默认] 已连接 {client.host}")
        print(f"上海证券总数: {client.get_security_count(Market.SH)}")

    # 方式二：自动测速选优（会写入 ~/.easy_tdx/config.json）
    with TdxClient.from_best_host() as client:
        print(f"[选优] 已连接 {client.host}")
        print(f"深圳证券总数: {client.get_security_count(Market.SZ)}")

    # 方式三：指定地址
    with TdxClient("110.41.147.114") as client:
        print(f"[指定] 已连接 {client.host}")
        print(f"连接状态: {client.is_connected()}")


if __name__ == "__main__":
    main()
