"""示例：连接保活与心跳。

``TdxClient`` 默认开启自动重连（``auto_reconnect=True``）：连接断开时会按
退避序列 ``[0.1, 0.5, 1.0, 2.0]`` 重试，并可在候选节点之间切换。

``heartbeat_interval`` 控制后台心跳线程的间隔（秒），默认 ``15.0``；
``0.0`` 表示不开启心跳。开启后空闲连接会定期发心跳包，避免被服务器断开。

``strict_host=True`` 时只使用当前这台节点，不会切换到其它候选节点。
"""

from easy_tdx import Market, TdxClient


def main() -> None:
    # 开启心跳（每 15 秒一次），断线自动重连并可切换节点
    with TdxClient(heartbeat_interval=15.0) as client:
        print(f"已连接: {client.is_connected()}")
        print(f"证券数: {client.get_security_count(Market.SH)}")

    # 只用当前节点，不做节点切换
    with TdxClient(strict_host=True) as client:
        print(f"严格模式已连接: {client.is_connected()}")

    # 手动重连：先断开再 connect()
    client = TdxClient()
    client.disconnect()
    print(f"断开后 is_connected: {client.is_connected()}")
    client.connect()
    print(f"重连后 is_connected: {client.is_connected()}")
    client.close()


if __name__ == "__main__":
    main()
