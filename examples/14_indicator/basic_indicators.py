"""示例：技术指标（easy_tdx.indicator）。

指标计算是纯 Python 实现（无 IO），直接作用于 K 线 DataFrame。

- ``list_indicators()`` —— 列出所有可用指标及其输入/输出/默认参数；
- ``compute_indicators(df, indicators, params=None, keep_ohlcv=True,
  tail=None)`` —— 在 DataFrame 上计算指标列。

指标按所需输入自动分组：只依赖 ``close`` 的（MACD / RSI / BOLL ...）、
需要 ``high``/``low`` 的（KDJ / ATR / CCI ...）、需要 ``vol`` 的（OBV / VR）、
需要全部 OHLCV 的（MFI ...）。
"""

from easy_tdx import KlineCategory, Market, TdxClient
from easy_tdx.indicator import compute_indicators, list_indicators


def list_all() -> None:
    print("=== 可用指标 ===")
    for spec in list_indicators():
        print(
            f"  {spec['name']:<8} 输入={spec['inputs']} 输出={spec['outputs']} "
            f"默认参数={spec['default_params']}"
        )
        print(f"           {spec['description']}")


def compute() -> None:
    with TdxClient.from_best_host() as client:
        df = client.get_security_bars(
            Market.SH, "600519", KlineCategory.DAY, start=0, count=200
        )

    result = compute_indicators(
        df,
        indicators=["MACD", "KDJ", "RSI", "BOLL"],
        params={"MACD": {"SHORT": 12, "LONG": 26, "M": 9}},
    )
    print(f"列: {result.columns.tolist()}")
    print(result.tail(5).to_string(index=False))


def main() -> None:
    list_all()
    print()
    compute()


if __name__ == "__main__":
    main()
