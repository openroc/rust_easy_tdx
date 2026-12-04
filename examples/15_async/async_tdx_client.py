"""示例：异步行情客户端（AsyncTdxClient）。

异步客户端底层是 Rust 内核的 **tokio 真异步传输层**：调用方写 ``await``，
真正的网络 IO 由扩展模块自带的 tokio 运行时完成，不阻塞调用方线程、
不占用 GIL。

用法::

    async with AsyncTdxClient() as client:
        count = await client.get_security_count(Market.SH)

说明：

* ``from_best_host`` / ``ping_all`` 是**同步**方法（节点测速本身就是阻塞
  调用，参考实现也是如此），建议在协程外调用；
* 同一个客户端的并发调用在连接内串行执行。
"""

import asyncio

from easy_tdx import AsyncTdxClient, KlineCategory, Market


async def main() -> None:
    async with AsyncTdxClient() as client:
        count = await client.get_security_count(Market.SH)
        print(f"沪市证券总数: {count}")

        df = await client.get_security_bars(
            Market.SH, "600519", KlineCategory.DAY, start=0, count=5
        )
        print("=== 日线 ===")
        print(df.to_string(index=False))


if __name__ == "__main__":
    asyncio.run(main())
