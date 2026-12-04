"""示例：异步扩展行情客户端（AsyncExTdxClient / AsyncMacExClient）。

扩展行情协议（端口 7727）与 A 股不同：建连后必须先发一次登录命令，
服务器才会应答业务查询。

用法::

    async with AsyncExTdxClient() as client:
        count = await client.get_instrument_count()

说明：

* ``AsyncMacExClient`` 用的是同一套协议，只是请求首字节会被改写
  （MAC EX 模式），连的是 MAC 的扩展行情节点；
* ``from_best_host`` / ``ping_all`` 是**同步**方法（节点测速本身就是阻塞
  调用），建议在协程外调用。
"""

import asyncio

from easy_tdx import AsyncExTdxClient, AsyncMacExClient


async def main() -> None:
    async with AsyncExTdxClient() as client:
        count = await client.get_instrument_count()
        print(f"扩展市场标的总数: {count}")

        markets = await client.get_markets()
        print(f"市场数量: {len(markets)}")
        print("前 5 个市场:", markets[:5])

    # MAC EX 模式：同一套协议，不同的节点池与首字节改写。
    async with AsyncMacExClient() as mac_client:
        mac_count = await mac_client.goods_count()
        print(f"MAC EX 标的总数: {mac_count}")


if __name__ == "__main__":
    asyncio.run(main())
