from __future__ import annotations

import io
import logging
import re
import zipfile
from typing import Any

import pandas as pd

from . import _cache, _codec, _df, _fundflow, _rules
from ._hosts import select_best_host
from ._async import AsyncClientBase
from .exceptions import TdxCommandError, TdxConnectionError, TdxDecodeError
from .models import (
    CompanyInfoCategory,
    FinanceInfo,
    HistoricalFundFlow,
    MinuteBar,
    SecurityBar,
    SecurityInfo,
    SecurityQuote,
    TransactionRecord,
    XdxrRecord,
)

from . import _core


_logger = logging.getLogger(__name__)

#: 历史资金流「日 K + 逐笔重算」回退路径最多处理的天数。
#:
#: 回退路径每个交易日都要分页拉取历史逐笔成交，请求量与天数成正比
#: （800 天 × 最多 12 页 ≈ 1 万次请求）。这里设上限，避免一次调用打出
#: 数千次请求；需要更多天数时可调整该常量。
_FUND_FLOW_FALLBACK_MAX_DAYS = 250


def quotes_from_bytes(body: bytes, as_models: bool = False) -> list[Any]:
    """Parse a raw TDX security-quotes response body (useful for offline tests).

    Args:
        body: 原始响应体。
        as_models: True 时返回 ``SecurityQuote`` 列表（与原实现的解析结果一致），
            False 时返回 dict 列表。
    """
    rows = _core.parse_security_quotes(body)
    if as_models:
        return [SecurityQuote.from_dict(row) for row in rows]
    return rows


def quotes_df_from_bytes(body: bytes) -> pd.DataFrame:
    return _df.quotes_df(quotes_from_bytes(body))


def count_from_bytes(body: bytes) -> int:
    """Parse a raw TDX security-count response body."""
    return _core.parse_security_count(body)


def security_list_from_bytes(
    body: bytes, market: int, as_models: bool = False
) -> list[Any]:
    """Parse a raw TDX security-list response body for the given market."""
    rows = _core.parse_security_list(body, market)
    if as_models:
        return [SecurityInfo.from_dict(row) for row in rows]
    return rows


def security_list_df_from_bytes(body: bytes, market: int) -> pd.DataFrame:
    return _df.security_list_df(security_list_from_bytes(body, market))


def bars_from_bytes(
    body: bytes, category: int, as_models: bool = False
) -> list[Any]:
    """Parse a raw TDX security-bars response body for the given K-line category."""
    rows = _core.parse_security_bars(body, category)
    if as_models:
        return [SecurityBar.from_dict(row) for row in rows]
    return rows


def bars_df_from_bytes(
    body: bytes, category: int, bar_time: str = _df.BAR_TIME_START
) -> pd.DataFrame:
    return _df.bars_df(bars_from_bytes(body, category), category, bar_time)


def index_bars_from_bytes(
    body: bytes, category: int, as_models: bool = False
) -> list[Any]:
    """Parse a raw TDX index-bars response body for the given K-line category."""
    rows = _core.parse_index_bars(body, category)
    if as_models:
        return [SecurityBar.from_dict(row) for row in rows]
    return rows


def index_bars_df_from_bytes(
    body: bytes, category: int, bar_time: str = _df.BAR_TIME_START
) -> pd.DataFrame:
    return _df.bars_df(index_bars_from_bytes(body, category), category, bar_time)


def _minute_datetime_list(date: int, count: int) -> list[str]:
    """A 股分时 240 条的时间标签：0-119 = 9:30~11:29，120-239 = 13:00~14:59。"""
    base = pd.Timestamp(year=date // 10000, month=(date // 100) % 100, day=date % 100)
    stamps = base + pd.to_timedelta(_df.minute_offsets(count), unit="m")
    return [s.strftime("%Y-%m-%d %H:%M:%S") for s in stamps]


def history_minute_time_from_bytes(
    body: bytes, date: int, as_models: bool = False
) -> list[Any]:
    """Parse a raw TDX history-minute-time response body."""
    bars = _core.parse_history_minute_time(body)
    for bar, stamp in zip(bars, _minute_datetime_list(date, len(bars))):
        bar["datetime"] = stamp
    if as_models:
        return [MinuteBar.from_dict(bar) for bar in bars]
    return bars


def history_minute_time_df_from_bytes(body: bytes, date: int) -> pd.DataFrame:
    return _df.minute_df(history_minute_time_from_bytes(body, date), date)


def finance_info_from_bytes(body: bytes, as_models: bool = False) -> Any:
    """Parse a raw TDX finance-info response body."""
    row = _core.parse_finance_info(body)
    if as_models:
        return FinanceInfo.from_dict(row)
    return row


def finance_info_df_from_bytes(body: bytes) -> pd.DataFrame:
    return _df.finance_df(finance_info_from_bytes(body))


def xdxr_info_from_bytes(body: bytes, as_models: bool = False) -> list[Any]:
    """Parse a raw TDX xdxr-info response body."""
    rows = _core.parse_xdxr_info(body)
    if as_models:
        return [XdxrRecord.from_dict(row) for row in rows]
    return rows


def xdxr_info_df_from_bytes(body: bytes) -> pd.DataFrame:
    return _df.xdxr_df(xdxr_info_from_bytes(body))


def transaction_data_from_bytes(body: bytes, as_models: bool = False) -> list[Any]:
    """Parse a raw TDX current-day transaction response body."""
    rows = _core.parse_transaction_data(body)
    if as_models:
        return [TransactionRecord.from_dict(row) for row in rows]
    return rows


def transaction_data_df_from_bytes(body: bytes, date: int | None = None) -> pd.DataFrame:
    return _df.transaction_df(transaction_data_from_bytes(body), date)


def history_transaction_data_from_bytes(
    body: bytes, as_models: bool = False
) -> list[Any]:
    """Parse a raw TDX history transaction response body."""
    rows = _core.parse_history_transaction_data(body)
    if as_models:
        return [TransactionRecord.from_dict(row) for row in rows]
    return rows


def history_transaction_data_df_from_bytes(
    body: bytes, date: int | None = None
) -> pd.DataFrame:
    return _df.transaction_df(history_transaction_data_from_bytes(body), date)


def company_info_category_from_bytes(
    body: bytes, as_models: bool = False
) -> list[Any]:
    """Parse a raw TDX company-info category response body."""
    rows = _core.parse_company_info_category(body)
    if as_models:
        return [CompanyInfoCategory(**row) for row in rows]
    return rows


def company_info_category_df_from_bytes(body: bytes) -> pd.DataFrame:
    return _df.company_category_df(company_info_category_from_bytes(body))


def company_info_content_from_bytes(body: bytes) -> str:
    """Parse a raw TDX company-info content response body (GBK text)."""
    return _core.parse_company_info_content(body)


def minute_time_from_bytes(body: bytes, as_models: bool = False) -> list[Any]:
    """Parse a raw TDX today-minute-time response body."""
    rows = _core.parse_minute_time(body)
    if as_models:
        return [MinuteBar.from_dict(row) for row in rows]
    return rows


def minute_time_df_from_bytes(body: bytes, date: int | None = None) -> pd.DataFrame:
    return _df.minute_df(minute_time_from_bytes(body), date)


def history_fund_flow_from_bytes(body: bytes, as_models: bool = False) -> list[Any]:
    """Parse a raw TDX history fund-flow response body."""
    rows = _core.parse_history_fund_flow(body)
    if as_models:
        return [HistoricalFundFlow.from_dict(row) for row in rows]
    return rows


def history_fund_flow_df_from_bytes(body: bytes) -> pd.DataFrame:
    return _df.fund_flow_df(history_fund_flow_from_bytes(body))


def block_info_meta_from_bytes(body: bytes) -> tuple[int, str]:
    """Parse a raw TDX block-info meta response body (size, md5 hash)."""
    return _core.parse_block_info_meta(body)


def block_info_from_bytes(body: bytes) -> bytes:
    """Parse a raw TDX block-info chunk response body."""
    return _core.parse_block_info(body)


def report_file_from_bytes(body: bytes) -> bytes:
    """Parse a raw TDX report-file chunk response body."""
    return _core.parse_report_file(body)


# --------------------------------------------------------------------------- #
# 配置与节点管理
# --------------------------------------------------------------------------- #


# 配置读写统一放在 config.py（与原实现一致），这里只做再导出以保持兼容。
from .config import (  # noqa: E402
    get_best_host,
    get_calc_hosts,
    get_known_hosts,
    get_port,
    get_timeout,
    save_best_host,
)


def ping_all(
    hosts: list[str] | None = None,
    port: int | None = None,
    timeout: float = 5.0,
) -> list[tuple[str, float]]:
    """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
    return _core.ping_all(hosts, port, timeout)


class TdxClient:
    """同步行情客户端。

    与 `easy_tdx` 原实现保持一致的用法：构造即连接，支持 `with` 语句，
    各 ``get_*`` 方法返回 pandas DataFrame（列名/列序与原实现一致）。

    断线时 Rust 后端会按退避序列自动重连并切换候选节点。
    """

    def __init__(
        self,
        host: str | None = None,
        port: int | None = None,
        timeout: float | None = None,
        auto_reconnect: bool = True,
        heartbeat_interval: float = 15.0,
        strict_host: bool = False,
    ):
        """初始化客户端。

        Args:
            host: 服务器地址，默认取配置中的最佳主机。
            port: 端口，默认 7709。
            timeout: 超时秒数，默认 15。
            auto_reconnect: 断线是否自动重连。
            heartbeat_interval: 心跳间隔秒数，0 表示关闭（默认 15，与参考实现一致）。
            strict_host: 只使用指定主机，不做故障转移（计算节点用）。
        """
        self._inner = _core.PyTdxClient(
            host, port, timeout, auto_reconnect, heartbeat_interval, strict_host
        )

    # ------------------------------------------------------------------ #
    # 连接管理
    # ------------------------------------------------------------------ #

    @classmethod
    def from_best_host(cls, hosts: list[str] | None = None) -> "TdxClient":
        """测速候选节点，连接延迟最低的一台并记录到配置文件。

        全部节点都测不通时回退到第一个候选（与参考实现一致）；
        候选列表为空才抛 :class:`~easy_tdx.exceptions.TdxConnectionError`。
        """
        if hosts is None:
            hosts = _core.get_known_hosts()
        results = _core.ping_all(hosts, None, 5.0)
        best_host = select_best_host(hosts, results, _core.save_best_host)
        return cls(host=best_host)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
        return ping_all(hosts, port, timeout)

    @property
    def host(self) -> str:
        return self._inner.host

    def is_connected(self) -> bool:
        return self._inner.is_connected()

    def connect(self) -> None:
        """建立连接（已连接时保持现状，断线则重建）。"""
        self._inner.ensure_connected()

    def close(self) -> None:
        """关闭连接。"""
        self._inner.close()

    def disconnect(self) -> None:
        """close() 的别名。"""
        self.close()

    def ensure_connected(self) -> None:
        """确保连接存活，断线则重建。"""
        self._inner.ensure_connected()

    def __enter__(self) -> "TdxClient":
        self.ensure_connected()
        return self

    def __exit__(self, exc_type, exc_val, exc_tb) -> None:
        self.close()

    # ------------------------------------------------------------------ #
    # 行情
    # ------------------------------------------------------------------ #

    def get_security_count(self, market: int) -> int:
        """获取市场证券总数。"""
        return self._inner.get_security_count(market)

    def get_security_list(self, market: int, start: int) -> pd.DataFrame:
        """获取证券列表分页（每页 1000 条）。"""
        return _df.security_list_df(self._inner.get_security_list(market, start))

    def get_security_list_all(self, pages: int | str = "all") -> pd.DataFrame:
        """获取沪深 A 股完整证券列表，并自动挂载行业信息。

        Args:
            pages: 拉取页数。每个市场每页 1000 条。
                   ``"all"`` 拉取全部（默认，结果缓存到本地文件，缓存有效期 1 天）。
                   整数 N 表示每个市场只拉前 N 页，不缓存。

        注意：
            ``Market.BJ`` 的证券列表请求长期存在服务器超时问题，当前版本暂不纳入此方法。
        """
        if pages == "all":
            cached = _cache.load_security_list_cache()
            if cached is not None:
                return _df.security_list_df(cached)

        def _max_start(count: int) -> int:
            if pages == "all":
                return count
            return min(count, int(pages) * 1000)

        # 尝试获取行业配置
        industry_map: dict[str, tuple[str, str]] = {}
        try:
            cfg_data = self.get_report_file("tdxhy.cfg")
            if cfg_data:
                industry_map = _codec.parse_tdxhy_cfg(cfg_data)
        except Exception:
            industry_map = {}

        all_stocks: list[dict[str, Any]] = []
        failed_pages = 0
        for market in (_rules.SH, _rules.SZ):
            count = self.get_security_count(market)
            limit = _max_start(count)
            for start in range(0, limit, 1000):
                try:
                    stocks = self._inner.get_security_list(market, start)
                except Exception as exc:
                    # 单页失败会得到不完整的列表，不能写入缓存（否则会缓存一天）。
                    failed_pages += 1
                    _logger.warning(
                        "获取证券列表失败: market=%s start=%s (%s)", market, start, exc
                    )
                    continue
                for stock in stocks:
                    is_a_share = (market == _rules.SH and stock["code"].startswith(("60", "68"))) or (
                        market == _rules.SZ and stock["code"].startswith(("00", "30"))
                    )
                    if is_a_share:
                        if stock["code"] in industry_map:
                            stock["industry_tdx"], stock["industry_sw"] = industry_map[
                                stock["code"]
                            ]
                        all_stocks.append(stock)

        if pages == "all" and failed_pages == 0 and all_stocks:
            _cache.save_security_list_cache(all_stocks)
        elif pages == "all" and failed_pages:
            _logger.warning(
                "证券列表不完整（失败 %s 页，共 %s 条），不写入缓存",
                failed_pages,
                len(all_stocks),
            )

        return _df.security_list_df(all_stocks)

    def get_security_quotes(self, stocks: list[tuple[int, str]]) -> pd.DataFrame:
        """批量获取实时五档行情（最多 80 只/次）。"""
        return _df.quotes_df(self._inner.get_security_quotes(stocks))

    def get_price_limits(
        self, market: int, code: str, name: str, pre_close: float
    ) -> tuple[float | None, float | None]:
        """按当前交易状态计算涨跌停价。

        对上市初期不设涨跌幅限制的标的，会先用日 K 线条数估算已上市交易天数。
        """
        listed_days: int | None = None
        no_limit_window_days = _rules.get_no_limit_window_days(market, code, name)
        if no_limit_window_days > 0:
            try:
                bars = self._inner.get_security_bars(
                    market, code, _df.KLINE_CATEGORY_DAY, 0, no_limit_window_days + 1
                )
                listed_days = len(bars)
            except Exception:
                listed_days = None

        return _rules.compute_price_limits(
            market,
            code,
            name,
            pre_close,
            listed_days=listed_days,
        )

    def get_market_stat(self) -> pd.DataFrame:
        """获取 A 股全市场涨跌统计概况（基于 880005/880001/880006 统计指数）。

        通达信这三个"统计指数"的计数类字段（涨/跌/平/总数/涨停/跌停家数）
        返回的是真实家数的 1/10，需统一 ×10 还原。成交额/量/市值字段不受影响。
        """
        quotes = self._inner.get_security_quotes(
            [
                (_rules.SH, "880005"),
                (_rules.SH, "880001"),
                (_rules.SH, "880006"),
            ]
        )
        if not quotes:
            raise RuntimeError("无法获取市场统计数据")
        q = quotes[0]
        up = round(q["price"] * 10)
        down = round(q["open"] * 10)
        neutral = round(q["low"] * 10)
        total = round(q["high"] * 10)
        market_cap = quotes[1]["price"] * 1e10 if len(quotes) > 1 else 0.0
        limit_down = round(quotes[2]["open"] * 10) if len(quotes) > 2 else 0
        limit_up = round(quotes[2]["price"] * 10) if len(quotes) > 2 else 0
        return _df.market_stat_df(
            {
                "up_count": up,
                "down_count": down,
                "neutral_count": neutral,
                "suspended_count": max(0, total - up - down - neutral),
                "total_count": total,
                "total_amount": q["amount"],
                "total_volume": q["vol"],
                "total_market_cap": market_cap,
                "limit_up_count": limit_up,
                "limit_down_count": limit_down,
            }
        )

    # ------------------------------------------------------------------ #
    # K 线
    # ------------------------------------------------------------------ #

    def get_security_bars(
        self,
        market: int,
        code: str,
        category: int,
        start: int,
        count: int = 800,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> pd.DataFrame:
        """获取 K 线数据（最多 800 条/次，按 start 分页）。

        Args:
            bar_time: 时间戳语义。 ``"start"``（默认）= bar 开始时间（通达信原始）；
                ``"end"`` = bar 右端点（= 开始 + 周期时长，与 Tushare/同花顺对齐）。
                仅对分钟级周期生效；日线及以上不受影响。
        """
        return _df.bars_df(
            self._inner.get_security_bars(market, code, category, start, count),
            category,
            bar_time,
        )

    def get_index_bars(
        self,
        market: int,
        code: str,
        category: int,
        start: int,
        count: int = 800,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> pd.DataFrame:
        """获取指数 K 线数据（``bar_time`` 语义同 :meth:`get_security_bars`）。"""
        return _df.bars_df(
            self._inner.get_index_bars(market, code, category, start, count),
            category,
            bar_time,
        )

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    def get_minute_time_data(self, market: int, code: str) -> pd.DataFrame:
        """获取今日分时数据（240 条）。"""
        return _df.minute_df(self._inner.get_minute_time_data(market, code))

    def get_history_minute_time_data(
        self, market: int, code: str, date: int
    ) -> pd.DataFrame:
        """获取历史某日分时数据（date: YYYYMMDD）。"""
        return _df.minute_df(
            self._inner.get_history_minute_time_data(market, code, date), date
        )

    # ------------------------------------------------------------------ #
    # 逐笔成交
    # ------------------------------------------------------------------ #

    def get_transaction_data(
        self, market: int, code: str, start: int = 0, count: int = 800
    ) -> pd.DataFrame:
        """获取当日逐笔成交（分页）。"""
        return _df.transaction_df(
            self._inner.get_transaction_data(market, code, start, count)
        )

    def get_history_transaction_data(
        self, market: int, code: str, date: int, start: int = 0, count: int = 800
    ) -> pd.DataFrame:
        """获取历史逐笔成交（date: YYYYMMDD，分页）。"""
        return _df.transaction_df(
            self._inner.get_history_transaction_data(market, code, date, start, count),
            date,
        )

    # ------------------------------------------------------------------ #
    # 财务 / 公司
    # ------------------------------------------------------------------ #

    def get_xdxr_info(self, market: int, code: str) -> pd.DataFrame:
        """获取除权除息历史记录。"""
        return _df.xdxr_df(self._inner.get_xdxr_info(market, code))

    def get_finance_info(self, market: int, code: str) -> pd.DataFrame:
        """获取最新财务数据。"""
        return _df.finance_df(self._inner.get_finance_info(market, code))

    def get_company_info_category(self, market: int, code: str) -> pd.DataFrame:
        """获取公司信息文件目录。"""
        return _df.company_category_df(self._inner.get_company_info_category(market, code))

    def get_company_info_content(
        self,
        market: int,
        code: str,
        filename: str,
        offset: int,
        length: int,
    ) -> str:
        """读取公司信息文本。"""
        return self._inner.get_company_info_content(market, code, filename, offset, length)

    # ------------------------------------------------------------------ #
    # 文件下载
    # ------------------------------------------------------------------ #

    def get_block_info_meta(self, filename: str) -> tuple[int, str]:
        """获取板块文件元数据（大小与 MD5）。"""
        return self._inner.get_block_info_meta(filename)

    def get_block_info_chunk(self, filename: str, start: int, length: int) -> bytes:
        """获取板块文件的分片内容。"""
        return self._inner.get_block_info(filename, start, length)

    def get_block_info(self, filename: str) -> pd.DataFrame:
        """获取并解析板块文件（行业、概念、风格等）。

        常用文件名：
          'block_zs.dat'  - 行业/指数板块
          'block_gn.dat'  - 概念板块
          'block_fg.dat'  - 风格板块
        """
        size, _hash = self.get_block_info_meta(filename)
        data = bytearray()
        pos = 0
        chunk_size = 30000
        while pos < size:
            chunk = self.get_block_info_chunk(filename, pos, chunk_size)
            if not chunk:
                break
            data.extend(chunk)
            pos += len(chunk)
        return _df.block_df(_codec.parse_block_dat(bytes(data), filename))

    def get_report_file_chunk(self, filename: str, start: int, length: int) -> bytes:
        """获取报表文件的分片内容。"""
        return self._inner.get_report_file(filename, start, length)

    def get_report_file(self, filename: str) -> bytes:
        """从服务器拉取大文件（如 'base_info.zip'、'tdxhy.cfg'）。"""
        data = bytearray()
        pos = 0
        chunk_size = 30000
        while True:
            chunk = self.get_report_file_chunk(filename, pos, chunk_size)
            if not chunk:
                break
            data.extend(chunk)
            pos += len(chunk)
            if len(chunk) < chunk_size:
                break
        return bytes(data)

    # ------------------------------------------------------------------ #
    # 专业财报（计算节点）
    # ------------------------------------------------------------------ #

    @staticmethod
    def _download_from_host(
        host: str, filename: str, port: int | None = None, timeout: float = 15.0
    ) -> bytes:
        """从指定服务器创建临时连接并下载文件。"""
        client = TdxClient(
            host=host,
            port=port if port is not None else get_port(),
            timeout=timeout,
            strict_host=True,
        )
        try:
            return client.get_report_file(filename)
        finally:
            client.close()

    def get_financial_file_list(self, host: str | None = None) -> pd.DataFrame:
        """获取可用的历史专业财报文件列表。

        连接到计算服务器，下载 tdxfin/gpcw.txt 并解析。
        """
        if host is None:
            host = get_calc_hosts()[0]
        data = self._download_from_host(host, "tdxfin/gpcw.txt")
        raw_list = _codec.parse_financial_file_list(data)
        return _df.financial_file_list_df(
            [
                {"filename": filename, "hash": hash_, "filesize": filesize}
                for filename, hash_, filesize in raw_list
            ]
        )

    def get_financial_file(self, filename: str, host: str | None = None) -> bytes:
        """从计算服务器下载财报 zip 文件。

        Args:
            filename: 如 'tdxfin/gpcw20260331.zip'
        """
        if host is None:
            host = get_calc_hosts()[0]
        return self._download_from_host(host, filename)

    def get_financial_records(
        self, filename: str, host: str | None = None
    ) -> pd.DataFrame:
        """下载财报 zip 并解析为每只股票的记录列表。

        Args:
            filename: 如 'tdxfin/gpcw20260331.zip'
        """
        zip_data = self.get_financial_file(filename, host)
        if not zip_data:
            return pd.DataFrame()

        with zipfile.ZipFile(io.BytesIO(zip_data)) as zf:
            dat_names = [n for n in zf.namelist() if n.endswith(".dat")]
            if not dat_names:
                return pd.DataFrame()
            dat_data = zf.read(dat_names[0])

        m = re.search(r"(\d{8})", filename)
        report_date = int(m.group(1)) if m else 0

        rows = [
            {
                "code": code,
                "market": 1 if market_byte == 1 else 0,
                "report_date": rdate,
                "fields": fields,
            }
            for code, market_byte, rdate, fields in _codec.parse_financial_dat(
                dat_data, report_date
            )
        ]
        return _df.financial_records_df(rows)

    # ------------------------------------------------------------------ #
    # 资金流
    # ------------------------------------------------------------------ #

    def get_fund_flow(self, market: int, code: str) -> pd.DataFrame:
        """获取个股当日资金流向分布（基于 L1 逐笔数据统计）。"""
        records = _fundflow.collect_transaction_records(
            lambda start, page_size: self._inner.get_transaction_data(
                market, code, start, page_size
            ),
            2000,
        )
        return _df.fund_flow_stat_df(_fundflow.classify_fund_flow(records))

    def get_history_fund_flow(
        self, market: int, code: str, start: int = 0, count: int = 800
    ) -> pd.DataFrame:
        """获取个股历史日线资金流向序列。

        优先走 Category 22 直连接口；若服务器返回空列表，则自动回退为
        "日 K 线取日期 + 历史逐笔成交重算资金流"的兼容实现。

        注意：
            连接类错误不会被静默吞掉（否则会退化成大量逐笔请求）；
            回退路径最多处理 ``_FUND_FLOW_FALLBACK_MAX_DAYS`` 天，
            超出部分会被截断并记录 warning。
        """
        try:
            direct = self._inner.get_history_fund_flow(market, code, start, count)
        except TdxConnectionError:
            # 连接失败应直接抛出，否则会退化成逐日拉取逐笔的请求风暴。
            raise
        except (TdxDecodeError, TdxCommandError):
            # 服务器应答了但无法解析：允许回退到兼容实现。
            direct = []
        if direct:
            return _df.fund_flow_df(direct)

        bars = self._inner.get_security_bars(
            market, code, _df.KLINE_CATEGORY_DAY, start, count
        )
        if len(bars) > _FUND_FLOW_FALLBACK_MAX_DAYS:
            _logger.warning(
                "历史资金流回退路径最多处理 %s 个交易日（实际 %s），已截断",
                _FUND_FLOW_FALLBACK_MAX_DAYS,
                len(bars),
            )
            bars = bars[:_FUND_FLOW_FALLBACK_MAX_DAYS]
        results: list[dict[str, Any]] = []
        for bar in bars:
            date = bar["year"] * 10000 + bar["month"] * 100 + bar["day"]

            # 用闭包工厂立即绑定 date，避免 lambda 延迟绑定循环变量。
            def _fetch_page(
                page_start: int, page_size: int, _d: int = date
            ) -> list[dict[str, Any]]:
                return self._inner.get_history_transaction_data(
                    market, code, _d, page_start, page_size
                )

            records = _fundflow.collect_transaction_records(_fetch_page, 800)
            results.append(_fundflow.historical_fund_flow(date, records))
        return _df.fund_flow_df(results)


# --------------------------------------------------------------------------- #
# 异步客户端
# --------------------------------------------------------------------------- #


class AsyncTdxClient(AsyncClientBase):
    """异步行情客户端（asyncio）。

    用法::

        async with AsyncTdxClient() as client:
            df = await client.get_security_bars(Market.SH, "600000", 4, 0, 100)

    与同步版语义一致：同一个客户端的并发调用在连接内
    串行执行；断线时 Rust 后端会按退避序列自动重连。

    底层是 Rust 扩展模块里的 **tokio 真异步**客户端：``await`` 期间 socket IO
    由扩展模块自带的 tokio 多线程运行时完成，不阻塞调用方线程。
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
            port: 端口，默认 7709。
            timeout: 超时秒数，默认 15。
            auto_reconnect: 断线是否自动重连。
            heartbeat_interval: 心跳间隔秒数，0 表示关闭（默认 15；同步版与参考
                实现一致，参考实现的异步版默认 60）。
            strict_host: 只使用指定主机，不做故障转移（计算节点用）。
        """
        self._inner = _core.PyAsyncTdxClient(
            host, port, timeout, auto_reconnect, heartbeat_interval, strict_host
        )

    # ------------------------------------------------------------------ #
    # 工厂方法
    # ------------------------------------------------------------------ #

    @classmethod
    def from_best_host(cls, hosts: list[str] | None = None) -> "AsyncTdxClient":
        """测速候选节点，连接延迟最低的一台并记录到配置文件。

        全部节点都测不通时回退到第一个候选（与参考实现一致）；
        候选列表为空才抛 :class:`~easy_tdx.exceptions.TdxConnectionError`。
        """
        if hosts is None:
            hosts = _core.get_known_hosts()
        results = _core.ping_all(hosts, None, 5.0)
        best_host = select_best_host(hosts, results, _core.save_best_host)
        return cls(host=best_host)

    @staticmethod
    def ping_all(
        hosts: list[str] | None = None,
        port: int | None = None,
        timeout: float = 5.0,
    ) -> list[tuple[str, float]]:
        """并发测速候选节点，按延迟升序返回 `(host, latency)`。"""
        return ping_all(hosts, port, timeout)

    @property
    def host(self) -> str:
        """当前连接的服务器地址。"""
        return self._inner.host

    # ------------------------------------------------------------------ #
    # 行情
    # ------------------------------------------------------------------ #

    async def get_security_count(self, market: int) -> int:
        """获取市场证券总数。"""
        return await self._inner.get_security_count(market)

    async def get_security_list(self, market: int, start: int) -> pd.DataFrame:
        """获取证券列表分页（每页 1000 条）。"""
        return _df.security_list_df(await self._inner.get_security_list(market, start))

    async def get_security_list_all(self, pages: int | str = "all") -> pd.DataFrame:
        """获取沪深 A 股完整证券列表，并自动挂载行业信息。

        Args:
            pages: 拉取页数。每个市场每页 1000 条。
                   ``"all"`` 拉取全部（默认，结果缓存到本地文件，缓存有效期 1 天）。
                   整数 N 表示每个市场只拉前 N 页，不缓存。

        注意：
            ``Market.BJ`` 的证券列表请求长期存在服务器超时问题，当前版本暂不纳入此方法。
        """
        if pages == "all":
            cached = _cache.load_security_list_cache()
            if cached is not None:
                return _df.security_list_df(cached)

        def _max_start(count: int) -> int:
            if pages == "all":
                return count
            return min(count, int(pages) * 1000)

        # 尝试获取行业配置
        industry_map: dict[str, tuple[str, str]] = {}
        try:
            cfg_data = await self.get_report_file("tdxhy.cfg")
            if cfg_data:
                industry_map = _codec.parse_tdxhy_cfg(cfg_data)
        except Exception:
            industry_map = {}

        all_stocks: list[dict[str, Any]] = []
        failed_pages = 0
        for market in (_rules.SH, _rules.SZ):
            count = await self.get_security_count(market)
            limit = _max_start(count)
            for start in range(0, limit, 1000):
                try:
                    stocks = await self._inner.get_security_list(market, start)
                except Exception as exc:
                    # 单页失败会得到不完整的列表，不能写入缓存（否则会缓存一天）。
                    failed_pages += 1
                    _logger.warning(
                        "获取证券列表失败: market=%s start=%s (%s)", market, start, exc
                    )
                    continue
                for stock in stocks:
                    is_a_share = (market == _rules.SH and stock["code"].startswith(("60", "68"))) or (
                        market == _rules.SZ and stock["code"].startswith(("00", "30"))
                    )
                    if is_a_share:
                        if stock["code"] in industry_map:
                            stock["industry_tdx"], stock["industry_sw"] = industry_map[
                                stock["code"]
                            ]
                        all_stocks.append(stock)

        if pages == "all" and failed_pages == 0 and all_stocks:
            _cache.save_security_list_cache(all_stocks)
        elif pages == "all" and failed_pages:
            _logger.warning(
                "证券列表不完整（失败 %s 页，共 %s 条），不写入缓存",
                failed_pages,
                len(all_stocks),
            )

        return _df.security_list_df(all_stocks)

    async def get_security_quotes(self, stocks: list[tuple[int, str]]) -> pd.DataFrame:
        """批量获取实时五档行情（最多 80 只/次）。"""
        return _df.quotes_df(await self._inner.get_security_quotes(stocks))

    async def get_price_limits(
        self, market: int, code: str, name: str, pre_close: float
    ) -> tuple[float | None, float | None]:
        """按当前交易状态计算涨跌停价。

        对上市初期不设涨跌幅限制的标的，会先用日 K 线条数估算已上市交易天数。
        """
        listed_days: int | None = None
        no_limit_window_days = _rules.get_no_limit_window_days(market, code, name)
        if no_limit_window_days > 0:
            try:
                bars = await self._inner.get_security_bars(
                    market, code, _df.KLINE_CATEGORY_DAY, 0, no_limit_window_days + 1
                )
                listed_days = len(bars)
            except Exception:
                listed_days = None

        return _rules.compute_price_limits(
            market,
            code,
            name,
            pre_close,
            listed_days=listed_days,
        )

    async def get_market_stat(self) -> pd.DataFrame:
        """获取 A 股全市场涨跌统计概况（基于 880005/880001/880006 统计指数）。

        通达信这三个"统计指数"的计数类字段（涨/跌/平/总数/涨停/跌停家数）
        返回的是真实家数的 1/10，需统一 ×10 还原。成交额/量/市值字段不受影响。
        """
        quotes = await self._inner.get_security_quotes(
            [
                (_rules.SH, "880005"),
                (_rules.SH, "880001"),
                (_rules.SH, "880006"),
            ]
        )
        if not quotes:
            raise RuntimeError("无法获取市场统计数据")
        q = quotes[0]
        up = round(q["price"] * 10)
        down = round(q["open"] * 10)
        neutral = round(q["low"] * 10)
        total = round(q["high"] * 10)
        market_cap = quotes[1]["price"] * 1e10 if len(quotes) > 1 else 0.0
        limit_down = round(quotes[2]["open"] * 10) if len(quotes) > 2 else 0
        limit_up = round(quotes[2]["price"] * 10) if len(quotes) > 2 else 0
        return _df.market_stat_df(
            {
                "up_count": up,
                "down_count": down,
                "neutral_count": neutral,
                "suspended_count": max(0, total - up - down - neutral),
                "total_count": total,
                "total_amount": q["amount"],
                "total_volume": q["vol"],
                "total_market_cap": market_cap,
                "limit_up_count": limit_up,
                "limit_down_count": limit_down,
            }
        )

    # ------------------------------------------------------------------ #
    # K 线
    # ------------------------------------------------------------------ #

    async def get_security_bars(
        self,
        market: int,
        code: str,
        category: int,
        start: int,
        count: int = 800,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> pd.DataFrame:
        """获取 K 线数据（最多 800 条/次，按 start 分页）。

        Args:
            bar_time: 时间戳语义。 ``"start"``（默认）= bar 开始时间（通达信原始）；
                ``"end"`` = bar 右端点（= 开始 + 周期时长，与 Tushare/同花顺对齐）。
                仅对分钟级周期生效；日线及以上不受影响。
        """
        return _df.bars_df(
            await self._inner.get_security_bars(market, code, category, start, count),
            category,
            bar_time,
        )

    async def get_index_bars(
        self,
        market: int,
        code: str,
        category: int,
        start: int,
        count: int = 800,
        *,
        bar_time: str = _df.BAR_TIME_START,
    ) -> pd.DataFrame:
        """获取指数 K 线数据（``bar_time`` 语义同 :meth:`get_security_bars`）。"""
        return _df.bars_df(
            await self._inner.get_index_bars(market, code, category, start, count),
            category,
            bar_time,
        )

    # ------------------------------------------------------------------ #
    # 分时
    # ------------------------------------------------------------------ #

    async def get_minute_time_data(self, market: int, code: str) -> pd.DataFrame:
        """获取今日分时数据（240 条）。"""
        return _df.minute_df(await self._inner.get_minute_time_data(market, code))

    async def get_history_minute_time_data(
        self, market: int, code: str, date: int
    ) -> pd.DataFrame:
        """获取历史某日分时数据（date: YYYYMMDD）。"""
        return _df.minute_df(
            await self._inner.get_history_minute_time_data(market, code, date), date
        )

    # ------------------------------------------------------------------ #
    # 逐笔成交
    # ------------------------------------------------------------------ #

    async def get_transaction_data(
        self, market: int, code: str, start: int = 0, count: int = 800
    ) -> pd.DataFrame:
        """获取当日逐笔成交（分页）。"""
        return _df.transaction_df(
            await self._inner.get_transaction_data(market, code, start, count)
        )

    async def get_history_transaction_data(
        self, market: int, code: str, date: int, start: int = 0, count: int = 800
    ) -> pd.DataFrame:
        """获取历史逐笔成交（date: YYYYMMDD，分页）。"""
        return _df.transaction_df(
            await self._inner.get_history_transaction_data(market, code, date, start, count),
            date,
        )

    # ------------------------------------------------------------------ #
    # 财务 / 公司
    # ------------------------------------------------------------------ #

    async def get_xdxr_info(self, market: int, code: str) -> pd.DataFrame:
        """获取除权除息历史记录。"""
        return _df.xdxr_df(await self._inner.get_xdxr_info(market, code))

    async def get_finance_info(self, market: int, code: str) -> pd.DataFrame:
        """获取最新财务数据。"""
        return _df.finance_df(await self._inner.get_finance_info(market, code))

    async def get_company_info_category(self, market: int, code: str) -> pd.DataFrame:
        """获取公司信息文件目录。"""
        return _df.company_category_df(
            await self._inner.get_company_info_category(market, code)
        )

    async def get_company_info_content(
        self,
        market: int,
        code: str,
        filename: str,
        offset: int,
        length: int,
    ) -> str:
        """读取公司信息文本。"""
        return await self._inner.get_company_info_content(
            market, code, filename, offset, length
        )

    # ------------------------------------------------------------------ #
    # 文件下载
    # ------------------------------------------------------------------ #

    async def get_block_info_meta(self, filename: str) -> tuple[int, str]:
        """获取板块文件元数据（大小与 MD5）。"""
        return await self._inner.get_block_info_meta(filename)

    async def get_block_info_chunk(self, filename: str, start: int, length: int) -> bytes:
        """获取板块文件的分片内容。"""
        return await self._inner.get_block_info(filename, start, length)

    async def get_block_info(self, filename: str) -> pd.DataFrame:
        """获取并解析板块文件（行业、概念、风格等）。

        常用文件名：
          'block_zs.dat'  - 行业/指数板块
          'block_gn.dat'  - 概念板块
          'block_fg.dat'  - 风格板块
        """
        size, _hash = await self.get_block_info_meta(filename)
        data = bytearray()
        pos = 0
        chunk_size = 30000
        while pos < size:
            chunk = await self.get_block_info_chunk(filename, pos, chunk_size)
            if not chunk:
                break
            data.extend(chunk)
            pos += len(chunk)
        return _df.block_df(_codec.parse_block_dat(bytes(data), filename))

    async def get_report_file_chunk(self, filename: str, start: int, length: int) -> bytes:
        """获取报表文件的分片内容。"""
        return await self._inner.get_report_file(filename, start, length)

    async def get_report_file(self, filename: str) -> bytes:
        """从服务器拉取大文件（如 'base_info.zip'、'tdxhy.cfg'）。"""
        data = bytearray()
        pos = 0
        chunk_size = 30000
        while True:
            chunk = await self.get_report_file_chunk(filename, pos, chunk_size)
            if not chunk:
                break
            data.extend(chunk)
            pos += len(chunk)
            if len(chunk) < chunk_size:
                break
        return bytes(data)

    # ------------------------------------------------------------------ #
    # 专业财报（计算节点）
    # ------------------------------------------------------------------ #

    @staticmethod
    async def _download_from_host(
        host: str, filename: str, port: int | None = None, timeout: float = 15.0
    ) -> bytes:
        """从指定服务器创建临时连接并下载文件。"""
        client = AsyncTdxClient(
            host=host,
            port=port if port is not None else get_port(),
            timeout=timeout,
            strict_host=True,
        )
        try:
            return await client.get_report_file(filename)
        finally:
            await client.close()

    async def get_financial_file_list(self, host: str | None = None) -> pd.DataFrame:
        """获取可用的历史专业财报文件列表。

        连接到计算服务器，下载 tdxfin/gpcw.txt 并解析。
        """
        if host is None:
            host = get_calc_hosts()[0]
        data = await self._download_from_host(host, "tdxfin/gpcw.txt")
        raw_list = _codec.parse_financial_file_list(data)
        return _df.financial_file_list_df(
            [
                {"filename": filename, "hash": hash_, "filesize": filesize}
                for filename, hash_, filesize in raw_list
            ]
        )

    async def get_financial_file(self, filename: str, host: str | None = None) -> bytes:
        """从计算服务器下载财报 zip 文件。

        Args:
            filename: 如 'tdxfin/gpcw20260331.zip'
        """
        if host is None:
            host = get_calc_hosts()[0]
        return await self._download_from_host(host, filename)

    async def get_financial_records(
        self, filename: str, host: str | None = None
    ) -> pd.DataFrame:
        """下载财报 zip 并解析为每只股票的记录列表。

        Args:
            filename: 如 'tdxfin/gpcw20260331.zip'
        """
        zip_data = await self.get_financial_file(filename, host)
        if not zip_data:
            return pd.DataFrame()

        with zipfile.ZipFile(io.BytesIO(zip_data)) as zf:
            dat_names = [n for n in zf.namelist() if n.endswith(".dat")]
            if not dat_names:
                return pd.DataFrame()
            dat_data = zf.read(dat_names[0])

        m = re.search(r"(\d{8})", filename)
        report_date = int(m.group(1)) if m else 0

        rows = [
            {
                "code": code,
                "market": 1 if market_byte == 1 else 0,
                "report_date": rdate,
                "fields": fields,
            }
            for code, market_byte, rdate, fields in _codec.parse_financial_dat(
                dat_data, report_date
            )
        ]
        return _df.financial_records_df(rows)

    # ------------------------------------------------------------------ #
    # 资金流
    # ------------------------------------------------------------------ #

    async def get_fund_flow(self, market: int, code: str) -> pd.DataFrame:
        """获取个股当日资金流向分布（基于 L1 逐笔数据统计）。"""

        async def _fetch_page(start: int, page_size: int) -> list[dict[str, Any]]:
            return await self._inner.get_transaction_data(market, code, start, page_size)

        records = await _fundflow.collect_transaction_records_async(_fetch_page, 2000)
        return _df.fund_flow_stat_df(_fundflow.classify_fund_flow(records))

    async def get_history_fund_flow(
        self, market: int, code: str, start: int = 0, count: int = 800
    ) -> pd.DataFrame:
        """获取个股历史日线资金流向序列。

        优先走 Category 22 直连接口；若服务器返回空列表，则自动回退为
        "日 K 线取日期 + 历史逐笔成交重算资金流"的兼容实现。

        注意：
            连接类错误不会被静默吞掉（否则会退化成大量逐笔请求）；
            回退路径最多处理 ``_FUND_FLOW_FALLBACK_MAX_DAYS`` 天，
            超出部分会被截断并记录 warning。
        """
        try:
            direct = await self._inner.get_history_fund_flow(market, code, start, count)
        except TdxConnectionError:
            # 连接失败应直接抛出，否则会退化成逐日拉取逐笔的请求风暴。
            raise
        except (TdxDecodeError, TdxCommandError):
            # 服务器应答了但无法解析：允许回退到兼容实现。
            direct = []
        if direct:
            return _df.fund_flow_df(direct)

        bars = await self._inner.get_security_bars(
            market, code, _df.KLINE_CATEGORY_DAY, start, count
        )
        if len(bars) > _FUND_FLOW_FALLBACK_MAX_DAYS:
            _logger.warning(
                "历史资金流回退路径最多处理 %s 个交易日（实际 %s），已截断",
                _FUND_FLOW_FALLBACK_MAX_DAYS,
                len(bars),
            )
            bars = bars[:_FUND_FLOW_FALLBACK_MAX_DAYS]
        results: list[dict[str, Any]] = []
        for bar in bars:
            date = bar["year"] * 10000 + bar["month"] * 100 + bar["day"]

            # 用闭包工厂立即绑定 date，避免 lambda 延迟绑定循环变量。
            async def _fetch_page(
                page_start: int, page_size: int, _d: int = date
            ) -> list[dict[str, Any]]:
                return await self._inner.get_history_transaction_data(
                    market, code, _d, page_start, page_size
                )

            records = await _fundflow.collect_transaction_records_async(_fetch_page, 800)
            results.append(_fundflow.historical_fund_flow(date, records))
        return _df.fund_flow_df(results)
