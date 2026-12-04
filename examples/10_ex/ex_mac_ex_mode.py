"""示例：扩展行情 - MAC EX 模式位（``mac_ex_mode``）。

``ExTdxClient`` 与 ``MacExClient`` 共用同一套扩展行情协议，区别只在请求首字节
是否被改写（MAC EX 模式下由 ``0x1C`` 改写为 ``0x01``）。``mac_ex_mode`` 属性
把这个区别暴露出来，方便确认当前客户端走的是哪条协议。
"""

from easy_tdx.ex import ExTdxClient, MacExClient


def main() -> None:
    with ExTdxClient.from_best_host() as ex_client:
        print(f"ExTdxClient   mac_ex_mode={ex_client.mac_ex_mode}")

    with MacExClient.from_best_host() as mac_ex_client:
        print(f"MacExClient   mac_ex_mode={mac_ex_client.mac_ex_mode}")


if __name__ == "__main__":
    main()
