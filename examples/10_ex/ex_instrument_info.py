"""示例：扩展行情 - 品种信息（get_instrument_info）。

``get_instrument_info(start, count)`` 按偏移量返回品种信息列表，每项是
``ExInstrumentInfo``（字段：``category, market, code, name, desc``）。
"""

from easy_tdx.ex import ExTdxClient


def main() -> None:
    with ExTdxClient.from_best_host() as client:
        infos = client.get_instrument_info(start=0, count=20)
        print(f"共取到 {len(infos)} 条：")
        for info in infos:
            print(
                f"  market={info.market:<3} category={info.category:<3} "
                f"{info.code:<8} {info.name}  {info.desc[:30]}"
            )


if __name__ == "__main__":
    main()
