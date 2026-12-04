"""示例：异步 MAC 客户端与异步统一客户端。

``AsyncMacClient`` 是 MAC 协议的 asyncio 版本；``AsyncUnifiedTdxClient`` 会
按方法名自动路由：A 股方法走 MAC 客户端，扩展市场方法走 MAC 扩展客户端。

用法::

    async with AsyncMacClient() as client:
        df = await client.get_stock_kline(0, "600000", Period.DAILY, count=5)
"""

import asyncio

from easy_tdx import AsyncMacClient, AsyncUnifiedTdxClient, Period


async def mac_demo() -> None:
    async with AsyncMacClient() as client:
        df = await client.get_stock_kline(0, "600000", Period.DAILY, count=5)
        print("=== MAC 日线 ===")
        print(df.to_string(index=False))


async def unified_demo() -> None:
    async with AsyncUnifiedTdxClient() as client:
        df = await client.get_stock_kline(0, "600000", Period.DAILY, count=5)
        print("=== 统一客户端（自动路由）日线 ===")
        print(df.to_string(index=False))


async def main() -> None:
    await mac_demo()
    await unified_demo()


if __name__ == "__main__":
    asyncio.run(main())
