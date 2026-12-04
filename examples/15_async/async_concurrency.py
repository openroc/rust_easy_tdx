"""示例：异步并发取数。

同一个客户端的并发调用会在连接内串行执行（一条 TCP 连接上按序发包），
所以这里演示的是「多个客户端并发」——每个客户端一条连接，互不阻塞。

用法::

    results = await asyncio.gather(*(fetch(i) for i in range(5)))
"""

import asyncio

from easy_tdx import AsyncTdxClient, KlineCategory, Market

CODES = ["600000", "600036", "601318", "600519", "000001"]


async def fetch(code: str) -> tuple[str, float]:
    """取一支股票的最新收盘价。"""
    async with AsyncTdxClient() as client:
        df = await client.get_security_bars(
            Market.SH, code, KlineCategory.DAY, start=0, count=1
        )
    close = float(df["close"].iloc[-1])
    return code, close


async def main() -> None:
    results = await asyncio.gather(*(fetch(code) for code in CODES))
    for code, close in results:
        print(f"{code}: {close}")


if __name__ == "__main__":
    asyncio.run(main())
