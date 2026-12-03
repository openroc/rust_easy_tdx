"""示例：节点测速（ping_all / ping_mac_all / ping_host）。

测速会真实建立 TCP 连接并完成握手，返回 ``(host, latency_seconds)``，
按延迟升序排列；不可达的节点不会出现在结果里。

- ``TdxClient.ping_all()``      —— A 股行情节点；
- ``easy_tdx.ping_mac_all()``   —— MAC 协议节点；
- ``easy_tdx.transport.sync.ping_host()`` —— 单台节点测速。
"""

import easy_tdx
from easy_tdx import TdxClient
from easy_tdx.transport.sync import ping_host


def main() -> None:
    # A 股行情节点测速（只测前 8 台，避免等待过久）
    hosts = easy_tdx.KNOWN_HOSTS[:8]
    print("=== A 股节点测速 ===")
    for host, latency in TdxClient.ping_all(hosts):
        print(f"  {host:<20} {latency * 1000:8.1f} ms")

    # MAC 协议节点测速
    print("\n=== MAC 节点测速 ===")
    for host, latency in easy_tdx.ping_mac_all():
        print(f"  {host:<20} {latency * 1000:8.1f} ms")

    # 单台节点测速
    latency = ping_host(easy_tdx.KNOWN_HOSTS[0])
    print(f"\n单台测速 {easy_tdx.KNOWN_HOSTS[0]}: {latency}")


if __name__ == "__main__":
    main()
