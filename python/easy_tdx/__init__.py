try:
    from . import _core  # noqa: F401
except ImportError as exc:  # pragma: no cover - 未编译扩展时的可读错误
    raise ImportError(
        "easy_tdx 需要 Rust 扩展 easy_tdx._core，"
        "请先执行 `maturin develop` 或安装已编译的 wheel。"
    ) from exc
# （先加载扩展模块，子包再 `from .. import _core`）
from .client import (
    AsyncTdxClient,
    TdxClient,
    bars_df_from_bytes,
    bars_from_bytes,
    block_info_from_bytes,
    block_info_meta_from_bytes,
    company_info_category_df_from_bytes,
    company_info_category_from_bytes,
    company_info_content_from_bytes,
    count_from_bytes,
    finance_info_df_from_bytes,
    finance_info_from_bytes,
    history_fund_flow_df_from_bytes,
    history_fund_flow_from_bytes,
    history_minute_time_df_from_bytes,
    history_minute_time_from_bytes,
    history_transaction_data_df_from_bytes,
    history_transaction_data_from_bytes,
    index_bars_df_from_bytes,
    index_bars_from_bytes,
    minute_time_df_from_bytes,
    minute_time_from_bytes,
    quotes_df_from_bytes,
    quotes_from_bytes,
    report_file_from_bytes,
    security_list_df_from_bytes,
    security_list_from_bytes,
    transaction_data_df_from_bytes,
    transaction_data_from_bytes,
    xdxr_info_df_from_bytes,
    xdxr_info_from_bytes,
)
from .cninfo import CninfoClient
from .config import (
    get_best_ex_host,
    get_best_host,
    get_best_mac_ex_host,
    get_calc_hosts,
    get_ex_hosts,
    get_known_hosts,
    get_mac_ex_hosts,
    get_mac_hosts,
    get_port,
    get_timeout,
    save_best_ex_host,
    save_best_host,
    save_best_mac_ex_host,
)
from .ex import (
    KNOWN_EX_HOSTS,
    AsyncExTdxClient,
    AsyncMacExClient,
    ExTdxClient,
    MacExClient,
)
from .exceptions import (
    TdxCommandError,
    TdxConnectionError,
    TdxDecodeError,
    TdxError,
    TdxFileNotFoundError,
    TdxIOError,
    TdxOfflineError,
)
from .mac import (
    Adjust,
    BoardType,
    Category,
    ExMarket,
    FilterType,
    MacClient,
    Period,
    SortOrder,
    SortType,
)
from .mac.client import AsyncMacClient
from .models import (
    XDXR_CATEGORY_NAMES,
    CompanyInfoCategory,
    FinanceInfo,
    FinancialFileInfo,
    FinancialRecord,
    FundFlow,
    HistoricalFundFlow,
    KlineCategory,
    Market,
    MarketStat,
    MinuteBar,
    SecurityBar,
    SecurityInfo,
    SecurityQuote,
    TdxBlock,
    TransactionRecord,
    XdxrRecord,
    from_dataframe,
)
from .sina import SinaClient
from .transport.sync import CALC_HOSTS, KNOWN_HOSTS, MAC_HOSTS, ping_all, ping_mac_all
from .unified import AsyncUnifiedTdxClient, UnifiedTdxClient


def _get_version() -> str:
    """读取已安装发行包的版本号。

    未安装（直接从源码目录运行）时返回 ``"0.0.0+unknown"``，避免导入失败。
    """
    try:
        from importlib.metadata import version

        return version("easy-tdx-rust")
    except Exception:  # noqa: BLE001 - 未安装时退回占位版本
        return "0.0.0+unknown"


__version__ = _get_version()


__all__ = [
    "__version__",
    "TdxClient",
    "AsyncTdxClient",
    "SinaClient",
    "CninfoClient",
    "ExTdxClient",
    "MacExClient",
    "MacClient",
    "AsyncExTdxClient",
    "AsyncMacExClient",
    "AsyncMacClient",
    "UnifiedTdxClient",
    "AsyncUnifiedTdxClient",
    "KlineCategory",
    "Market",
    "Adjust",
    "BoardType",
    "Category",
    "ExMarket",
    "FilterType",
    "Period",
    "SortOrder",
    "SortType",
    "KNOWN_EX_HOSTS",
    "TdxError",
    "TdxConnectionError",
    "TdxDecodeError",
    "TdxCommandError",
    "TdxFileNotFoundError",
    "TdxOfflineError",
    "TdxIOError",
    "quotes_from_bytes",
    "quotes_df_from_bytes",
    "count_from_bytes",
    "security_list_from_bytes",
    "security_list_df_from_bytes",
    "bars_from_bytes",
    "bars_df_from_bytes",
    "index_bars_from_bytes",
    "index_bars_df_from_bytes",
    "history_minute_time_from_bytes",
    "history_minute_time_df_from_bytes",
    "finance_info_from_bytes",
    "finance_info_df_from_bytes",
    "xdxr_info_from_bytes",
    "xdxr_info_df_from_bytes",
    "transaction_data_from_bytes",
    "transaction_data_df_from_bytes",
    "history_transaction_data_from_bytes",
    "history_transaction_data_df_from_bytes",
    "company_info_category_from_bytes",
    "company_info_category_df_from_bytes",
    "company_info_content_from_bytes",
    "minute_time_from_bytes",
    "minute_time_df_from_bytes",
    "history_fund_flow_from_bytes",
    "history_fund_flow_df_from_bytes",
    "block_info_meta_from_bytes",
    "block_info_from_bytes",
    "report_file_from_bytes",
    # 数据模型
    "SecurityBar",
    "SecurityQuote",
    "SecurityInfo",
    "MinuteBar",
    "TransactionRecord",
    "XdxrRecord",
    "XDXR_CATEGORY_NAMES",
    "FinanceInfo",
    "CompanyInfoCategory",
    "FinancialFileInfo",
    "FinancialRecord",
    "TdxBlock",
    "MarketStat",
    "FundFlow",
    "HistoricalFundFlow",
    "from_dataframe",
    # 配置与节点
    "get_best_host",
    "get_known_hosts",
    "get_calc_hosts",
    "get_mac_hosts",
    "get_ex_hosts",
    "get_mac_ex_hosts",
    "get_best_ex_host",
    "get_best_mac_ex_host",
    "get_port",
    "get_timeout",
    "save_best_host",
    "save_best_ex_host",
    "save_best_mac_ex_host",
    "KNOWN_HOSTS",
    "CALC_HOSTS",
    "MAC_HOSTS",
    "ping_all",
    "ping_mac_all",
]
