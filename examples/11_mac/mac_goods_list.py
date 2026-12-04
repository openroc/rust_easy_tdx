"""示例：MAC 协议 - 扩展市场品种列表（get_goods_list）。

``get_goods_list(market, start=0, count=600)`` 返回某个扩展市场
（期货、港股、美股、基金等，``market`` 取 ``easy_tdx.ExMarket`` 枚举值）
下的品种列表。

.. note::

   公共 MAC 节点（``get_mac_hosts()``）目前已不再应答扩展市场品种列表
   命令，本示例在实盘上会读到超时。参考实现 ``easy_tdx`` 在同样的节点上
   同样超时，属于服务端限制，不是本项目的回归。
"""

from easy_tdx import ExMarket, MacClient


def main() -> None:
    with MacClient.from_best_host() as client:
        df = client.get_goods_list(ExMarket.HK_MAIN_BOARD, count=20)
        print(f"共 {len(df)} 行，列: {df.columns.tolist()}")
        print(df.head(20).to_string(index=False))


if __name__ == "__main__":
    main()
