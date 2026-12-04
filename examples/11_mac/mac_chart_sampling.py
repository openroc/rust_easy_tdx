"""示例：MAC 协议 - 分时采样（get_chart_sampling）。

``get_chart_sampling(market, code)`` 返回分时采样数据（240 个采样点），
用于画当日的分时走势。

.. note::

   公共 MAC 节点（``get_mac_hosts()``）目前已不再应答分时采样命令
   （0x122E），本示例在实盘上会读到超时。参考实现 ``easy_tdx`` 在同样
   的节点上同样超时，属于服务端限制，不是本项目的回归。
"""

from easy_tdx import MacClient, Market


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_chart_sampling(Market.SH, "600519")
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(10).to_string(index=False))


if __name__ == "__main__":
    main()
