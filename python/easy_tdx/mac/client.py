"""MAC 协议高层 API：MacClient（同步）。

与参考实现 ``easy_tdx.mac.client.MacClient`` 的用法一致：
构造后 ``connect()``（或使用 ``with`` 语句）建立连接，各 ``get_*`` 方法
返回 pandas DataFrame，列名/列序与参考实现保持一致。

底层协议实现由 Rust 扩展 ``easy_tdx._core`` 提供。
"""

from __future__ import annotations

import logging
from dataclasses import asdict
from types import TracebackType
from typing import Any

import pandas as pd

from .. import _df
from .._hosts import select_best_host
from .._async import AsyncClientBase
from .enums import (
    Adjust,
    BoardType,
    Category,
    FieldBit,
    FilterType,
    Period,
    PresetField,
    SortOrder,
    SortType,
    normalize_fields,
)
from .models import (
    AuctionItem,
    BelongBoardInfo,
    BoardInfo,
    CapitalFlowData,
    FileMeta,
    GoodsItem,
    KlineOffsetInfo,
    MacBar,
    MacMultiTickChart,
    MacMultiTickDay,
    MacQuoteField,
    MacSymbolInfo,
    MacTick,
    MacTickChart,
    MacTransaction,
    ServerSession,
    UnusualItem,
)

from .. import _core
__all__ = ["MacClient"]

_KLINE_PAGE_SIZE = 700
_BOARD_MEMBERS_PAGE_SIZE = 80
_TRANSACTION_PAGE_SIZE = 1000
_BOARD_LIST_PAGE_SIZE = 150
_DEFAULT_UNUSUAL_COUNT = 600
_DEFAULT_GOODS_COUNT = 600

# 传给 Rust 层表示“调试全字段”的哨兵位号。
_DEBUG_FIELDS_SENTINEL = 0xFFFFFFFF

# XDXR 缓存最大条数（超过后淘汰最旧条目）。
_XDXR_CACHE_MAX_ENTRIES = 64

_logger = logging.getLogger(__name__)


# =========================================================================== #
# 字段选择
# =========================================================================== #


def _fields_to_bits(fields: Any) -> list[int] | None:
    """把字段选择转换为 Rust 层使用的位号列表。

    ``None`` 表示“使用命令自身的默认预设”；否则返回位号列表，
    调试全字段用哨兵值 ``0xFFFFFFFF`` 表示。
    """
    if fields is None:
        return None
    selection = normalize_fields(fields)
    if selection.debug:
        return [_DEBUG_FIELDS_SENTINEL]
    return selection.bits()


def _standard_pool_host() -> str:
    """挑一个**标准协议**节点（不是 MAC 节点）用于 XDXR 等标准协议请求。

    配置里的 ``best_host`` 可能被 :meth:`MacClient.from_best_host` 覆盖成 MAC
    节点（参考实现同样共用 ``best_host`` 这个键），而 MAC 节点不响应 XDXR
    （0x0c1f）。这里在 best_host 不属于标准节点池时退回标准池的首个节点。
    """
    best = _core.get_best_host()
    known = _core.get_known_hosts()
    if best in known:
        return best
    return known[0] if known else best


def _exclude_flags_bits(exclude_flags: Any) -> list[int]:
    """把排除标志转换为 Rust 层使用的位号列表，并校验 1 字节上限。

    排除标志在线上只占 1 字节，各位之和超过 255 时参考实现会抛
    ``struct.error``；这里提前报错，避免回绕成另一种过滤条件。
    """
    flags = [int(f) for f in (exclude_flags or [])]
    total = sum(flags)
    if total > 0xFF:
        raise ValueError(f"排除标志之和 {total} 超出 1 字节可表示范围（0..=255）")
    return flags


# =========================================================================== #
# 数据整形辅助
# =========================================================================== #


def _convert_board_code(board_symbol: str) -> int:
    """将用户可见的板块代码转换为服务器协议代码。

    转换规则（来自 opentdx exchange_board_code）::

        US0401   → 30401   (30000 + N)
        HK0283   → 20283   (20000 + N)
        000686   → 31686   (31000 + N)
        399372   → 30372   (N - 399000 + 30000)
        899050   → 32050   (N - 899000 + 32000)
        880686   → 20686   (N - 880000 + 20000)
        其他      → int(N)
    """
    s = board_symbol.strip()
    if s.startswith("US"):
        return 30000 + int(s[2:])
    if s.startswith("HK"):
        return 20000 + int(s[2:])
    if len(s) == 6:
        if s.startswith("88"):
            return int(s) - 880000 + 20000
        if s.startswith("399"):
            return int(s) - 399000 + 30000
        if s.startswith("899"):
            return int(s) - 899000 + 32000
        if s.startswith("000"):
            return 31000 + int(s)
    return int(s)


def _quote_to_model(row: dict[str, Any]) -> MacQuoteField:
    """把 Rust 层返回的扁平行还原为 ``MacQuoteField``。"""
    return MacQuoteField(
        market=row["market"],
        code=row["code"],
        name=row["name"],
        fields={k: v for k, v in row.items() if k not in ("market", "code", "name")},
    )


def _flatten_quote_fields(quotes: list[MacQuoteField]) -> list[dict[str, Any]]:
    """将 MacQuoteField 展平为 DataFrame 友好的 dict 列表。"""
    rows: list[dict[str, Any]] = []
    for q in quotes:
        d: dict[str, Any] = {"market": q.market, "code": q.code, "name": q.name}
        d.update(q.fields)
        rows.append(d)
    return rows


def _quotes_to_df(quotes: list[MacQuoteField]) -> pd.DataFrame:
    """报价列表 → DataFrame（列：market/code/name + 各字段）。"""
    return pd.DataFrame(_flatten_quote_fields(quotes))


def _flatten_tick_chart(chart: MacTickChart) -> list[dict[str, Any]]:
    """将 MacTickChart 的 ticks 展平为 DataFrame 行。"""
    rows: list[dict[str, Any]] = []
    for tick in chart.charts:
        rows.append(asdict(tick))
    return rows


def _flatten_multi_tick_chart(chart: MacMultiTickChart) -> list[dict[str, Any]]:
    """将 MacMultiTickChart 的所有天的 ticks 展平为 DataFrame 行。"""
    rows: list[dict[str, Any]] = []
    for day in chart.charts:
        for tick in day.ticks:
            d = asdict(tick)
            d["date"] = day.date
            d["pre_close"] = day.pre_close
            rows.append(d)
    return rows


def _tick_chart_from_dict(d: dict[str, Any]) -> MacTickChart:
    data = dict(d)
    data["charts"] = [MacTick(**t) for t in data.get("charts") or []]
    return MacTickChart(**data)


def _multi_tick_chart_from_dict(d: dict[str, Any]) -> MacMultiTickChart:
    data = dict(d)
    data["charts"] = [_multi_tick_day_from_dict(x) for x in data.get("charts") or []]
    return MacMultiTickChart(**data)


def _multi_tick_day_from_dict(d: dict[str, Any]) -> MacMultiTickDay:
    data = dict(d)
    data["ticks"] = [MacTick(**t) for t in data.get("ticks") or []]
    return MacMultiTickDay(**data)


# =========================================================================== #
# 同步客户端
# =========================================================================== #


class MacClient:
    """同步 MAC 协议客户端，支持 IP 优选与断线自动重连。

    使用示例::

        with MacClient("121.36.248.138") as c:
            df = c.get_stock_kline(0, "600000", Period.DAILY, count=100)

        # 自动选延迟最低的 MAC 服务器
        with MacClient.from_best_host() as c:
            df = c.get_board_list()
    """

    def __init__(
        self,
        host: str | None = None,
        port: int | None = None,
        timeout: float | None = None,
        auto_reconnect: bool = True,
        heartbeat_interval: float = 15.0,
        strict_host: bool = False,
    ) -> None:
        """初始化客户端（**不会**立即连接）。

        Args:
            host: 服务器地址，默认取配置中的最佳主机。
            port: 端口，默认 7709（MAC 协议）。
            timeout: 超时秒数。
            auto_reconnect: 断线是否自动重连。
            heartbeat_interval: 心跳间隔秒数，0 表示关闭。
            strict_host: 只使用指定主机，不做故障转移。
        """
        self._inner = _core.MacClient(
            host,
            port,
            timeout,
            auto_reconnect,
            heartbeat_interval,
            strict_host,
        )
        self._host = host
        self._port = port
        self._timeout = timeout
        # XDXR（除权除息）记录缓存：(market, code) -> DataFrame。
        # 仅在服务端 QFQ 返回异常（负价）时用于本地前复权重算。
        # 缓存上限：一次进程内可能拉取大量标的的 XDXR，
        # 不限制会让内存无界增长（超过上限时淘汰最旧的一条）。
        self._xdxr_cache: dict[tuple[int, str], pd.DataFrame] = {}

    # ------------------------------------------------------------------ #
    # 工厂方法
    # ------------------------------------------------------------------ #

    @classmethod
    def from_best_host(
        cls,
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float | None = None,
        ping_timeout: float = 5.0,
        auto_reconnect: bool = True,
        heartbeat_interval: float = 15.0,
    ) -> "MacClient":
        """测量所有 MAC 服务器延迟，选最低延迟的建立客户端。自动保存最佳主机。"""
        core = _core
        if hosts is None:
            hosts = core.get_mac_hosts()
        if port is None:
            port = core.get_port()
        if timeout is None:
            timeout = core.get_timeout()
        ranked = core.MacClient.ping_all(list(hosts), port, ping_timeout)
        best = select_best_host(hosts, ranked, core.save_best_host)
        return cls(best, port, timeout, auto_reconnect, heartbeat_interval)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """测量多台 MAC 服务器延迟，返回按延迟排序的 (host, seconds) 列表。"""
        core = _core
        if hosts is None:
            hosts = core.get_mac_hosts()
        if port is None:
            port = core.get_port()
        return core.MacClient.ping_all(list(hosts), port, timeout)

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #

    @property
    def host(self) -> str:
        """当前连接的主机地址。"""
        return self._inner.host

    @property
    def port(self) -> int:
        """当前使用的端口。"""
        return self._inner.port

    def is_connected(self) -> bool:
        """当前是否持有可用连接。"""
        return self._inner.is_connected()

    def connect(self) -> None:
        """建立连接。"""
        self._inner.connect()

    def close(self) -> None:
        """关闭连接。"""
        self._inner.close()

    def disconnect(self) -> None:
        """Alias for close()."""
        self.close()

    def ensure_connected(self) -> None:
        """验证连接存活，断线则自动重建。"""
        self._inner.ensure_connected()

    def __enter__(self) -> "MacClient":
        self.connect()
        return self

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_val: BaseException | None,
        exc_tb: TracebackType | None,
    ) -> None:
        self.close()

    # ------------------------------------------------------------------ #
    # 报价
    # ------------------------------------------------------------------ #

    def get_stock_quotes(
        self,
        stocks: list[tuple[int, str]],
        fields: Any = None,
    ) -> pd.DataFrame:
        """批量获取自定义字段报价（最多80只/次）。

        Args:
            stocks: [(market, code), ...] 列表。
            fields: 字段选择，默认 ``PresetField.COMMON``。
        """
        rows = self._inner.symbol_quotes(
            [(int(m), str(c)) for m, c in stocks], _fields_to_bits(fields)
        )
        return _quotes_to_df([_quote_to_model(r) for r in rows])

    def get_stock_quotes_list(
        self,
        category: Category,
        start: int = 0,
        count: int = 80,
        sort_type: SortType = SortType.CHANGE_PCT,
        sort_order: SortOrder = SortOrder.DESC,
        exclude_flags: list[FilterType] | None = None,
        fields: Any = None,
    ) -> pd.DataFrame:
        """获取市场分类报价列表（自动分页）。

        Args:
            category: 市场分类（如 ``Category.A`` / ``Category.SH`` / ``Category.KCB``）。
            start: 起始偏移。
            count: 请求总数。
            sort_type: 排序字段。
            sort_order: 排序方向。
            exclude_flags: 过滤标志列表。
            fields: 请求字段集合，默认 ``PresetField.BASIC + PresetField.VOLUME``。
        """
        if fields is None:
            fields = PresetField.BASIC + PresetField.VOLUME
        flags = _exclude_flags_bits(exclude_flags)
        all_quotes: list[MacQuoteField] = []
        fetched = 0
        offset = start

        while fetched < count:
            # 每页按剩余数量重新计算，避免最后一页超出 count。
            page_size = min(count - fetched, _BOARD_MEMBERS_PAGE_SIZE)
            rows = self._inner.board_members_quotes(
                int(category),
                int(sort_type),
                int(sort_order),
                offset,
                page_size,
                _fields_to_bits(fields),
                flags,
            )
            batch = [_quote_to_model(r) for r in rows]
            if not batch:
                break
            all_quotes = batch + all_quotes
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _quotes_to_df(all_quotes)

    # ------------------------------------------------------------------ #
    # QFQ 本地重算（服务端 QFQ 对深层历史返回负价时的兜底）
    # ------------------------------------------------------------------ #

    def _fetch_kline_pages(
        self,
        market: int,
        code: str,
        period: Period,
        start: int,
        count: int,
        times: int,
        fq: Adjust,
    ) -> list[MacBar]:
        """分页拉取指定复权类型的 K 线（返回 oldest→newest 的 MacBar 列表）。"""
        all_bars: list[MacBar] = []
        fetched = 0
        offset = start
        while fetched < count:
            page_size = min(count - fetched, _KLINE_PAGE_SIZE)
            rows = self._inner.symbol_bar(
                market,
                code,
                int(period),
                times,
                offset,
                page_size,
                int(fq),
            )
            bars = [MacBar(**r) for r in rows]
            if not bars:
                break
            all_bars = bars + all_bars
            fetched += len(bars)
            offset += len(bars)
            if len(bars) < page_size:
                break
        return all_bars

    def _fetch_xdxr_records(self, market: int, code: str) -> pd.DataFrame | None:
        """通过主协议客户端（TdxClient）拉取除权除息记录。

        MAC 主机池不响应 XDXR（0x0c1f），需连标准节点池。
        结果按 (market, code) 缓存。失败返回 None（调用方降级）。
        """
        key = (market, code)
        if key in self._xdxr_cache:
            return self._xdxr_cache[key]
        try:
            # 函数内 import 避免循环依赖（client 依赖 mac，mac 不应依赖 client）
            from ..client import TdxClient
            from ..models.enums import Market

            # 直接连配置里的最佳主机：from_best_host() 会先并发测速全部节点，
            # 在 QFQ 重算场景下会变成“每只股票一次全节点测速”的请求风暴。
            # 但配置里的 best_host 可能被 MacClient.from_best_host() 覆盖成
            # MAC 节点（参考实现同样共用这个键），而 MAC 节点不响应 XDXR，
            # 因此这里要确认主机属于标准节点池，否则退回标准池的首个节点。
            with TdxClient(host=_standard_pool_host()) as tc:
                xd = tc.get_xdxr_info(Market(market), code)
        except Exception as exc:  # noqa: BLE001 - 降级，不中断 kline 获取
            _logger.warning(
                "QFQ 本地重算：获取 %s %s XDXR 失败，降级返回服务端 QFQ：%s",
                market,
                code,
                exc,
            )
            return None
        if xd is None or xd.empty:
            return None
        if len(self._xdxr_cache) >= _XDXR_CACHE_MAX_ENTRIES:
            # dict 保持插入顺序，淘汰最旧的一条。
            self._xdxr_cache.pop(next(iter(self._xdxr_cache)))
        self._xdxr_cache[key] = xd
        return xd

    def _local_recompute_qfq(
        self,
        df: pd.DataFrame,
        market: int,
        code: str,
    ) -> pd.DataFrame:
        """对 QFQ 异常的 K 线用 NONE + XDXR 本地重算前复权。"""
        from .adjust import apply_forward_adjust, has_bad_prices

        xd = self._fetch_xdxr_records(market, code)
        if xd is None:
            return df
        out = apply_forward_adjust(df, xd)
        if has_bad_prices(out):
            _logger.warning("QFQ 本地重算后 %s %s 仍含非法价格，降级返回服务端 QFQ", market, code)
            return df
        _logger.warning(
            "QFQ 本地重算：%s %s 服务端深层历史返回负价，已用 NONE+XDXR 重算前复权",
            market,
            code,
        )
        return out

    # ------------------------------------------------------------------ #
    # K 线（支持复权）
    # ------------------------------------------------------------------ #

    def get_stock_kline(
        self,
        market: int,
        code: str,
        period: Period = Period.DAILY,
        start: int = 0,
        count: int = 800,
        times: int = 1,
        adjust: Adjust = Adjust.NONE,
        *,
        bar_time: str = "start",
    ) -> pd.DataFrame:
        """获取 K 线数据（自动分页，每页最多 700 条）。

        Args:
            market: 市场代码。
            code: 股票代码。
            period: K 线周期。
            start: 起始偏移（0 = 最新）。
            count: 总请求条数。
            times: 周期倍数（``Period.MINS`` / ``Period.DAYS`` 时有效）。
            adjust: 复权方式。
            bar_time: 时间戳语义。``"start"``（默认）= bar 开始时间；
                ``"end"`` = bar 右端点。仅对分钟级周期生效。
        """
        all_bars = self._fetch_kline_pages(market, code, period, start, count, times, adjust)
        df = _df.to_df(all_bars)

        # QFQ 兜底：服务端对深层历史可能返回负价/零价，此时用 NONE+XDXR 本地重算。
        if adjust == Adjust.QFQ and not df.empty:
            from .adjust import has_bad_prices

            if has_bad_prices(df):
                none_bars = self._fetch_kline_pages(
                    market, code, period, start, count, times, Adjust.NONE
                )
                df = _df.to_df(none_bars) if none_bars else df
                if not df.empty:
                    df = self._local_recompute_qfq(df, market, code)

        delta = _df.period_to_minutes(int(period), times)
        is_intraday = delta is not None
        return _df.apply_bar_time_align_df(
            df,
            is_intraday=is_intraday,
            delta_minutes=delta,
            bar_time=bar_time,
            has_time_columns=False,
        )

    def get_stock_kline_with_indicators(
        self,
        market: int,
        code: str,
        indicators: list[str],
        period: Period = Period.DAILY,
        count: int = 30,
        adjust: Adjust = Adjust.QFQ,
        params: dict[str, dict[str, int | float]] | None = None,
        *,
        bar_time: str = "start",
    ) -> pd.DataFrame:
        """获取 K 线数据并计算技术指标。

        自动获取足够的历史数据用于指标预热（EMA 至少需要 120 周期）。

        Args:
            market: 市场代码。
            code: 股票代码。
            indicators: 指标名称列表，如 ``["MACD", "KDJ"]``。
            period: K 线周期。
            count: 返回条数（默认30）。
            adjust: 复权方式（默认前复权）。
            params: 可选指标参数覆盖。
            bar_time: 见 :meth:`get_stock_kline`。
        """
        from ..indicator import compute_indicators

        fetch_count = max(120 + count, 200)
        df = self.get_stock_kline(
            market, code, period=period, count=fetch_count, adjust=adjust, bar_time=bar_time
        )
        if df.empty:
            return df
        return compute_indicators(df, indicators, params, tail=count)

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    def get_tick_chart(
        self,
        market: int,
        code: str,
        date: int | None = None,
    ) -> pd.DataFrame:
        """获取单日分时图。

        Args:
            market: 市场代码。
            code: 股票代码。
            date: 查询日期（YYYYMMDD），None 表示今天。
        """
        chart = _tick_chart_from_dict(self._inner.symbol_tick_chart(market, code, date))
        return pd.DataFrame(_flatten_tick_chart(chart))

    def get_tick_charts(
        self,
        market: int,
        code: str,
        date: int | None = None,
        days: int = 5,
    ) -> pd.DataFrame:
        """获取多日分时图（最多 5 天）。

        Args:
            market: 市场代码。
            code: 股票代码。
            date: 起始日期（YYYYMMDD），None 表示从最新交易日开始。
            days: 天数。
        """
        chart = _multi_tick_chart_from_dict(
            self._inner.tick_charts(market, code, date, days)
        )
        return pd.DataFrame(_flatten_multi_tick_chart(chart))

    def get_chart_sampling(self, market: int, code: str) -> pd.DataFrame:
        """获取分时缩略采样价格点（240 个点）。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        prices = self._inner.chart_sampling(market, code)
        return pd.DataFrame({"price": prices})

    # ------------------------------------------------------------------ #
    # 逐笔成交
    # ------------------------------------------------------------------ #

    def get_transactions(
        self,
        market: int,
        code: str,
        count: int = 2000,
        start: int = 0,
        date: int | None = None,
    ) -> pd.DataFrame:
        """获取逐笔成交数据（自动分页）。

        Args:
            market: 市场代码。
            code: 股票代码。
            count: 请求总数。
            start: 起始偏移。
            date: 查询日期（YYYYMMDD），None 表示今天。
        """
        rows = self._inner.symbol_transaction(
            market, code, date, start, min(count, _TRANSACTION_PAGE_SIZE)
        )
        all_items = [MacTransaction(**r) for r in rows]
        fetched = len(all_items)
        offset = start + fetched

        while fetched < count:
            page_size = min(count - fetched, _TRANSACTION_PAGE_SIZE)
            rows = self._inner.symbol_transaction(market, code, date, offset, page_size)
            batch = [MacTransaction(**r) for r in rows]
            if not batch:
                break
            all_items.extend(batch)
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _df.to_df(all_items)

    # ------------------------------------------------------------------ #
    # 个股信息
    # ------------------------------------------------------------------ #

    def get_symbol_info(self, market: int, code: str) -> pd.DataFrame:
        """获取个股简要特征快照。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        info = MacSymbolInfo(**self._inner.symbol_info(market, code))
        return _df.to_df(info)

    # ------------------------------------------------------------------ #
    # 板块
    # ------------------------------------------------------------------ #

    def get_board_list(
        self,
        board_type: BoardType = BoardType.ALL,
        count: int = 10000,
    ) -> pd.DataFrame:
        """获取板块列表（自动分页）。

        Args:
            board_type: 板块类型。
            count: 请求总数。
        """
        rows = self._inner.board_list(int(board_type), 0, min(count, _BOARD_LIST_PAGE_SIZE))
        all_items = [BoardInfo(**r) for r in rows]
        fetched = len(all_items)
        offset = fetched

        while fetched < count:
            page_size = min(count - fetched, _BOARD_LIST_PAGE_SIZE)
            rows = self._inner.board_list(int(board_type), offset, page_size)
            batch = [BoardInfo(**r) for r in rows]
            if not batch:
                break
            all_items.extend(batch)
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _df.to_df(all_items)

    def get_board_members(
        self,
        board_symbol: str,
        count: int = 100000,
        sort_type: SortType = SortType.CHANGE_PCT,
        sort_order: SortOrder = SortOrder.DESC,
        fields: Any = PresetField.COMMON,
        exclude_flags: list[FilterType] | None = None,
    ) -> pd.DataFrame:
        """获取板块成分股报价（自动分页）。

        Args:
            board_symbol: 板块代码（如 "881001"）。
            count: 请求总数。
            sort_type: 排序字段。
            sort_order: 排序方向。
            fields: 字段选择。
            exclude_flags: 过滤标志列表。
        """
        board_code = _convert_board_code(board_symbol)
        flags = _exclude_flags_bits(exclude_flags)
        all_quotes: list[MacQuoteField] = []
        fetched = 0
        offset = 0

        while fetched < count:
            page_size = min(count - fetched, _BOARD_MEMBERS_PAGE_SIZE)
            rows = self._inner.board_members_quotes(
                board_code,
                int(sort_type),
                int(sort_order),
                offset,
                page_size,
                _fields_to_bits(fields),
                flags,
            )
            batch = [_quote_to_model(r) for r in rows]
            if not batch:
                break
            all_quotes = batch + all_quotes
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _quotes_to_df(all_quotes)

    def get_belong_board(self, market: int, code: str) -> pd.DataFrame:
        """获取个股所属板块列表。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        rows = self._inner.symbol_belong_board(market, code)
        return _df.to_df([BelongBoardInfo(**r) for r in rows])

    def get_board_summary(
        self,
        board_symbol: str,
        sort_type: SortType = SortType.CHANGE_PCT,
        sort_order: SortOrder = SortOrder.DESC,
    ) -> dict[str, Any]:
        """获取板块汇总：总成交金额、主力资金流向等（聚合成分股数据）。

        Returns:
            包含 ``member_count`` / ``amount`` / ``vol`` / ``main_net_amount`` /
            ``main_net_3d`` / ``main_net_5d`` / ``up_count`` / ``down_count`` /
            ``members`` 的字典。
        """
        fields = (
            PresetField.BASIC
            + FieldBit.AMOUNT
            + FieldBit.MAIN_NET_AMOUNT
            + FieldBit.MAIN_NET_3D_AMOUNT
            + FieldBit.MAIN_NET_5D_AMOUNT
        )
        df = self.get_board_members(
            board_symbol,
            sort_type=sort_type,
            sort_order=sort_order,
            fields=fields,
        )

        agg_keys = ("amount", "main_net_amount", "main_net_3d_amount", "main_net_5d_amount")
        numeric_cols = [c for c in agg_keys if c in df.columns]
        sums = df[numeric_cols].sum() if numeric_cols else pd.Series(dtype=float)

        close_col = "close" if "close" in df.columns else None
        pre_close_col = "pre_close" if "pre_close" in df.columns else None
        if close_col and pre_close_col:
            diff = df[close_col] - df[pre_close_col]
            up_count = int((diff > 0).sum())
            down_count = int((diff < 0).sum())
        else:
            up_count = down_count = 0

        return {
            "member_count": len(df),
            "amount": float(sums.get("amount", 0.0)),
            "vol": int(df["vol"].sum()) if "vol" in df.columns else 0,
            "main_net_amount": float(sums.get("main_net_amount", 0.0)),
            "main_net_3d": float(sums.get("main_net_3d_amount", 0.0)),
            "main_net_5d": float(sums.get("main_net_5d_amount", 0.0)),
            "up_count": up_count,
            "down_count": down_count,
            "members": df,
        }

    def get_board_ranking(
        self,
        board_type: BoardType = BoardType.HY,
        top_n: int = 50,
        sort_by: str = "change_pct",
        ascending: bool = False,
    ) -> pd.DataFrame:
        """获取板块涨跌幅排行榜（含成交额、成交量、资金流入流出、涨跌家数）。"""
        _VALID_SORT = {"change_pct", "amount", "main_net_amount", "vol"}
        if sort_by not in _VALID_SORT:
            raise ValueError(f"sort_by 必须是 {_VALID_SORT} 之一， got {sort_by!r}")

        boards_df = self.get_board_list(board_type)
        if boards_df.empty:
            return pd.DataFrame()

        # 从 board_list 的 price / pre_close 计算涨跌幅
        if "price" in boards_df.columns and "pre_close" in boards_df.columns:
            pre = boards_df["pre_close"].replace(0, float("nan"))
            boards_df["change_pct"] = (boards_df["price"] - boards_df["pre_close"]) / pre * 100
        else:
            boards_df["change_pct"] = 0.0

        # 按涨跌幅初排，取 top_n 减少后续聚合开销
        boards_df = boards_df.sort_values("change_pct", ascending=ascending).head(top_n)

        rows: list[dict[str, Any]] = []
        for _, row in boards_df.iterrows():
            code = str(row["code"])
            summary = self.get_board_summary(code)
            rows.append(
                {
                    "code": code,
                    "name": row.get("name", ""),
                    "change_pct": round(float(row.get("change_pct", 0.0)), 2),
                    "amount": summary["amount"],
                    "vol": summary["vol"],
                    "main_net_amount": summary["main_net_amount"],
                    "up_count": summary["up_count"],
                    "down_count": summary["down_count"],
                    "member_count": summary["member_count"],
                }
            )

        result = pd.DataFrame(rows)
        if not result.empty:
            result = result.sort_values(sort_by, ascending=ascending).reset_index(drop=True)
        return result

    def get_board_change_ranking(
        self,
        board_type: BoardType = BoardType.HY,
        target_date: int | None = None,
        days: int = 20,
        top_n: int | None = None,
        ascending: bool = False,
    ) -> pd.DataFrame:
        """获取板块 N 日涨跌幅排行榜。"""
        if days < 1:
            raise ValueError(f"days 必须 >= 1，got {days}")

        boards_df = self.get_board_list(board_type)
        if boards_df.empty:
            return pd.DataFrame(columns=["code", "name", "close_end", "close_start", "change_pct"])

        fetch_count = days + 10  # 缓冲节假日
        target_ts: pd.Timestamp | None = None
        if target_date is not None:
            target_ts = pd.Timestamp(
                year=target_date // 10000,
                month=(target_date // 100) % 100,
                day=target_date % 100,
            )

        rows: list[dict[str, Any]] = []
        for _, row in boards_df.iterrows():
            board_code = str(row["code"])
            board_market = int(row["market"]) if "market" in row.index else 1
            try:
                kline_df = self.get_stock_kline(
                    market=board_market,
                    code=board_code,
                    period=Period.DAILY,
                    count=fetch_count,
                    adjust=Adjust.NONE,
                )
            except Exception:
                _logger.debug("板块 %s K线获取失败，跳过", board_code, exc_info=True)
                continue

            if kline_df.empty or len(kline_df) < 2:
                continue

            kline_df = kline_df.sort_values("datetime").reset_index(drop=True)

            if target_ts is not None:
                mask = kline_df["datetime"] <= target_ts
                if not mask.any():
                    continue
                end_pos = int(mask[mask].index[-1])
            else:
                end_pos = len(kline_df) - 1

            start_pos = max(0, end_pos - days)
            close_end = float(kline_df.loc[end_pos, "close"])
            close_start = float(kline_df.loc[start_pos, "close"])
            if close_start == 0:
                continue

            change_pct = round((close_end - close_start) / close_start * 100, 2)
            rows.append(
                {
                    "code": board_code,
                    "name": row.get("name", ""),
                    "close_end": close_end,
                    "close_start": close_start,
                    "change_pct": change_pct,
                }
            )

        result = pd.DataFrame(
            rows, columns=["code", "name", "close_end", "close_start", "change_pct"]
        )
        if not result.empty:
            result = result.sort_values("change_pct", ascending=ascending)
            if top_n is not None:
                result = result.head(top_n)
            result = result.reset_index(drop=True)
        return result

    # ------------------------------------------------------------------ #
    # 资金流向
    # ------------------------------------------------------------------ #

    def get_capital_flow(self, market: int, code: str) -> pd.DataFrame:
        """获取个股资金流向。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        data = self._inner.symbol_capital_flow(market, code)
        if data is None:
            return pd.DataFrame()
        return _df.to_df(CapitalFlowData(**data))

    # ------------------------------------------------------------------ #
    # 集合竞价
    # ------------------------------------------------------------------ #

    def get_auction(self, market: int, code: str) -> pd.DataFrame:
        """获取集合竞价数据。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        rows = self._inner.symbol_auction(market, code)
        return _df.to_df([AuctionItem(**r) for r in rows])

    # ------------------------------------------------------------------ #
    # 异动
    # ------------------------------------------------------------------ #

    def get_unusual(
        self,
        market: int,
        start: int = 0,
        count: int = 0,
    ) -> pd.DataFrame:
        """获取市场异动数据。

        Args:
            market: 市场代码。
            start: 起始偏移。
            count: 请求数量（0 表示使用默认值 600）。
        """
        rows = self._inner.unusual(market, start, count or _DEFAULT_UNUSUAL_COUNT)
        return _df.to_df([UnusualItem(**r) for r in rows])

    # ------------------------------------------------------------------ #
    # 服务器信息
    # ------------------------------------------------------------------ #

    def get_server_info(self) -> pd.DataFrame:
        """获取服务器交易时段信息。"""
        data = self._inner.server_info()
        info = ServerSession(
            today=data["today"],
            last_trading_day=data["last_trading_day"],
            sessions_1=[dict(s) for s in data.get("sessions_1") or []],
            sessions_2=[dict(s) for s in data.get("sessions_2") or []],
            market_param_1=data.get("market_param_1", 0),
            market_param_2=data.get("market_param_2", 0),
        )
        return _df.to_df(info)

    def get_kline_offset(
        self,
        offset: int = 0,
        count: int = 128000,
    ) -> pd.DataFrame:
        """获取 K 线数据偏移信息。

        Args:
            offset: 偏移量。
            count: 请求数量。
        """
        info = KlineOffsetInfo(**self._inner.kline_offset(offset, count))
        return _df.to_df(info)

    # ------------------------------------------------------------------ #
    # 文件操作
    # ------------------------------------------------------------------ #

    def get_file_meta(self, filename: str) -> pd.DataFrame:
        """查询远程文件元信息。

        Args:
            filename: 远程文件名。
        """
        meta = FileMeta(**self._inner.file_list(filename))
        return _df.to_df(meta)

    def download_file_chunk(
        self,
        filename: str,
        index: int,
        offset: int,
        size: int,
    ) -> bytes:
        """下载远程文件的一个分片。

        Args:
            filename: 远程文件名。
            index: 分段序号（1-based）。
            offset: 字节偏移。
            size: 请求块大小。
        """
        return bytes(self._inner.file_download(filename, index, offset, size))

    def download_file(
        self,
        filename: str,
        filesize: int = 0,
    ) -> bytearray:
        """下载完整远程文件。

        Args:
            filename: 远程文件名。
            filesize: 预期文件大小（0 表示自动检测）。
        """
        if filesize <= 0:
            meta = FileMeta(**self._inner.file_list(filename))
            filesize = meta.size

        full_data = bytearray()
        chunk_size = 30000
        pos = 0
        idx = 1

        while pos < filesize:
            chunk = bytes(self._inner.file_download(filename, idx, pos, chunk_size))
            if not chunk:
                break
            full_data.extend(chunk)
            pos += len(chunk)
            idx += 1
            if len(chunk) < chunk_size:
                break

        return full_data

    # ------------------------------------------------------------------ #
    # 扩展市场
    # ------------------------------------------------------------------ #

    def get_goods_list(
        self,
        market: int,
        start: int = 0,
        count: int = _DEFAULT_GOODS_COUNT,
    ) -> pd.DataFrame:
        """获取扩展市场（期货/期权等）商品列表。

        Args:
            market: 扩展市场代码（``ExMarket`` 枚举值）。
            start: 起始偏移。
            count: 请求数量（最大 1000）。
        """
        rows = self._inner.goods_list(market, start, count)
        return _df.to_df([GoodsItem(**r) for r in rows])


# --------------------------------------------------------------------------- #
# 异步客户端
# --------------------------------------------------------------------------- #


class AsyncMacClient(AsyncClientBase):
    """异步 MAC 行情客户端（asyncio）。

    用法::

        async with AsyncMacClient() as client:
            df = await client.get_stock_kline(0, "600000", Period.DAILY, count=10)

    与同步版语义一致：方法名、参数顺序、默认值、返回值与 :class:`MacClient`
    完全相同，区别只在于数据方法都是协程；同一个客户端的并发调用在连接内
    串行执行；断线时 Rust 后端会按退避序列自动重连。

    底层是 Rust 扩展模块里的 **tokio 真异步**客户端：``await`` 期间 socket IO
    由扩展模块自带的 tokio 多线程运行时完成，不阻塞调用方线程。

    ``from_best_host`` / ``ping_all`` 仍是同步方法（节点测速本身就是阻塞
    调用，参考实现也是如此），建议在协程外调用。
    """

    def __init__(
        self,
        host: str | None = None,
        port: int | None = None,
        timeout: float | None = None,
        auto_reconnect: bool = True,
        heartbeat_interval: float = 15.0,
        strict_host: bool = False,
    ) -> None:
        """初始化客户端（**不会**立即连接，首次调用时惰性建连）。

        Args:
            host: 服务器地址，默认取配置中的最佳主机。
            port: 端口，默认 7709（MAC 协议）。
            timeout: 超时秒数。
            auto_reconnect: 断线是否自动重连。
            heartbeat_interval: 心跳间隔秒数，0 表示关闭。
            strict_host: 只使用指定主机，不做故障转移。
        """
        self._inner = _core.PyAsyncMacClient(
            host,
            port,
            timeout,
            auto_reconnect,
            heartbeat_interval,
            strict_host,
        )
        self._host = host
        self._port = port
        self._timeout = timeout
        # XDXR（除权除息）记录缓存：(market, code) -> DataFrame。
        # 仅在服务端 QFQ 返回异常（负价）时用于本地前复权重算。
        # 缓存上限：一次进程内可能拉取大量标的的 XDXR，
        # 不限制会让内存无界增长（超过上限时淘汰最旧的一条）。
        self._xdxr_cache: dict[tuple[int, str], pd.DataFrame] = {}

    # ------------------------------------------------------------------ #
    # 工厂方法
    # ------------------------------------------------------------------ #

    @classmethod
    def from_best_host(
        cls,
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float | None = None,
        ping_timeout: float = 5.0,
        auto_reconnect: bool = True,
        heartbeat_interval: float = 15.0,
    ) -> "AsyncMacClient":
        """测量所有 MAC 服务器延迟，选最低延迟的建立客户端。自动保存最佳主机。"""
        core = _core
        if hosts is None:
            hosts = core.get_mac_hosts()
        if port is None:
            port = core.get_port()
        if timeout is None:
            timeout = core.get_timeout()
        ranked = core.PyAsyncMacClient.ping_all(list(hosts), port, ping_timeout)
        best = select_best_host(hosts, ranked, core.save_best_host)
        return cls(best, port, timeout, auto_reconnect, heartbeat_interval)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """测量多台 MAC 服务器延迟，返回按延迟排序的 (host, seconds) 列表。"""
        core = _core
        if hosts is None:
            hosts = core.get_mac_hosts()
        if port is None:
            port = core.get_port()
        return core.PyAsyncMacClient.ping_all(list(hosts), port, timeout)

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #

    async def connect(self) -> None:
        """建立连接（已连接时先关闭旧连接，与 :meth:`MacClient.connect` 一致）。"""
        await self._inner.connect()

    @property
    def host(self) -> str:
        """当前连接的主机地址。"""
        return self._inner.host

    @property
    def port(self) -> int:
        """当前使用的端口。"""
        return self._inner.port

    # ------------------------------------------------------------------ #
    # 报价
    # ------------------------------------------------------------------ #

    async def get_stock_quotes(
        self,
        stocks: list[tuple[int, str]],
        fields: Any = None,
    ) -> pd.DataFrame:
        """批量获取自定义字段报价（最多80只/次）。

        Args:
            stocks: [(market, code), ...] 列表。
            fields: 字段选择，默认 ``PresetField.COMMON``。
        """
        rows = await self._inner.symbol_quotes(
            [(int(m), str(c)) for m, c in stocks], _fields_to_bits(fields)
        )
        return _quotes_to_df([_quote_to_model(r) for r in rows])

    async def get_stock_quotes_list(
        self,
        category: Category,
        start: int = 0,
        count: int = 80,
        sort_type: SortType = SortType.CHANGE_PCT,
        sort_order: SortOrder = SortOrder.DESC,
        exclude_flags: list[FilterType] | None = None,
        fields: Any = None,
    ) -> pd.DataFrame:
        """获取市场分类报价列表（自动分页）。

        Args:
            category: 市场分类（如 ``Category.A`` / ``Category.SH`` / ``Category.KCB``）。
            start: 起始偏移。
            count: 请求总数。
            sort_type: 排序字段。
            sort_order: 排序方向。
            exclude_flags: 过滤标志列表。
            fields: 请求字段集合，默认 ``PresetField.BASIC + PresetField.VOLUME``。
        """
        if fields is None:
            fields = PresetField.BASIC + PresetField.VOLUME
        flags = _exclude_flags_bits(exclude_flags)
        all_quotes: list[MacQuoteField] = []
        fetched = 0
        offset = start

        while fetched < count:
            # 每页按剩余数量重新计算，避免最后一页超出 count。
            page_size = min(count - fetched, _BOARD_MEMBERS_PAGE_SIZE)
            rows = await self._inner.board_members_quotes(
                int(category),
                int(sort_type),
                int(sort_order),
                offset,
                page_size,
                _fields_to_bits(fields),
                flags,
            )
            batch = [_quote_to_model(r) for r in rows]
            if not batch:
                break
            all_quotes = batch + all_quotes
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _quotes_to_df(all_quotes)

    # ------------------------------------------------------------------ #
    # QFQ 本地重算（服务端 QFQ 对深层历史返回负价时的兜底）
    # ------------------------------------------------------------------ #

    async def _fetch_kline_pages(
        self,
        market: int,
        code: str,
        period: Period,
        start: int,
        count: int,
        times: int,
        fq: Adjust,
    ) -> list[MacBar]:
        """分页拉取指定复权类型的 K 线（返回 oldest→newest 的 MacBar 列表）。"""
        all_bars: list[MacBar] = []
        fetched = 0
        offset = start
        while fetched < count:
            page_size = min(count - fetched, _KLINE_PAGE_SIZE)
            rows = await self._inner.symbol_bar(
                market,
                code,
                int(period),
                times,
                offset,
                page_size,
                int(fq),
            )
            bars = [MacBar(**r) for r in rows]
            if not bars:
                break
            all_bars = bars + all_bars
            fetched += len(bars)
            offset += len(bars)
            if len(bars) < page_size:
                break
        return all_bars

    async def _fetch_xdxr_records(self, market: int, code: str) -> pd.DataFrame | None:
        """通过主协议客户端（TdxClient）拉取除权除息记录。

        MAC 主机池不响应 XDXR（0x0c1f），需连标准节点池。
        结果按 (market, code) 缓存。失败返回 None（调用方降级）。
        """
        key = (market, code)
        if key in self._xdxr_cache:
            return self._xdxr_cache[key]
        try:
            # 函数内 import 避免循环依赖（client 依赖 mac，mac 不应依赖 client）
            from ..client import AsyncTdxClient
            from ..models.enums import Market

            # 直接连配置里的最佳主机：from_best_host() 会先并发测速全部节点，
            # 在 QFQ 重算场景下会变成“每只股票一次全节点测速”的请求风暴。
            # 但配置里的 best_host 可能被 MacClient.from_best_host() 覆盖成
            # MAC 节点（参考实现同样共用这个键），而 MAC 节点不响应 XDXR，
            # 因此这里要确认主机属于标准节点池，否则退回标准池的首个节点。
            async with AsyncTdxClient(host=_standard_pool_host()) as tc:
                xd = await tc.get_xdxr_info(Market(market), code)
        except Exception as exc:  # noqa: BLE001 - 降级，不中断 kline 获取
            _logger.warning(
                "QFQ 本地重算：获取 %s %s XDXR 失败，降级返回服务端 QFQ：%s",
                market,
                code,
                exc,
            )
            return None
        if xd is None or xd.empty:
            return None
        if len(self._xdxr_cache) >= _XDXR_CACHE_MAX_ENTRIES:
            # dict 保持插入顺序，淘汰最旧的一条。
            self._xdxr_cache.pop(next(iter(self._xdxr_cache)))
        self._xdxr_cache[key] = xd
        return xd

    async def _local_recompute_qfq(
        self,
        df: pd.DataFrame,
        market: int,
        code: str,
    ) -> pd.DataFrame:
        """对 QFQ 异常的 K 线用 NONE + XDXR 本地重算前复权。"""
        from .adjust import apply_forward_adjust, has_bad_prices

        xd = await self._fetch_xdxr_records(market, code)
        if xd is None:
            return df
        out = apply_forward_adjust(df, xd)
        if has_bad_prices(out):
            _logger.warning("QFQ 本地重算后 %s %s 仍含非法价格，降级返回服务端 QFQ", market, code)
            return df
        _logger.warning(
            "QFQ 本地重算：%s %s 服务端深层历史返回负价，已用 NONE+XDXR 重算前复权",
            market,
            code,
        )
        return out

    # ------------------------------------------------------------------ #
    # K 线（支持复权）
    # ------------------------------------------------------------------ #

    async def get_stock_kline(
        self,
        market: int,
        code: str,
        period: Period = Period.DAILY,
        start: int = 0,
        count: int = 800,
        times: int = 1,
        adjust: Adjust = Adjust.NONE,
        *,
        bar_time: str = "start",
    ) -> pd.DataFrame:
        """获取 K 线数据（自动分页，每页最多 700 条）。

        Args:
            market: 市场代码。
            code: 股票代码。
            period: K 线周期。
            start: 起始偏移（0 = 最新）。
            count: 总请求条数。
            times: 周期倍数（``Period.MINS`` / ``Period.DAYS`` 时有效）。
            adjust: 复权方式。
            bar_time: 时间戳语义。``"start"``（默认）= bar 开始时间；
                ``"end"`` = bar 右端点。仅对分钟级周期生效。
        """
        all_bars = await self._fetch_kline_pages(
            market, code, period, start, count, times, adjust
        )
        df = _df.to_df(all_bars)

        # QFQ 兜底：服务端对深层历史可能返回负价/零价，此时用 NONE+XDXR 本地重算。
        if adjust == Adjust.QFQ and not df.empty:
            from .adjust import has_bad_prices

            if has_bad_prices(df):
                none_bars = await self._fetch_kline_pages(
                    market, code, period, start, count, times, Adjust.NONE
                )
                df = _df.to_df(none_bars) if none_bars else df
                if not df.empty:
                    df = await self._local_recompute_qfq(df, market, code)

        delta = _df.period_to_minutes(int(period), times)
        is_intraday = delta is not None
        return _df.apply_bar_time_align_df(
            df,
            is_intraday=is_intraday,
            delta_minutes=delta,
            bar_time=bar_time,
            has_time_columns=False,
        )

    async def get_stock_kline_with_indicators(
        self,
        market: int,
        code: str,
        indicators: list[str],
        period: Period = Period.DAILY,
        count: int = 30,
        adjust: Adjust = Adjust.QFQ,
        params: dict[str, dict[str, int | float]] | None = None,
        *,
        bar_time: str = "start",
    ) -> pd.DataFrame:
        """获取 K 线数据并计算技术指标。

        自动获取足够的历史数据用于指标预热（EMA 至少需要 120 周期）。

        Args:
            market: 市场代码。
            code: 股票代码。
            indicators: 指标名称列表，如 ``["MACD", "KDJ"]``。
            period: K 线周期。
            count: 返回条数（默认30）。
            adjust: 复权方式（默认前复权）。
            params: 可选指标参数覆盖。
            bar_time: 见 :meth:`get_stock_kline`。
        """
        from ..indicator import compute_indicators

        fetch_count = max(120 + count, 200)
        df = await self.get_stock_kline(
            market, code, period=period, count=fetch_count, adjust=adjust, bar_time=bar_time
        )
        if df.empty:
            return df
        return compute_indicators(df, indicators, params, tail=count)

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    async def get_tick_chart(
        self,
        market: int,
        code: str,
        date: int | None = None,
    ) -> pd.DataFrame:
        """获取单日分时图。

        Args:
            market: 市场代码。
            code: 股票代码。
            date: 查询日期（YYYYMMDD），None 表示今天。
        """
        chart = _tick_chart_from_dict(await self._inner.symbol_tick_chart(market, code, date))
        return pd.DataFrame(_flatten_tick_chart(chart))

    async def get_tick_charts(
        self,
        market: int,
        code: str,
        date: int | None = None,
        days: int = 5,
    ) -> pd.DataFrame:
        """获取多日分时图（最多 5 天）。

        Args:
            market: 市场代码。
            code: 股票代码。
            date: 起始日期（YYYYMMDD），None 表示从最新交易日开始。
            days: 天数。
        """
        chart = _multi_tick_chart_from_dict(
            await self._inner.tick_charts(market, code, date, days)
        )
        return pd.DataFrame(_flatten_multi_tick_chart(chart))

    async def get_chart_sampling(self, market: int, code: str) -> pd.DataFrame:
        """获取分时缩略采样价格点（240 个点）。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        prices = await self._inner.chart_sampling(market, code)
        return pd.DataFrame({"price": prices})

    # ------------------------------------------------------------------ #
    # 逐笔成交
    # ------------------------------------------------------------------ #

    async def get_transactions(
        self,
        market: int,
        code: str,
        count: int = 2000,
        start: int = 0,
        date: int | None = None,
    ) -> pd.DataFrame:
        """获取逐笔成交数据（自动分页）。

        Args:
            market: 市场代码。
            code: 股票代码。
            count: 请求总数。
            start: 起始偏移。
            date: 查询日期（YYYYMMDD），None 表示今天。
        """
        rows = await self._inner.symbol_transaction(
            market, code, date, start, min(count, _TRANSACTION_PAGE_SIZE)
        )
        all_items = [MacTransaction(**r) for r in rows]
        fetched = len(all_items)
        offset = start + fetched

        while fetched < count:
            page_size = min(count - fetched, _TRANSACTION_PAGE_SIZE)
            rows = await self._inner.symbol_transaction(market, code, date, offset, page_size)
            batch = [MacTransaction(**r) for r in rows]
            if not batch:
                break
            all_items.extend(batch)
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _df.to_df(all_items)

    # ------------------------------------------------------------------ #
    # 个股信息
    # ------------------------------------------------------------------ #

    async def get_symbol_info(self, market: int, code: str) -> pd.DataFrame:
        """获取个股简要特征快照。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        info = MacSymbolInfo(**await self._inner.symbol_info(market, code))
        return _df.to_df(info)

    # ------------------------------------------------------------------ #
    # 板块
    # ------------------------------------------------------------------ #

    async def get_board_list(
        self,
        board_type: BoardType = BoardType.ALL,
        count: int = 10000,
    ) -> pd.DataFrame:
        """获取板块列表（自动分页）。

        Args:
            board_type: 板块类型。
            count: 请求总数。
        """
        rows = await self._inner.board_list(
            int(board_type), 0, min(count, _BOARD_LIST_PAGE_SIZE)
        )
        all_items = [BoardInfo(**r) for r in rows]
        fetched = len(all_items)
        offset = fetched

        while fetched < count:
            page_size = min(count - fetched, _BOARD_LIST_PAGE_SIZE)
            rows = await self._inner.board_list(int(board_type), offset, page_size)
            batch = [BoardInfo(**r) for r in rows]
            if not batch:
                break
            all_items.extend(batch)
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _df.to_df(all_items)

    async def get_board_members(
        self,
        board_symbol: str,
        count: int = 100000,
        sort_type: SortType = SortType.CHANGE_PCT,
        sort_order: SortOrder = SortOrder.DESC,
        fields: Any = PresetField.COMMON,
        exclude_flags: list[FilterType] | None = None,
    ) -> pd.DataFrame:
        """获取板块成分股报价（自动分页）。

        Args:
            board_symbol: 板块代码（如 "881001"）。
            count: 请求总数。
            sort_type: 排序字段。
            sort_order: 排序方向。
            fields: 字段选择。
            exclude_flags: 过滤标志列表。
        """
        board_code = _convert_board_code(board_symbol)
        flags = _exclude_flags_bits(exclude_flags)
        all_quotes: list[MacQuoteField] = []
        fetched = 0
        offset = 0

        while fetched < count:
            page_size = min(count - fetched, _BOARD_MEMBERS_PAGE_SIZE)
            rows = await self._inner.board_members_quotes(
                board_code,
                int(sort_type),
                int(sort_order),
                offset,
                page_size,
                _fields_to_bits(fields),
                flags,
            )
            batch = [_quote_to_model(r) for r in rows]
            if not batch:
                break
            all_quotes = batch + all_quotes
            fetched += len(batch)
            offset += len(batch)
            if len(batch) < page_size:
                break

        return _quotes_to_df(all_quotes)

    async def get_belong_board(self, market: int, code: str) -> pd.DataFrame:
        """获取个股所属板块列表。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        rows = await self._inner.symbol_belong_board(market, code)
        return _df.to_df([BelongBoardInfo(**r) for r in rows])

    async def get_board_summary(
        self,
        board_symbol: str,
        sort_type: SortType = SortType.CHANGE_PCT,
        sort_order: SortOrder = SortOrder.DESC,
    ) -> dict[str, Any]:
        """获取板块汇总：总成交金额、主力资金流向等（聚合成分股数据）。

        Returns:
            包含 ``member_count`` / ``amount`` / ``vol`` / ``main_net_amount`` /
            ``main_net_3d`` / ``main_net_5d`` / ``up_count`` / ``down_count`` /
            ``members`` 的字典。
        """
        fields = (
            PresetField.BASIC
            + FieldBit.AMOUNT
            + FieldBit.MAIN_NET_AMOUNT
            + FieldBit.MAIN_NET_3D_AMOUNT
            + FieldBit.MAIN_NET_5D_AMOUNT
        )
        df = await self.get_board_members(
            board_symbol,
            sort_type=sort_type,
            sort_order=sort_order,
            fields=fields,
        )

        agg_keys = ("amount", "main_net_amount", "main_net_3d_amount", "main_net_5d_amount")
        numeric_cols = [c for c in agg_keys if c in df.columns]
        sums = df[numeric_cols].sum() if numeric_cols else pd.Series(dtype=float)

        close_col = "close" if "close" in df.columns else None
        pre_close_col = "pre_close" if "pre_close" in df.columns else None
        if close_col and pre_close_col:
            diff = df[close_col] - df[pre_close_col]
            up_count = int((diff > 0).sum())
            down_count = int((diff < 0).sum())
        else:
            up_count = down_count = 0

        return {
            "member_count": len(df),
            "amount": float(sums.get("amount", 0.0)),
            "vol": int(df["vol"].sum()) if "vol" in df.columns else 0,
            "main_net_amount": float(sums.get("main_net_amount", 0.0)),
            "main_net_3d": float(sums.get("main_net_3d_amount", 0.0)),
            "main_net_5d": float(sums.get("main_net_5d_amount", 0.0)),
            "up_count": up_count,
            "down_count": down_count,
            "members": df,
        }

    async def get_board_ranking(
        self,
        board_type: BoardType = BoardType.HY,
        top_n: int = 50,
        sort_by: str = "change_pct",
        ascending: bool = False,
    ) -> pd.DataFrame:
        """获取板块涨跌幅排行榜（含成交额、成交量、资金流入流出、涨跌家数）。"""
        _VALID_SORT = {"change_pct", "amount", "main_net_amount", "vol"}
        if sort_by not in _VALID_SORT:
            raise ValueError(f"sort_by 必须是 {_VALID_SORT} 之一， got {sort_by!r}")

        boards_df = await self.get_board_list(board_type)
        if boards_df.empty:
            return pd.DataFrame()

        # 从 board_list 的 price / pre_close 计算涨跌幅
        if "price" in boards_df.columns and "pre_close" in boards_df.columns:
            pre = boards_df["pre_close"].replace(0, float("nan"))
            boards_df["change_pct"] = (boards_df["price"] - boards_df["pre_close"]) / pre * 100
        else:
            boards_df["change_pct"] = 0.0

        # 按涨跌幅初排，取 top_n 减少后续聚合开销
        boards_df = boards_df.sort_values("change_pct", ascending=ascending).head(top_n)

        rows: list[dict[str, Any]] = []
        for _, row in boards_df.iterrows():
            code = str(row["code"])
            summary = await self.get_board_summary(code)
            rows.append(
                {
                    "code": code,
                    "name": row.get("name", ""),
                    "change_pct": round(float(row.get("change_pct", 0.0)), 2),
                    "amount": summary["amount"],
                    "vol": summary["vol"],
                    "main_net_amount": summary["main_net_amount"],
                    "up_count": summary["up_count"],
                    "down_count": summary["down_count"],
                    "member_count": summary["member_count"],
                }
            )

        result = pd.DataFrame(rows)
        if not result.empty:
            result = result.sort_values(sort_by, ascending=ascending).reset_index(drop=True)
        return result

    async def get_board_change_ranking(
        self,
        board_type: BoardType = BoardType.HY,
        target_date: int | None = None,
        days: int = 20,
        top_n: int | None = None,
        ascending: bool = False,
    ) -> pd.DataFrame:
        """获取板块 N 日涨跌幅排行榜。"""
        if days < 1:
            raise ValueError(f"days 必须 >= 1，got {days}")

        boards_df = await self.get_board_list(board_type)
        if boards_df.empty:
            return pd.DataFrame(columns=["code", "name", "close_end", "close_start", "change_pct"])

        fetch_count = days + 10  # 缓冲节假日
        target_ts: pd.Timestamp | None = None
        if target_date is not None:
            target_ts = pd.Timestamp(
                year=target_date // 10000,
                month=(target_date // 100) % 100,
                day=target_date % 100,
            )

        rows: list[dict[str, Any]] = []
        for _, row in boards_df.iterrows():
            board_code = str(row["code"])
            board_market = int(row["market"]) if "market" in row.index else 1
            try:
                kline_df = await self.get_stock_kline(
                    market=board_market,
                    code=board_code,
                    period=Period.DAILY,
                    count=fetch_count,
                    adjust=Adjust.NONE,
                )
            except Exception:
                _logger.debug("板块 %s K线获取失败，跳过", board_code, exc_info=True)
                continue

            if kline_df.empty or len(kline_df) < 2:
                continue

            kline_df = kline_df.sort_values("datetime").reset_index(drop=True)

            if target_ts is not None:
                mask = kline_df["datetime"] <= target_ts
                if not mask.any():
                    continue
                end_pos = int(mask[mask].index[-1])
            else:
                end_pos = len(kline_df) - 1

            start_pos = max(0, end_pos - days)
            close_end = float(kline_df.loc[end_pos, "close"])
            close_start = float(kline_df.loc[start_pos, "close"])
            if close_start == 0:
                continue

            change_pct = round((close_end - close_start) / close_start * 100, 2)
            rows.append(
                {
                    "code": board_code,
                    "name": row.get("name", ""),
                    "close_end": close_end,
                    "close_start": close_start,
                    "change_pct": change_pct,
                }
            )

        result = pd.DataFrame(
            rows, columns=["code", "name", "close_end", "close_start", "change_pct"]
        )
        if not result.empty:
            result = result.sort_values("change_pct", ascending=ascending)
            if top_n is not None:
                result = result.head(top_n)
            result = result.reset_index(drop=True)
        return result

    # ------------------------------------------------------------------ #
    # 资金流向
    # ------------------------------------------------------------------ #

    async def get_capital_flow(self, market: int, code: str) -> pd.DataFrame:
        """获取个股资金流向。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        data = await self._inner.symbol_capital_flow(market, code)
        if data is None:
            return pd.DataFrame()
        return _df.to_df(CapitalFlowData(**data))

    # ------------------------------------------------------------------ #
    # 集合竞价
    # ------------------------------------------------------------------ #

    async def get_auction(self, market: int, code: str) -> pd.DataFrame:
        """获取集合竞价数据。

        Args:
            market: 市场代码。
            code: 股票代码。
        """
        rows = await self._inner.symbol_auction(market, code)
        return _df.to_df([AuctionItem(**r) for r in rows])

    # ------------------------------------------------------------------ #
    # 异动
    # ------------------------------------------------------------------ #

    async def get_unusual(
        self,
        market: int,
        start: int = 0,
        count: int = 0,
    ) -> pd.DataFrame:
        """获取市场异动数据。

        Args:
            market: 市场代码。
            start: 起始偏移。
            count: 请求数量（0 表示使用默认值 600）。
        """
        rows = await self._inner.unusual(market, start, count or _DEFAULT_UNUSUAL_COUNT)
        return _df.to_df([UnusualItem(**r) for r in rows])

    # ------------------------------------------------------------------ #
    # 服务器信息
    # ------------------------------------------------------------------ #

    async def get_server_info(self) -> pd.DataFrame:
        """获取服务器交易时段信息。"""
        data = await self._inner.server_info()
        info = ServerSession(
            today=data["today"],
            last_trading_day=data["last_trading_day"],
            sessions_1=[dict(s) for s in data.get("sessions_1") or []],
            sessions_2=[dict(s) for s in data.get("sessions_2") or []],
            market_param_1=data.get("market_param_1", 0),
            market_param_2=data.get("market_param_2", 0),
        )
        return _df.to_df(info)

    async def get_kline_offset(
        self,
        offset: int = 0,
        count: int = 128000,
    ) -> pd.DataFrame:
        """获取 K 线数据偏移信息。

        Args:
            offset: 偏移量。
            count: 请求数量。
        """
        info = KlineOffsetInfo(**await self._inner.kline_offset(offset, count))
        return _df.to_df(info)

    # ------------------------------------------------------------------ #
    # 文件操作
    # ------------------------------------------------------------------ #

    async def get_file_meta(self, filename: str) -> pd.DataFrame:
        """查询远程文件元信息。

        Args:
            filename: 远程文件名。
        """
        meta = FileMeta(**await self._inner.file_list(filename))
        return _df.to_df(meta)

    async def download_file_chunk(
        self,
        filename: str,
        index: int,
        offset: int,
        size: int,
    ) -> bytes:
        """下载远程文件的一个分片。

        Args:
            filename: 远程文件名。
            index: 分段序号（1-based）。
            offset: 字节偏移。
            size: 请求块大小。
        """
        return bytes(await self._inner.file_download(filename, index, offset, size))

    async def download_file(
        self,
        filename: str,
        filesize: int = 0,
    ) -> bytearray:
        """下载完整远程文件。

        Args:
            filename: 远程文件名。
            filesize: 预期文件大小（0 表示自动检测）。
        """
        if filesize <= 0:
            meta = FileMeta(**await self._inner.file_list(filename))
            filesize = meta.size

        full_data = bytearray()
        chunk_size = 30000
        pos = 0
        idx = 1

        while pos < filesize:
            chunk = bytes(await self._inner.file_download(filename, idx, pos, chunk_size))
            if not chunk:
                break
            full_data.extend(chunk)
            pos += len(chunk)
            idx += 1
            if len(chunk) < chunk_size:
                break

        return full_data

    # ------------------------------------------------------------------ #
    # 扩展市场
    # ------------------------------------------------------------------ #

    async def get_goods_list(
        self,
        market: int,
        start: int = 0,
        count: int = _DEFAULT_GOODS_COUNT,
    ) -> pd.DataFrame:
        """获取扩展市场（期货/期权等）商品列表。

        Args:
            market: 扩展市场代码（``ExMarket`` 枚举值）。
            start: 起始偏移。
            count: 请求数量（最大 1000）。
        """
        rows = await self._inner.goods_list(market, start, count)
        return _df.to_df([GoodsItem(**r) for r in rows])
