"""扩展行情高层 API：ExTdxClient（同步）与 MacExClient（MAC 协议扩展市场）。

与 `easy_tdx.ex.client` / `easy_tdx.ex.mac_client` 保持接口一致，
底层协议实现由 Rust 扩展 `_core` 提供。
"""

from __future__ import annotations

import logging
from datetime import date
from typing import Any

import pandas as pd

from .. import _core, _df
from .._hosts import select_best_host
from .._async import AsyncClientBase
from ._hk_transaction import (
    fetch_all_hk_transactions,
    fetch_all_hk_transactions_async,
    fetch_hk_transactions,
    fetch_hk_transactions_async,
    is_hk_stock_market,
)
from .models import (
    ExInstrumentBar,
    ExInstrumentInfo,
    ExInstrumentQuote,
    ExMarketInfo,
    ExMinuteBar,
    ExTransactionRecord,
)

logger = logging.getLogger(__name__)

_DEFAULT_EX_PORT = 7727

# 传给 Rust 层表示“调试全字段”的哨兵位号（与 mac 侧一致）。
_DEBUG_FIELDS_SENTINEL = 0xFFFFFFFF


# --------------------------------------------------------------------------- #
# 离线解析（`*_from_bytes`）—— 与 A 股侧的同名助手一致，便于离线测试
# --------------------------------------------------------------------------- #


def markets_from_bytes(body: bytes) -> list[dict[str, Any]]:
    """解析扩展行情市场列表响应体。"""
    return _core.parse_ex_markets(body)


def instrument_count_from_bytes(body: bytes) -> int:
    """解析扩展行情商品总数响应体。"""
    return _core.parse_ex_instrument_count(body)


def instrument_info_from_bytes(body: bytes) -> list[dict[str, Any]]:
    """解析扩展行情商品信息响应体。"""
    return _core.parse_ex_instrument_info(body)


def instrument_quote_from_bytes(body: bytes) -> dict[str, Any] | None:
    """解析扩展行情五档报价响应体。"""
    return _core.parse_ex_instrument_quote(body)


def instrument_quote_list_from_bytes(body: bytes, category: int) -> list[dict[str, Any]]:
    """解析扩展行情行情列表响应体（category=3 期货，category=2 港股）。"""
    return _core.parse_ex_instrument_quote_list(body, category)


def instrument_bars_from_bytes(body: bytes, category: int) -> list[dict[str, Any]]:
    """解析扩展行情 K 线响应体（需指定 category 以确定时间戳格式）。"""
    return _core.parse_ex_instrument_bars(body, category)


def history_bars_range_from_bytes(body: bytes) -> list[dict[str, Any]]:
    """解析扩展行情历史 K 线响应体。"""
    return _core.parse_ex_history_bars_range(body)


def minute_time_from_bytes(body: bytes) -> list[dict[str, Any]]:
    """解析扩展行情当日分时响应体。"""
    return _core.parse_ex_minute_time(body)


def history_minute_time_from_bytes(body: bytes) -> list[dict[str, Any]]:
    """解析扩展行情历史分时响应体。"""
    return _core.parse_ex_history_minute_time(body)


def transaction_from_bytes(body: bytes) -> list[dict[str, Any]]:
    """解析扩展行情当日逐笔成交响应体。"""
    return _core.parse_ex_transaction_data(body)


def history_transaction_from_bytes(body: bytes) -> list[dict[str, Any]]:
    """解析扩展行情历史逐笔成交响应体。"""
    return _core.parse_ex_history_transaction_data(body)


def _quotes_to_df(result: list[dict[str, Any]]) -> pd.DataFrame:
    """将 MAC 报价行展开为 DataFrame。"""
    rows: list[dict[str, Any]] = []
    for item in result:
        row: dict[str, Any] = {
            "market": item["market"],
            "code": item["code"],
            "name": item["name"],
        }
        row.update({k: v for k, v in item.items() if k not in {"market", "code", "name"}})
        rows.append(row)
    return pd.DataFrame(rows) if rows else pd.DataFrame()


class ExTdxClient:
    """同步扩展行情客户端（期货、港股、外股等，端口 7727）。

    连接建立后会自动完成一次登录（msg 0x2454）；未登录的会话里服务器只应答
    ``get_instrument_count``，其余命令既不返回也不报错。

    使用示例::

        with ExTdxClient("61.152.107.141") as c:
            markets = c.get_markets()
            quote = c.get_instrument_quote(47, "IFL0")
    """

    def __init__(
        self,
        host: str | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        auto_reconnect: bool = True,
    ) -> None:
        self._host = host if host is not None else _core.get_best_ex_host()
        self._port = port
        self._timeout = timeout
        self._auto_reconnect = auto_reconnect
        self._client: Any = None
        # 是否为 MAC EX 模式（请求首字节被改写）：与底层 Rust 客户端一致。
        self._mac_ex_mode = False

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #

    @property
    def host(self) -> str:
        """当前连接的主机地址。"""
        if self._client is not None:
            return self._client.host
        return self._host

    @property
    def mac_ex_mode(self) -> bool:
        """是否为 MAC EX 模式（请求首字节由 ``0x1C`` 改写为 ``0x01``）。"""
        return self._mac_ex_mode

    @property
    def port(self) -> int:
        """当前连接端口。"""
        return self._port

    def _core_client(self) -> Any:
        """惰性创建底层客户端（首次使用时才真正建立连接）。"""
        if self._client is None:
            self._client = _core.ExTdxClient(
                self._host,
                self._port,
                self._timeout,
                self._auto_reconnect,
            )
        return self._client

    def connect(self) -> None:
        """建立连接。"""
        self._core_client()

    def close(self) -> None:
        """关闭连接。"""
        if self._client is not None:
            self._client.close()

    def disconnect(self) -> None:
        """关闭连接（close 的别名）。"""
        self.close()

    def ensure_connected(self) -> None:
        """验证连接存活，断线则自动重建。"""
        self._core_client().ensure_connected()

    def is_connected(self) -> bool:
        """当前是否持有可用连接。"""
        return self._client is not None and self._client.is_connected()

    def __enter__(self) -> ExTdxClient:
        self.connect()
        return self

    def __exit__(self, exc_type: Any, exc_val: Any, exc_tb: Any) -> None:
        self.close()

    @classmethod
    def from_best_host(
        cls,
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        ping_timeout: float = 5.0,
        auto_reconnect: bool = True,
    ) -> ExTdxClient:
        """测量所有扩展行情服务器延迟，选最低延迟建立连接。自动保存最佳主机。"""
        if hosts is None:
            hosts = _core.get_ex_hosts()
        ranked = _core.ExTdxClient.ping_all(hosts, port, ping_timeout)
        best = select_best_host(hosts, ranked, _core.save_best_ex_host)
        return cls(best, port, timeout, auto_reconnect)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
        return _core.ExTdxClient.ping_all(hosts, port, timeout)

    # ------------------------------------------------------------------ #
    # 市场信息
    # ------------------------------------------------------------------ #

    def get_markets(self) -> list[ExMarketInfo]:
        """获取扩展行情支持的市场列表。"""
        rows = self._core_client().get_markets()
        return [ExMarketInfo(**r) for r in rows]

    def get_instrument_count(self) -> int:
        """获取扩展行情商品总数。"""
        return int(self._core_client().get_instrument_count())

    def get_instrument_info(self, start: int, count: int = 100) -> list[ExInstrumentInfo]:
        """获取商品信息列表（分页）。"""
        rows = self._core_client().get_instrument_info(start, count)
        return [ExInstrumentInfo(**r) for r in rows]

    # ------------------------------------------------------------------ #
    # 行情
    # ------------------------------------------------------------------ #

    def get_instrument_quote(self, market: int, code: str) -> ExInstrumentQuote | None:
        """获取单个商品五档实时行情。"""
        row = self._core_client().get_instrument_quote(market, code)
        return ExInstrumentQuote(**row) if row is not None else None

    def get_instrument_quote_list(
        self,
        market: int,
        category: int,
        start: int = 0,
        count: int = 80,
    ) -> list[dict[str, Any]]:
        """按类别获取商品行情列表。"""
        return self._core_client().get_instrument_quote_list(market, category, start, count)

    # ------------------------------------------------------------------ #
    # K线
    # ------------------------------------------------------------------ #

    def get_instrument_bars(
        self,
        category: int,
        market: int,
        code: str,
        start: int = 0,
        count: int = 700,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> list[ExInstrumentBar]:
        """获取K线数据。

        Args:
            bar_time: 时间戳语义。 ``"start"``（默认）= bar 开始时间（通达信原始）；
                ``"end"`` = bar 右端点（与 Tushare/同花顺对齐）。仅分钟级周期生效。
        """
        rows = self._core_client().get_instrument_bars(category, market, code, start, count)
        bars = [ExInstrumentBar(**r) for r in rows]
        delta = _df.category_to_minutes(category)
        return _df.apply_bar_time_align_bars(
            bars, is_intraday=delta is not None, delta_minutes=delta, bar_time=bar_time
        )

    def get_history_instrument_bars_range(
        self,
        market: int,
        code: str,
        start_date: int,
        end_date: int,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> list[ExInstrumentBar]:
        """按日期范围获取历史K线。

        Note:
            ``bar_time="end"`` 需要知道每根 bar 的周期时长，但本接口按日期范围查询、
            不携带周期信息，无法推断。传入 ``"end"`` 时发出 warning 并原样返回（通达信
            原始开始时间）。如需对齐 Tushare，请改用 :meth:`get_instrument_bars`。
        """
        rows = self._core_client().get_history_instrument_bars_range(
            market, code, start_date, end_date
        )
        if bar_time == _df.BAR_TIME_END:
            logger.warning(
                "get_history_instrument_bars_range 不支持 bar_time='end'（缺少周期信息），"
                "原样返回通达信开始时间。"
            )
        return [ExInstrumentBar(**r) for r in rows]

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    def get_minute_time_data(self, market: int, code: str) -> list[ExMinuteBar]:
        """获取当日分时行情数据。"""
        rows = self._core_client().get_minute_time_data(market, code)
        return [ExMinuteBar(**r) for r in rows]

    def get_history_minute_time_data(
        self,
        market: int,
        code: str,
        date: int,
    ) -> list[ExMinuteBar]:
        """获取历史某日分时行情数据（date: YYYYMMDD）。"""
        rows = self._core_client().get_history_minute_time_data(market, code, date)
        return [ExMinuteBar(**r) for r in rows]

    # ------------------------------------------------------------------ #
    # 成交
    # ------------------------------------------------------------------ #

    def get_transaction_data(
        self,
        market: int,
        code: str,
        start: int = 0,
        count: int = 1800,
    ) -> list[ExTransactionRecord]:
        """获取当日分笔成交数据。"""
        rows = self._core_client().get_transaction_data(market, code, start, count)
        return [ExTransactionRecord(**r) for r in rows]

    def get_history_transaction_data(
        self,
        market: int,
        code: str,
        date: int,
        start: int = 0,
        count: int = 1800,
    ) -> list[ExTransactionRecord]:
        """获取历史某日分笔成交数据（date: YYYYMMDD）。"""
        rows = self._core_client().get_history_transaction_data(
            market, code, date, start, count
        )
        return [ExTransactionRecord(**r) for r in rows]


class MacExClient:
    """MAC 协议扩展市场客户端（期货、港股、外股等，端口 7727）。

    使用示例::

        with MacExClient() as c:
            df = c.goods_kline(47, "IFL0")
    """

    def __init__(
        self,
        host: str | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        auto_reconnect: bool = True,
    ) -> None:
        self._host = host if host is not None else _core.get_best_mac_ex_host()
        self._port = port
        self._timeout = timeout
        self._auto_reconnect = auto_reconnect
        self._client: Any = None
        # 是否为 MAC EX 模式（请求首字节被改写）：与底层 Rust 客户端一致。
        self._mac_ex_mode = True

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #

    @property
    def host(self) -> str:
        """当前连接的主机地址。"""
        if self._client is not None:
            return self._client.host
        return self._host

    @property
    def mac_ex_mode(self) -> bool:
        """是否为 MAC EX 模式（请求首字节由 ``0x1C`` 改写为 ``0x01``）。"""
        return self._mac_ex_mode

    @property
    def port(self) -> int:
        """当前连接端口。"""
        return self._port

    def _core_client(self) -> Any:
        """惰性创建底层客户端（连接后由 Rust 层自动完成 MAC EX 登录）。"""
        if self._client is None:
            client = _core.ExTdxClient(
                self._host,
                self._port,
                self._timeout,
                self._auto_reconnect,
                False,
                True,
            )
            self._client = client
        return self._client

    def connect(self) -> None:
        """建立连接（Rust 层会在连接后自动登录）。"""
        self._core_client()

    def close(self) -> None:
        """关闭连接。"""
        if self._client is not None:
            self._client.close()

    def disconnect(self) -> None:
        """关闭连接（close 的别名）。"""
        self.close()

    def ensure_connected(self) -> None:
        """验证连接存活，断线则自动重建（重建后 Rust 层会重新登录）。"""
        self._core_client().ensure_connected()

    def is_connected(self) -> bool:
        """当前是否持有可用连接。"""
        return self._client is not None and self._client.is_connected()

    def __enter__(self) -> MacExClient:
        self.connect()
        return self

    def __exit__(self, exc_type: Any, exc_val: Any, exc_tb: Any) -> None:
        self.close()

    @classmethod
    def from_best_host(
        cls,
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        ping_timeout: float = 5.0,
        auto_reconnect: bool = True,
    ) -> MacExClient:
        """测量所有 MAC EX 服务器延迟，选最低延迟建立连接。自动保存最佳主机。"""
        if hosts is None:
            hosts = _core.get_mac_ex_hosts()
        ranked = _core.ExTdxClient.ping_all(hosts, port, ping_timeout)
        best = select_best_host(hosts, ranked, _core.save_best_mac_ex_host)
        return cls(best, port, timeout, auto_reconnect)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
        return _core.ExTdxClient.ping_all(hosts or _core.get_mac_ex_hosts(), port, timeout)

    # ------------------------------------------------------------------ #
    # 商品列表
    # ------------------------------------------------------------------ #

    def goods_count(self, market: int | None = None) -> int:
        """获取商品总数。market=None 时返回全市场总数，否则返回指定市场的数量。"""
        client = self._core_client()
        if market is None:
            return int(client.get_instrument_count())
        offset = self._find_market_offset(market)
        if offset < 0:
            return 0
        total = int(client.get_instrument_count())
        n = 0
        page = 1000
        pos = offset
        while pos < total:
            batch = client.get_instrument_info(pos, page)
            if not batch:
                break
            for item in batch:
                if item["market"] == market:
                    n += 1
                elif item["market"] > market:
                    return n
            pos += page
        return n

    def goods_list(self, market: int, start: int = 0, count: int = 600) -> pd.DataFrame:
        """获取扩展市场商品列表（期货合约/港股/美股等）。

        Parameters
        ----------
        market : int
            市场代码，如 31（香港主板）。
        start : int
            市场内起始偏移。
        count : int
            请求数量。
        """
        client = self._core_client()
        offset = self._find_market_offset(market)
        if offset < 0:
            return pd.DataFrame()
        total = int(client.get_instrument_count())
        page_size = 1000
        collected: list[dict[str, Any]] = []
        skipped = 0
        pos = offset
        while pos < total and len(collected) < count:
            batch = client.get_instrument_info(pos, page_size)
            if not batch:
                break
            stop = False
            for item in batch:
                if item["market"] == market:
                    if skipped < start:
                        skipped += 1
                    else:
                        collected.append(item)
                        if len(collected) >= count:
                            stop = True
                            break
                elif item["market"] > market:
                    stop = True
                    break
            if stop:
                break
            pos += page_size
        return pd.DataFrame(collected) if collected else pd.DataFrame()

    def _find_market_offset(self, market: int) -> int:
        """二分查找定位指定市场在全局商品列表中的起始偏移。"""
        client = self._core_client()
        total = int(client.get_instrument_count())
        if total == 0:
            return -1
        lo, hi = 0, total
        while lo < hi:
            mid = (lo + hi) // 2
            items = client.get_instrument_info(mid, 1)
            if not items:
                hi = mid
                continue
            m = items[0]["market"]
            if m < market:
                lo = mid + 1
            else:
                hi = mid
        return lo

    # ------------------------------------------------------------------ #
    # 行情
    # ------------------------------------------------------------------ #

    def goods_quotes(
        self,
        stocks: list[tuple[int, str]],
        fields: Any = None,
    ) -> pd.DataFrame:
        """批量获取扩展市场自定义字段报价。

        Parameters
        ----------
        stocks : list[tuple[int, str]]
            ``[(market, code), ...]`` 列表，最多 80 只。
        fields : str | list[int] | None
            字段选择：``None`` 使用 COMMON 预设；字符串为预设名；列表为字段位号。
        """
        bits = _resolve_field_bits(fields)
        result = self._core_client().symbol_quotes(stocks, bits)
        return _quotes_to_df(result)

    def goods_quotes_list(
        self,
        market: int,
        start: int = 0,
        count: int = 100,
        sort_type: Any = None,
        sort_order: Any = None,
    ) -> pd.DataFrame:
        """获取扩展市场排序报价列表（通过商品列表 + 批量报价组合）。

        Parameters
        ----------
        market : int
            市场代码。
        start : int
            起始偏移。
        count : int
            返回条数（最大 80，受报价批量限制）。
        sort_type / sort_order:
            排序参数（预留接口，当前不会影响返回顺序）。
            参考实现也接收这两个参数但同样未使用。
        """
        page_size = min(count, 80)
        items_df = self.goods_list(market, start=start, count=page_size)
        if items_df.empty:
            return pd.DataFrame()
        stocks: list[tuple[int, str]] = [
            (market, str(code)) for code in items_df["code"].tolist()
        ]
        result = self._core_client().symbol_quotes(stocks, None)
        return _quotes_to_df(result)

    def goods_kline(
        self,
        market: int,
        code: str,
        period: int = 4,
        start: int = 0,
        count: int = 800,
        adjust: int = 0,
    ) -> pd.DataFrame:
        """获取扩展市场 K 线数据（支持复权）。

        Parameters
        ----------
        market : int
            市场代码。
        code : str
            证券代码。
        period : int
            K 线周期（``easy_tdx.mac.enums.Period``）。
        start : int
            起始偏移（0=最新）。
        count : int
            返回条数。
        adjust : int
            复权方式（``easy_tdx.mac.enums.Adjust``）。
        """
        rows = self._core_client().symbol_bar(market, code, period, 1, start, count, adjust)
        return _df.to_df(rows)

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    def goods_tick_chart(
        self,
        market: int,
        code: str,
        query_date: date | None = None,
    ) -> pd.DataFrame:
        """获取单日分时图。

        Parameters
        ----------
        market : int
            市场代码。
        code : str
            证券代码。
        query_date : date | None
            查询日期，None 表示今天。
        """
        ymd = _to_ymd(query_date)
        row = self._core_client().symbol_tick_chart(market, code, ymd)
        return _df.to_df([row])

    def goods_chart_sampling(
        self,
        market: int,
        code: str,
    ) -> pd.DataFrame:
        """获取分时缩略采样价格点（约 240 个点）。"""
        prices = self._core_client().chart_sampling(market, code)
        if not prices:
            return pd.DataFrame()
        return pd.DataFrame({"price": list(prices)})

    # ------------------------------------------------------------------ #
    # 成交
    # ------------------------------------------------------------------ #

    def goods_transaction(
        self,
        market: int,
        code: str,
        query_date: date | None = None,
        start: int = 0,
        count: int = 2000,
    ) -> pd.DataFrame:
        """获取逐笔成交数据。

        Parameters
        ----------
        market : int
            市场代码。
        code : str
            证券代码。
        query_date : date | None
            查询日期，None 表示今天。
        start : int
            起始偏移。**注意：通达信逐笔协议为倒序**——``start=0`` 指向最新一笔。
        count : int
            返回条数。港股单日成交常达数万笔，如需全天全部成交请用
            :meth:`goods_transaction_all`。
        """
        client = self._core_client()
        if is_hk_stock_market(market):
            result = fetch_hk_transactions(
                client, market, code, query_date, start, count
            )
            return _df.to_df(result)
        rows = client.symbol_transaction(market, code, _to_ymd(query_date), start, count)
        return _df.to_df(rows)

    def goods_transaction_all(
        self,
        market: int,
        code: str,
        query_date: date | None = None,
    ) -> pd.DataFrame:
        """获取港股某日**全部**逐笔成交（仅港股股票类市场，自动翻页取全天）。

        Raises
        ------
        ValueError
            ``market`` 不属于港股股票类市场时抛出。
        """
        if not is_hk_stock_market(market):
            raise ValueError(
                f"goods_transaction_all 仅支持港股股票类市场（HK_STOCK_MARKETS），"
                f"收到 market={market}；其他市场请用 goods_transaction。"
            )
        result = fetch_all_hk_transactions(self._core_client(), market, code, query_date)
        return _df.to_df(result)


def _to_ymd(query_date: date | None) -> int | None:
    """date → YYYYMMDD int（协议历史命令的日期参数格式）。"""
    if query_date is None:
        return None
    return query_date.year * 10000 + query_date.month * 100 + query_date.day


def _resolve_field_bits(fields: Any) -> list[int] | None:
    """把字段选择参数归一化为字段位号列表（None 表示 COMMON 预设）。

    支持三种写法：预设名字符串（``"COMMON"``）、位号列表（``[0x10, 0x20]``）、
    以及 `easy_tdx.mac` 的字段对象（``PresetField`` / ``FieldBit`` /
    ``FieldSelection``）。字符串既可以是预设名（``"DEBUG"``），也可以是
    单个字段名（``"OPEN"``）——与 `easy_tdx.mac` 的字段解析规则保持一致。

    调试全字段用哨兵位号 ``0xFFFFFFFF`` 表示，由 Rust 层还原成
    ``PresetField.DEBUG``（位图 20 字节 0xFF，与参考实现一致）。
    """
    if fields is None:
        return None
    if isinstance(fields, (list, tuple, set)):
        # 裸位号列表：去重并升序（位图与顺序无关，统一升序便于比对）。
        return sorted({int(f) for f in fields})

    from ..mac.enums import normalize_fields

    selection = normalize_fields(fields)
    if selection.debug:
        return [_DEBUG_FIELDS_SENTINEL]
    return sorted(set(selection.bits()))


# --------------------------------------------------------------------------- #
# 异步客户端
# --------------------------------------------------------------------------- #


class AsyncExTdxClient(AsyncClientBase):
    """异步扩展行情客户端（asyncio）。

    用法::

        async with AsyncExTdxClient() as client:
            quotes = await client.get_instrument_quote_list(0, 0, 80)

    与同步版语义一致：同一个客户端的并发调用在连接内
    串行执行；断线时 Rust 后端会按退避序列自动重连。

    底层是 Rust 扩展模块里的 **tokio 真异步**客户端：``await`` 期间 socket IO
    由扩展模块自带的 tokio 多线程运行时完成，不阻塞调用方线程。
    """

    def __init__(
        self,
        host: str | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        auto_reconnect: bool = True,
    ) -> None:
        """初始化客户端（**不会**立即连接，首次调用时惰性建连）。

        Args:
            host: 服务器地址，默认取配置中的最佳扩展行情主机。
            port: 端口，默认 7727。
            timeout: 超时秒数，默认 15。
            auto_reconnect: 断线是否自动重连。
        """
        self._inner = _core.PyAsyncExTdxClient(
            host, port, timeout, auto_reconnect, False, False
        )

    # ------------------------------------------------------------------ #
    # 工厂方法
    # ------------------------------------------------------------------ #

    @classmethod
    def from_best_host(
        cls,
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        ping_timeout: float = 5.0,
        auto_reconnect: bool = True,
    ) -> "AsyncExTdxClient":
        """测量所有扩展行情服务器延迟，选最低延迟建立连接。自动保存最佳主机。"""
        if hosts is None:
            hosts = _core.get_ex_hosts()
        ranked = _core.PyAsyncExTdxClient.ping_all(hosts, port, ping_timeout)
        best = select_best_host(hosts, ranked, _core.save_best_ex_host)
        return cls(best, port, timeout, auto_reconnect)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
        return _core.PyAsyncExTdxClient.ping_all(hosts, port, timeout)

    # ------------------------------------------------------------------ #
    # 连接信息
    # ------------------------------------------------------------------ #

    @property
    def host(self) -> str:
        """当前连接的主机地址。"""
        return self._inner.host

    @property
    def mac_ex_mode(self) -> bool:
        """是否为 MAC EX 模式（请求首字节由 ``0x1C`` 改写为 ``0x01``）。

        值直接取自底层 Rust 客户端，因此可以反映真实生效的模式位。
        """
        return bool(self._inner.mac_ex_mode)

    @property
    def port(self) -> int:
        """当前连接端口。"""
        return int(self._inner.port)

    # ------------------------------------------------------------------ #
    # 市场信息
    # ------------------------------------------------------------------ #

    async def get_markets(self) -> list[ExMarketInfo]:
        """获取扩展行情支持的市场列表。"""
        rows = await self._inner.get_markets()
        return [ExMarketInfo(**r) for r in rows]

    async def get_instrument_count(self) -> int:
        """获取扩展行情商品总数。"""
        return int(await self._inner.get_instrument_count())

    async def get_instrument_info(
        self, start: int, count: int = 100
    ) -> list[ExInstrumentInfo]:
        """获取商品信息列表（分页）。"""
        rows = await self._inner.get_instrument_info(start, count)
        return [ExInstrumentInfo(**r) for r in rows]

    # ------------------------------------------------------------------ #
    # 行情
    # ------------------------------------------------------------------ #

    async def get_instrument_quote(
        self, market: int, code: str
    ) -> ExInstrumentQuote | None:
        """获取单个商品五档实时行情。"""
        row = await self._inner.get_instrument_quote(market, code)
        return ExInstrumentQuote(**row) if row is not None else None

    async def get_instrument_quote_list(
        self,
        market: int,
        category: int,
        start: int = 0,
        count: int = 80,
    ) -> list[dict[str, Any]]:
        """按类别获取商品行情列表。"""
        return await self._inner.get_instrument_quote_list(market, category, start, count)

    # ------------------------------------------------------------------ #
    # K线
    # ------------------------------------------------------------------ #

    async def get_instrument_bars(
        self,
        category: int,
        market: int,
        code: str,
        start: int = 0,
        count: int = 700,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> list[ExInstrumentBar]:
        """获取K线数据。

        Args:
            bar_time: 时间戳语义。 ``"start"``（默认）= bar 开始时间（通达信原始）；
                ``"end"`` = bar 右端点（与 Tushare/同花顺对齐）。仅分钟级周期生效。
        """
        rows = await self._inner.get_instrument_bars(category, market, code, start, count)
        bars = [ExInstrumentBar(**r) for r in rows]
        delta = _df.category_to_minutes(category)
        return _df.apply_bar_time_align_bars(
            bars, is_intraday=delta is not None, delta_minutes=delta, bar_time=bar_time
        )

    async def get_history_instrument_bars_range(
        self,
        market: int,
        code: str,
        start_date: int,
        end_date: int,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> list[ExInstrumentBar]:
        """按日期范围获取历史K线。

        Note:
            ``bar_time="end"`` 需要知道每根 bar 的周期时长，但本接口按日期范围查询、
            不携带周期信息，无法推断。传入 ``"end"`` 时发出 warning 并原样返回（通达信
            原始开始时间）。如需对齐 Tushare，请改用 :meth:`get_instrument_bars`。
        """
        rows = await self._inner.get_history_instrument_bars_range(
            market, code, start_date, end_date
        )
        if bar_time == _df.BAR_TIME_END:
            logger.warning(
                "get_history_instrument_bars_range 不支持 bar_time='end'（缺少周期信息），"
                "原样返回通达信开始时间。"
            )
        return [ExInstrumentBar(**r) for r in rows]

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    async def get_minute_time_data(self, market: int, code: str) -> list[ExMinuteBar]:
        """获取当日分时行情数据。"""
        rows = await self._inner.get_minute_time_data(market, code)
        return [ExMinuteBar(**r) for r in rows]

    async def get_history_minute_time_data(
        self,
        market: int,
        code: str,
        date: int,
    ) -> list[ExMinuteBar]:
        """获取历史某日分时行情数据（date: YYYYMMDD）。"""
        rows = await self._inner.get_history_minute_time_data(market, code, date)
        return [ExMinuteBar(**r) for r in rows]

    # ------------------------------------------------------------------ #
    # 成交
    # ------------------------------------------------------------------ #

    async def get_transaction_data(
        self,
        market: int,
        code: str,
        start: int = 0,
        count: int = 1800,
    ) -> list[ExTransactionRecord]:
        """获取当日分笔成交数据。"""
        rows = await self._inner.get_transaction_data(market, code, start, count)
        return [ExTransactionRecord(**r) for r in rows]

    async def get_history_transaction_data(
        self,
        market: int,
        code: str,
        date: int,
        start: int = 0,
        count: int = 1800,
    ) -> list[ExTransactionRecord]:
        """获取历史某日分笔成交数据（date: YYYYMMDD）。"""
        rows = await self._inner.get_history_transaction_data(
            market, code, date, start, count
        )
        return [ExTransactionRecord(**r) for r in rows]


class AsyncMacExClient(AsyncClientBase):
    """异步 MAC 扩展行情客户端（asyncio）。

    用法::

        async with AsyncMacExClient() as client:
            df = await client.goods_kline(ExMarket.US_STOCK, "TSLA", Period.DAILY, count=10)

    与同步版语义一致：同一个客户端的并发调用在连接内
    串行执行；断线时 Rust 后端会按退避序列自动重连。

    底层是 Rust 扩展模块里的 **tokio 真异步**客户端：``await`` 期间 socket IO
    由扩展模块自带的 tokio 多线程运行时完成，不阻塞调用方线程。
    """

    def __init__(
        self,
        host: str | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        auto_reconnect: bool = True,
    ) -> None:
        """初始化客户端（**不会**立即连接，首次调用时惰性建连）。

        Args:
            host: 服务器地址，默认取配置中的最佳 MAC EX 主机。
            port: 端口，默认 7727。
            timeout: 超时秒数，默认 15。
            auto_reconnect: 断线是否自动重连。
        """
        self._inner = _core.PyAsyncExTdxClient(
            host, port, timeout, auto_reconnect, False, True
        )

    # ------------------------------------------------------------------ #
    # 工厂方法
    # ------------------------------------------------------------------ #

    @classmethod
    def from_best_host(
        cls,
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 15.0,
        ping_timeout: float = 5.0,
        auto_reconnect: bool = True,
    ) -> "AsyncMacExClient":
        """测量所有 MAC EX 服务器延迟，选最低延迟建立连接。自动保存最佳主机。"""
        if hosts is None:
            hosts = _core.get_mac_ex_hosts()
        ranked = _core.PyAsyncExTdxClient.ping_all(hosts, port, ping_timeout)
        best = select_best_host(hosts, ranked, _core.save_best_mac_ex_host)
        return cls(best, port, timeout, auto_reconnect)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int = _DEFAULT_EX_PORT,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
        return _core.PyAsyncExTdxClient.ping_all(
            hosts or _core.get_mac_ex_hosts(), port, timeout
        )

    # ------------------------------------------------------------------ #
    # 连接信息
    # ------------------------------------------------------------------ #

    @property
    def host(self) -> str:
        """当前连接的主机地址。"""
        return self._inner.host

    @property
    def mac_ex_mode(self) -> bool:
        """是否为 MAC EX 模式（请求首字节由 ``0x1C`` 改写为 ``0x01``）。

        值直接取自底层 Rust 客户端，因此可以反映真实生效的模式位。
        """
        return bool(self._inner.mac_ex_mode)

    @property
    def port(self) -> int:
        """当前连接端口。"""
        return int(self._inner.port)

    # ------------------------------------------------------------------ #
    # 商品列表
    # ------------------------------------------------------------------ #

    async def goods_count(self, market: int | None = None) -> int:
        """获取商品总数。market=None 时返回全市场总数，否则返回指定市场的数量。"""
        client = self._inner
        if market is None:
            return int(await client.get_instrument_count())
        offset = await self._find_market_offset(market)
        if offset < 0:
            return 0
        total = int(await client.get_instrument_count())
        n = 0
        page = 1000
        pos = offset
        while pos < total:
            batch = await client.get_instrument_info(pos, page)
            if not batch:
                break
            for item in batch:
                if item["market"] == market:
                    n += 1
                elif item["market"] > market:
                    return n
            pos += page
        return n

    async def goods_list(
        self, market: int, start: int = 0, count: int = 600
    ) -> pd.DataFrame:
        """获取扩展市场商品列表（期货合约/港股/美股等）。

        Parameters
        ----------
        market : int
            市场代码，如 31（香港主板）。
        start : int
            市场内起始偏移。
        count : int
            请求数量。
        """
        client = self._inner
        offset = await self._find_market_offset(market)
        if offset < 0:
            return pd.DataFrame()
        total = int(await client.get_instrument_count())
        page_size = 1000
        collected: list[dict[str, Any]] = []
        skipped = 0
        pos = offset
        while pos < total and len(collected) < count:
            batch = await client.get_instrument_info(pos, page_size)
            if not batch:
                break
            stop = False
            for item in batch:
                if item["market"] == market:
                    if skipped < start:
                        skipped += 1
                    else:
                        collected.append(item)
                        if len(collected) >= count:
                            stop = True
                            break
                elif item["market"] > market:
                    stop = True
                    break
            if stop:
                break
            pos += page_size
        return pd.DataFrame(collected) if collected else pd.DataFrame()

    async def _find_market_offset(self, market: int) -> int:
        """二分查找定位指定市场在全局商品列表中的起始偏移。"""
        client = self._inner
        total = int(await client.get_instrument_count())
        if total == 0:
            return -1
        lo, hi = 0, total
        while lo < hi:
            mid = (lo + hi) // 2
            items = await client.get_instrument_info(mid, 1)
            if not items:
                hi = mid
                continue
            m = items[0]["market"]
            if m < market:
                lo = mid + 1
            else:
                hi = mid
        return lo

    # ------------------------------------------------------------------ #
    # 行情
    # ------------------------------------------------------------------ #

    async def goods_quotes(
        self,
        stocks: list[tuple[int, str]],
        fields: Any = None,
    ) -> pd.DataFrame:
        """批量获取扩展市场自定义字段报价。

        Parameters
        ----------
        stocks : list[tuple[int, str]]
            ``[(market, code), ...]`` 列表，最多 80 只。
        fields : str | list[int] | None
            字段选择：``None`` 使用 COMMON 预设；字符串为预设名；列表为字段位号。
        """
        bits = _resolve_field_bits(fields)
        result = await self._inner.symbol_quotes(stocks, bits)
        return _quotes_to_df(result)

    async def goods_quotes_list(
        self,
        market: int,
        start: int = 0,
        count: int = 100,
        sort_type: Any = None,
        sort_order: Any = None,
    ) -> pd.DataFrame:
        """获取扩展市场排序报价列表（通过商品列表 + 批量报价组合）。

        Parameters
        ----------
        market : int
            市场代码。
        start : int
            起始偏移。
        count : int
            返回条数（最大 80，受报价批量限制）。
        sort_type / sort_order:
            排序参数（预留接口，当前不会影响返回顺序）。
            参考实现也接收这两个参数但同样未使用。
        """
        page_size = min(count, 80)
        items_df = await self.goods_list(market, start=start, count=page_size)
        if items_df.empty:
            return pd.DataFrame()
        stocks: list[tuple[int, str]] = [
            (market, str(code)) for code in items_df["code"].tolist()
        ]
        result = await self._inner.symbol_quotes(stocks, None)
        return _quotes_to_df(result)

    async def goods_kline(
        self,
        market: int,
        code: str,
        period: int = 4,
        start: int = 0,
        count: int = 800,
        adjust: int = 0,
    ) -> pd.DataFrame:
        """获取扩展市场 K 线数据（支持复权）。

        Parameters
        ----------
        market : int
            市场代码。
        code : str
            证券代码。
        period : int
            K 线周期（``easy_tdx.mac.enums.Period``）。
        start : int
            起始偏移（0=最新）。
        count : int
            返回条数。
        adjust : int
            复权方式（``easy_tdx.mac.enums.Adjust``）。
        """
        rows = await self._inner.symbol_bar(
            market, code, period, 1, start, count, adjust
        )
        return _df.to_df(rows)

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    async def goods_tick_chart(
        self,
        market: int,
        code: str,
        query_date: date | None = None,
    ) -> pd.DataFrame:
        """获取单日分时图。

        Parameters
        ----------
        market : int
            市场代码。
        code : str
            证券代码。
        query_date : date | None
            查询日期，None 表示今天。
        """
        ymd = _to_ymd(query_date)
        row = await self._inner.symbol_tick_chart(market, code, ymd)
        return _df.to_df([row])

    async def goods_chart_sampling(
        self,
        market: int,
        code: str,
    ) -> pd.DataFrame:
        """获取分时缩略采样价格点（约 240 个点）。"""
        prices = await self._inner.chart_sampling(market, code)
        if not prices:
            return pd.DataFrame()
        return pd.DataFrame({"price": list(prices)})

    # ------------------------------------------------------------------ #
    # 成交
    # ------------------------------------------------------------------ #

    async def goods_transaction(
        self,
        market: int,
        code: str,
        query_date: date | None = None,
        start: int = 0,
        count: int = 2000,
    ) -> pd.DataFrame:
        """获取逐笔成交数据。

        Parameters
        ----------
        market : int
            市场代码。
        code : str
            证券代码。
        query_date : date | None
            查询日期，None 表示今天。
        start : int
            起始偏移。**注意：通达信逐笔协议为倒序**——``start=0`` 指向最新一笔。
        count : int
            返回条数。港股单日成交常达数万笔，如需全天全部成交请用
            :meth:`goods_transaction_all`。
        """
        client = self._inner
        if is_hk_stock_market(market):
            result = await fetch_hk_transactions_async(
                client, market, code, query_date, start, count
            )
            return _df.to_df(result)
        rows = await client.symbol_transaction(
            market, code, _to_ymd(query_date), start, count
        )
        return _df.to_df(rows)

    async def goods_transaction_all(
        self,
        market: int,
        code: str,
        query_date: date | None = None,
    ) -> pd.DataFrame:
        """获取港股某日**全部**逐笔成交（仅港股股票类市场，自动翻页取全天）。

        Raises
        ------
        ValueError
            ``market`` 不属于港股股票类市场时抛出。
        """
        if not is_hk_stock_market(market):
            raise ValueError(
                f"goods_transaction_all 仅支持港股股票类市场（HK_STOCK_MARKETS），"
                f"收到 market={market}；其他市场请用 goods_transaction。"
            )
        result = await fetch_all_hk_transactions_async(
            self._inner, market, code, query_date
        )
        return _df.to_df(result)
