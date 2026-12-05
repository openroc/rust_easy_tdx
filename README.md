# rust-easy-tdx

Rust core for the `easy-tdx` protocol, with an optional Python layer for pandas/indicator work.

## Layout

- `crates/easy_tdx_core`: pure Rust codec, commands, models, config, transport.
- `crates/easy_tdx_py`: PyO3 extension module `_core`.
- `python/easy_tdx`: Python wrapper that converts Rust records to pandas DataFrames.
- `examples`: one runnable sample per public interface (see `examples/README.md`).
- `tests/fixtures`: protocol golden samples copied from `easy_tdx`.

## Status

Implemented:

- response frame header parsing + zlib decompression
- price/volume varint decoding + K-line datetime decoding
- setup handshake bytes
- commands:
  - `GetSecurityQuotesCmd`
  - `GetSecurityBarsCmd`
  - `GetIndexBarsCmd`（指数 K 线，记录末尾多 4 字节）
  - `GetSecurityCountCmd`
  - `GetSecurityListCmd`
  - `GetHistoryMinuteTimeDataCmd`（历史分时，date=YYYYMMDD）
  - `GetFinanceInfoCmd`（最新财务数据）
  - `GetXdxrInfoCmd`（除权除息记录）
  - `GetTransactionDataCmd`（当日逐笔成交）
  - `GetHistoryTransactionDataCmd`（历史逐笔成交，date=YYYYMMDD）
  - `GetCompanyInfoCategoryCmd`（公司信息目录）
  - `GetCompanyInfoContentCmd`（公司信息文本，GBK）
  - `GetMinuteTimeDataCmd`（今日分时，240 条）
  - `GetHistoryFundFlowCmd`（历史日线资金流向，Category 22）
  - `GetBlockInfoMetaCmd` / `GetBlockInfoCmd`（板块文件元数据与分片下载）
  - `GetReportFileCmd`（报表/基础信息文件分片下载）
- synchronous TCP client
- config layer: `~/.easy_tdx/config.json` persistence (`best_host` / `known_hosts` /
  `calc_hosts` / `port` / `timeout`), env overrides (`EASY_TDX_HOST`, `EASY_TDX_PORT`,
  `EASY_TDX_TIMEOUT`, `EASY_TDX_KNOWN_HOSTS`, `EASY_TDX_CONFIG_DIR`), 52 内嵌默认节点
  （写入 `config.json` 时保留已有字段，不影响原 Python 包使用的同一份配置）
- 扩展行情 / MAC 节点列表同样持久化在 `config.json`（`best_ex_host` / `ex_hosts` /
  `best_mac_ex_host` / `mac_ex_hosts` / `mac_hosts`），env 覆盖 `EASY_TDX_EX_HOST` /
  `EASY_TDX_MAC_EX_HOST`
- connection lifecycle: `close()` / `ensure_connected()`, heartbeat thread
  (default 15s, `heartbeat_interval=0` disables it), auto-reconnect with the
  0.1/0.5/1.0/2.0s backoff and host failover to the known-host list,
  `ping_all()` latency probing
- PyO3 `PyTdxClient` methods for the commands above
- asynchronous TCP client (tokio): `async_conn` / `async_ex` transport layers with
  byte-identical requests vs. the synchronous ones, plus the PyO3
  `PyAsyncTdxClient` / `PyAsyncExTdxClient` / `PyAsyncMacClient` classes
  (Python side: `AsyncTdxClient` / `AsyncExTdxClient` / `AsyncMacClient` /
  `AsyncMacExClient` / `AsyncUnifiedTdxClient`)
- exception layer: `TdxError` / `TdxConnectionError` / `TdxDecodeError` /
  `TdxCommandError` / `TdxFileNotFoundError` / `TdxOfflineError` / `TdxIOError`
  （定义在 Rust 扩展里，Python 侧 `easy_tdx.exceptions` 再导出）
- offline parsers for fixture-based tests:
  - `parse_security_quotes(body)`
  - `parse_security_bars(body, category)`
  - `parse_index_bars(body, category)`
  - `parse_security_count(body)`
  - `parse_security_list(body, market)`
  - `parse_history_minute_time(body)`
  - `parse_finance_info(body)`
  - `parse_xdxr_info(body)`
  - `parse_transaction_data(body)`
  - `parse_history_transaction_data(body)`
  - `parse_company_info_category(body)`
  - `parse_company_info_content(body)`
  - `parse_minute_time(body)`
  - `parse_history_fund_flow(body)`
  - `parse_block_info_meta(body)`
  - `parse_block_info(body)`
  - `parse_report_file(body)`
- 扩展行情 / MAC 的离线解析器：`parse_ex_markets` / `parse_ex_instrument_count` /
  `parse_ex_instrument_info` / `parse_ex_instrument_quote` /
  `parse_ex_instrument_quote_list` / `parse_ex_instrument_bars` /
  `parse_ex_history_bars_range` / `parse_ex_minute_time` /
  `parse_ex_history_minute_time` / `parse_ex_transaction_data` /
  `parse_ex_history_transaction_data`，以及 18 个 `parse_mac_*` 解析器
- 技术指标层（纯 Python，无 IO）：`easy_tdx.indicator` + `easy_tdx.MyTT`
- config/host helpers exposed to Python: `get_best_host`, `get_known_hosts`,
  `get_calc_hosts`, `get_port`, `get_timeout`, `save_best_host`, `ping_all`
- 扩展行情（ex 协议，端口 7727，无握手）命令集：
  - `GetExMarketsCmd` / `GetExInstrumentCountCmd` / `GetExInstrumentInfoCmd`
  - `GetExInstrumentQuoteCmd` / `GetExInstrumentQuoteListCmd`
  - `GetExInstrumentBarsCmd` / `GetExHistoryInstrumentBarsRangeCmd`
  - `GetExMinuteTimeDataCmd` / `GetExHistoryMinuteTimeDataCmd`
  - `GetExTransactionDataCmd` / `GetExHistoryTransactionDataCmd`
  - `MacExLoginCmd`（MAC EX 模式登录）
- MAC 协议命令集（10 字节请求头 `<BIBHH`，响应仍用标准 16 字节帧头）：
  - 字段位图编解码（122 个字段位、13 组预设、`get_active_fields`、`post_ah_code`）
  - `SymbolQuotesCmd` / `SymbolBarCmd` / `SymbolTickChartCmd` / `SymbolTransactionCmd`
  - `ChartSamplingCmd` / `TickChartsCmd` / `GoodsListCmd` / `BoardListCmd`
  - `BoardMembersQuotesCmd` / `SymbolInfoCmd` / `SymbolBelongBoardCmd`
  - `SymbolAuctionCmd` / `SymbolCapitalFlowCmd` / `UnusualCmd` / `ServerInfoCmd`
  - `KlineOffsetCmd` / `FileQueryCmd`（分片下载）
- HTTP 数据源（纯 Python 实现，无需 Rust 扩展）：
  - `easy_tdx.sina.SinaClient`（新浪财经财务报表 / 公告）
  - `easy_tdx.cninfo.CninfoClient`（巨潮资讯公告检索）
- drop-in 兼容层（与原实现同名同路径）：
  - `easy_tdx.models` 的 14 个 dataclass（字段/顺序/默认值与原实现完全一致），
    `*_from_bytes(..., as_models=True)` 可直接返回模型对象
  - `easy_tdx.config`（节点/端口/超时的 getter 与 setter）
  - `easy_tdx.transport.sync`（`KNOWN_HOSTS` / `CALC_HOSTS` / `MAC_HOSTS` /
    `HEADER_SIZE` / `SETUP_COMMANDS` / `ping_all` / `ping_mac_all`）
  - `easy_tdx.ex.mac_client.MacExClient`
  - 顶层导出 `KNOWN_HOSTS` / `CALC_HOSTS` / `MAC_HOSTS` / `ping_mac_all` /
    `save_best_ex_host` / `save_best_mac_ex_host` 与全部模型类
  - `TdxClient.connect()`

未移植：原实现的 `offline` / `factor` / `screen` / `chanlun` / `backtest` /
`portfolio` / `realtime` / `cli` / `web` 子系统，以及公开的 `easy_tdx.codec`
包（帧头解析与价格编解码在本项目里是私有实现 `_codec.py`，不作为公开 API 暴露）。

All protocol fields produced by Rust match the Python reference on the recorded
fixtures; Python-only extension fields (`industry_tdx`, `industry_sw`) are
returned as empty strings for DataFrame compatibility.

### Examples

`examples/` holds one runnable script per public interface, grouped by domain
(`01_connection`, `02_market_info`, `03_kline`, ... `15_async`).
See `examples/README.md` for the full index.

```bash
python examples/03_kline/security_bars.py
```

`python/tests/test_examples.py` statically checks every sample (syntax,
imported names, client methods) so they cannot rot.

### DataFrame schema

`python/easy_tdx/_df.py` builds the pandas frames with the same column names and
order as the `easy_tdx` reference implementation, so existing indicator/MyTT/backtest
code can consume Rust data unchanged:

| data | columns |
| --- | --- |
| K 线（日线及以上） | `date, open, close, high, low, vol, amount` |
| K 线（分钟线） | `datetime, open, close, high, low, vol, amount` |
| 分时 | `datetime, price, vol` |
| 逐笔成交 | `datetime, price, vol, buyorsell, unknown_last` |
| 实时行情 | `market, code, price, pre_close, ... , open_amount`（48 列） |
| 证券列表 | `market, code, name, volunit, decimal_point, pre_close, industry_tdx, industry_sw` |
| 财务信息 | `market, code, liutong_guben, ... , meigujing_zichan, reserve2` |
| 除权除息 / 资金流 | `date, ...`（年月日合并为 date 列） |

`scripts/compare_df_schema.py` compares the Rust frames with the reference
implementation frame-by-frame (offline fixtures), and
`scripts/compare_live_minute_bars.py` does the same for minute-level K-lines live.

### High-level API

`TdxClient` mirrors the reference client's API — every `get_*` method returns a
DataFrame with the same columns as the original implementation:

| method | returns |
| --- | --- |
| `get_security_count(market)` | `int` |
| `get_security_list(market, start)` | 证券列表分页 |
| `get_security_list_all(pages="all")` | 沪深 A 股全量列表（自动挂载 `tdxhy.cfg` 行业，1 天本地缓存） |
| `get_security_quotes(stocks)` | 实时五档行情 |
| `get_price_limits(market, code, name, pre_close)` | `(limit_up, limit_down)` |
| `get_market_stat()` | 全市场涨跌统计（880005/880001/880006） |
| `get_security_bars(...)` / `get_index_bars(...)` | K 线（支持 `bar_time="start"/"end"`） |
| `get_minute_time_data(...)` / `get_history_minute_time_data(...)` | 分时 |
| `get_transaction_data(...)` / `get_history_transaction_data(...)` | 逐笔成交 |
| `get_xdxr_info(...)` / `get_finance_info(...)` / `get_company_info_category(...)` | 除权除息 / 财务 / 公司信息目录 |
| `get_company_info_content(...)` | `str` |
| `get_block_info(filename)` | 板块文件（`block_zs.dat` 等，已解析） |
| `get_report_file(filename)` | 报表文件原始字节（`tdxhy.cfg` 等） |
| `get_financial_file_list()` / `get_financial_file(...)` / `get_financial_records(...)` | 专业财报（计算节点） |
| `get_fund_flow(market, code)` | 个股当日资金流 |
| `get_history_fund_flow(market, code, start, count)` | 历史日线资金流（Category 22 为空时自动回退为"日 K + 历史逐笔重算"） |

Python-side helpers live in `python/easy_tdx/`:
`_df.py`（DataFrame 构造）、`_codec.py`（板块/行业/财报文件解析）、
`_rules.py`（涨跌幅规则）、`_fundflow.py`（资金流统计）、`_cache.py`（证券列表缓存）。
`easy_tdx.models.enums` 提供与原实现同值的 `Market` / `KlineCategory` 枚举。

### 数据模型与 drop-in 兼容层

`easy_tdx.models` 提供与原实现字段完全一致的 14 个 dataclass
（`SecurityBar` / `SecurityQuote` / `SecurityInfo` / `MinuteBar` /
`TransactionRecord` / `XdxrRecord` / `FinanceInfo` / `CompanyInfoCategory` /
`FinancialFileInfo` / `FinancialRecord` / `TdxBlock` / `MarketStat` /
`FundFlow` / `HistoricalFundFlow`），可从顶层直接 import：

```python
from easy_tdx import SecurityBar, SecurityQuote, Market, from_dataframe

bars = easy_tdx.bars_from_bytes(body, 4)                  # list[dict]
models = easy_tdx.bars_from_bytes(body, 4, as_models=True) # list[SecurityBar]
blocks = from_dataframe(client.get_block_info("block_zs.dat"), TdxBlock)
```

`as_models=True` 与原实现的 `parse_response()` 行为一致（返回模型对象而不是
dict）；不带该参数时仍返回 dict，行为不变。

为兼容按模块路径 import 的旧代码，另外提供：

| 模块路径 | 内容 |
| --- | --- |
| `easy_tdx.config` | `get_best_host` / `get_known_hosts` / `get_ex_hosts` / `save_best_host` / `save_best_ex_host` 等 |
| `easy_tdx.transport.sync` | `KNOWN_HOSTS` / `CALC_HOSTS` / `MAC_HOSTS` / `HEADER_SIZE` / `SETUP_COMMANDS` / `ping_all` / `ping_mac_all` |
| `easy_tdx.ex.mac_client` | `MacExClient` / `AsyncMacExClient` |
| `easy_tdx.unified` | `UnifiedTdxClient` / `AsyncUnifiedTdxClient` |

顶层同时导出 `KNOWN_HOSTS` / `CALC_HOSTS` / `MAC_HOSTS` / `ping_all` /
`ping_mac_all` / `save_best_ex_host` / `save_best_mac_ex_host` 与全部模型类。

> 原实现 `easy_tdx.transport.sync.TdxConnection` 依赖 Python 侧的
> `easy_tdx.commands` 命令对象，本移植版没有对应的公开命令对象层，因此不再
> 提供该类；底层连接在 Rust 扩展内。

### 异步客户端（asyncio）

参考实现的四个客户端都有 asyncio 版本，本移植版同样提供：

| 类 | 对应的同步客户端 |
| --- | --- |
| `AsyncTdxClient` | `TdxClient` |
| `AsyncExTdxClient` | `ExTdxClient` |
| `AsyncMacClient` | `MacClient` |
| `AsyncMacExClient` | `MacExClient` |
| `UnifiedTdxClient` / `AsyncUnifiedTdxClient` | 自动路由（A 股 → MAC，扩展市场 → MAC 扩展） |

```python
import asyncio

from easy_tdx import AsyncTdxClient, Market


async def main():
    async with AsyncTdxClient() as client:
        count = await client.get_security_count(Market.SH)


asyncio.run(main())
```

语义与参考实现一致：

* 所有 `get_*` 方法都是协程；`connect()` / `close()` / `disconnect()` /
  `ensure_connected()` / `is_connected()` 也是协程（`is_connected` 必须 `await`，
  否则拿到的是协程对象，恒为真），支持 `async with`；
* `from_best_host()` / `ping_all()` 仍是**同步**方法（节点测速本身就是阻塞调用，
  会阻塞事件循环，建议放到 `asyncio.to_thread()` 里或协程外执行）；
* 同一个客户端的并发调用在连接内串行执行（由 Rust 层的连接锁保证）。

> 实现方式：Rust 内核提供基于 **tokio 的真异步传输层**（`crates/easy_tdx_core/src/transport/async_conn.rs`
> / `async_ex.rs`），PyO3 侧用 `experimental-async` 把 `async fn` 暴露成 Python 协程。
> `await` 期间**不阻塞调用方线程**（不占 GIL），socket IO 由扩展模块自带的
> tokio 多线程运行时完成（该运行时自带一组 worker 线程，与参考实现「单事件循环
> 线程」不同）；数据请求不会为每次调用分配线程，也不需要线程池。协议行为
> （请求字节、握手流程、超时语义、断线重连与故障转移）与同步内核完全一致。

### 扩展行情（ex 协议）与 MAC 协议

`easy_tdx.ex` 提供与原实现同名的两个同步客户端：

```python
from easy_tdx.ex import ExTdxClient, MacExClient, KNOWN_EX_MARKETS

# ex 协议（端口 7727，不做 setup 握手）：返回 dataclass 列表，与原实现一致
with ExTdxClient() as c:
    count = c.get_instrument_count()
    markets = c.get_markets()
    info = c.get_instrument_info(0, 100)
    quote = c.get_instrument_quote(47, "IFL0")
    rows = c.get_instrument_quote_list(31, 3, 0, 80)
    bars = c.get_instrument_bars(9, 31, "00700", 0, 700)      # 支持 bar_time="start"/"end"
    ticks = c.get_minute_time_data(31, "00700")
    deals = c.get_transaction_data(31, "00700", 0, 1800)

# MAC 协议扩展市场（端口 7727，登录后使用 MAC 命令）：返回 DataFrame
with MacExClient() as c:
    df = c.goods_list(31, 0, 100)          # 商品列表
    df = c.goods_quotes([(31, "00700")])   # 自定义字段批量报价
    df = c.goods_kline(31, "00700")        # K 线
    df = c.goods_tick_chart(31, "00700")   # 单日分时
    df = c.goods_transaction(31, "00700")  # 逐笔成交（港股自动改走 ex 协议）
    df = c.goods_transaction_all(31, "00700")  # 港股全天逐笔（自动翻页）
```

`easy_tdx.ex.models` 里的 `KNOWN_EX_MARKETS` / `KNOWN_EX_HOSTS` / `MAC_EX_HOSTS`
与原实现一致；`easy_tdx.ex._hk_transaction` 负责港股逐笔的协议路由
（issue #14：港股走 `0x23FC` / `0x2406`，其余市场走 MAC `0x122F`）。

#### ex 协议必须先登录（与原实现的差异）

扩展行情服务器（端口 7727）要求连接建立后先发一次登录命令（msg `0x2454`）。
**未登录的会话里服务器只会应答 `get_instrument_count`，其余命令既不返回也不
报错**（表现为读超时）。原 `easy_tdx` 实现没有发这条登录命令，因此它的 ex
客户端除 `get_instrument_count` 外全部不可用。

本项目在 Rust 层的连接阶段自动完成登录（`ExTdxClient::connect()`），断线
重连后也会重新登录，因此 `ExTdxClient` / `MacExClient` 的全部命令都可用：

```text
$ python scripts/test_ex_from_connect_cfg.py --cfg S:\win-apps\new_tdx\connect.cfg
[DSHOST] 节点数: 16  端口: [7727]  主站序号: 9
...
合计成功 176 / 176
```

`scripts/test_ex_from_connect_cfg.py` 会直接解析通达信客户端的 `connect.cfg`
（`[DSHOST]` 段 = 扩展行情节点），逐个测速并跑一遍全部 ex 命令。

离线解析助手放在 `easy_tdx.ex`（不占用顶层名字，避免与 A 股侧的
`*_from_bytes` 冲突）：`markets_from_bytes` / `instrument_count_from_bytes` /
`instrument_info_from_bytes` / `instrument_quote_from_bytes` /
`instrument_quote_list_from_bytes` / `instrument_bars_from_bytes` /
`history_bars_range_from_bytes` / `minute_time_from_bytes` /
`history_minute_time_from_bytes` / `transaction_from_bytes` /
`history_transaction_from_bytes`。

### MAC 协议客户端

`easy_tdx.mac` 提供与原实现同名的同步客户端 `MacClient`（端口 7709），
以及 9 组协议枚举（`Period` / `Adjust` / `BoardType` / `Category` / `SortType` /
`SortOrder` / `FilterType` / `ExMarket` / `ExBoardType`）、122 个字段位
（`FieldBit` / `PresetField` / `FieldSelection`）与数据模型：

```python
from easy_tdx.mac import MacClient, Period, Adjust, PresetField

with MacClient.from_best_host() as c:
    df = c.get_stock_quotes([(1, "600000")], fields=PresetField.COMMON)
    df = c.get_stock_kline(1, "600000", Period.DAILY, count=800, adjust=Adjust.QFQ)
    df = c.get_stock_kline_with_indicators(1, "600000", ["MACD", "KDJ"])
    df = c.get_tick_chart(1, "600000")
    df = c.get_transactions(1, "600000")
    df = c.get_board_ranking(880005)
    df = c.get_capital_flow(1, "600000")
```

MAC 字段位图在 Rust 侧实现（`crates/easy_tdx_core/src/codec/bitmap.rs`），
Python 侧通过 `_core.mac_field_bits()` / `_core.mac_preset_field_bits(name)` /
`_core.mac_build_bitmap(bits)` 访问，因此位定义只有一份。

### 技术指标

`easy_tdx.indicator`（基于 `easy_tdx.MyTT`）是纯计算层，不含 IO：

```python
from easy_tdx.indicator import compute_indicators

df = compute_indicators(kline_df, ["MACD", "KDJ"], tail=30)
```

### HTTP 数据源（sina / cninfo）

新浪财经与巨潮资讯是 HTTP/JSON 接口，纯 Python 实现：

```python
from easy_tdx import SinaClient, CninfoClient

sina = SinaClient()
statements = sina.get_financial_statements("600000", report_type="lrb")

cninfo = CninfoClient()
announcements = cninfo.search_announcements(keyword="浦发银行")
```

## Packaging

本仓库用 [maturin](https://www.maturin.rs/) 打包：

```bash
pip install maturin
maturin build --release --out dist      # 生成 wheel
pip install dist/easy_tdx-*.whl
```

工作区根目录的 `Cargo.toml` 是 virtual manifest，因此 `pyproject.toml` 里必须显式
指定 `manifest-path = "crates/easy_tdx_py/Cargo.toml"`。

前置条件：

- Rust 工具链（`rustup`，或 Homebrew 的 `rust`）；
- **Python 3.10 – 3.13**：扩展模块用 PyO3 0.24 构建，它的构建脚本最高只支持
  3.13；用 3.14 会直接失败，报
  `the configured Python interpreter version (3.14) is newer than PyO3's maximum supported version`；
- Wheel 是**按当前平台构建**的：Windows 得到 `win_amd64.whl`，macOS 得到
  `macosx_<x>_<y>_<arch>.whl`（在 Apple Silicon 上构建就是 arm64），Linux 得到
  `linux_<arch>` 标签。要分发到别的平台/架构，就在那台机器上各构建一次
  （或用 `maturin build --target aarch64-apple-darwin` 指定 target）。

Wheel 内含：

- `easy_tdx/_core.<abi>.pyd`（Rust 扩展，macOS / Linux 上是 `.so`）
- `easy_tdx/py.typed`（PEP 561 类型标记）
- 纯 Python 包（`client.py` / `_df.py` / `ex/` / `mac/` / `sina/` / `cninfo/` / …）

打包时会排除 `python/easy_tdx/_core.*`（本地 debug 拷贝）与 `__pycache__` / `*.pyc`。

### 本地调试

开发时可以直接把 debug 产物拷进包里（**不是** wheel 的一部分）。扩展模块的后缀
各平台不同：Windows 是 `.pyd`，macOS / Linux 是 `.so`。

```bash
cargo build -p easy_tdx_py

# Windows
cp target/debug/_core.dll python/easy_tdx/_core.pyd
# macOS
cp target/debug/lib_core.dylib python/easy_tdx/_core.so
# Linux
cp target/debug/lib_core.so python/easy_tdx/_core.so

export PYTHONPATH="$PWD/python"      # Windows: $env:PYTHONPATH = "$PWD\python"
python -m unittest discover -s python/tests -v
```

### CI

`.github/workflows/ci.yml` 包含三个 job：

| job | 内容 |
| --- | --- |
| `rust` | `cargo fmt --check` / `cargo clippy -D warnings` / `cargo test --workspace` |
| `wheel` | `maturin build --release` + 在干净 venv 里安装并跑 Python 测试 |
| `bench` | `cargo bench -p easy_tdx_core`（criterion 基准） |

### Benchmarks

`crates/easy_tdx_core/benches/codec.rs` 提供 13 个 criterion 基准
（各协议的解码吞吐），运行：

```bash
cargo bench -p easy_tdx_core
```

### Exceptions

`easy_tdx.exceptions` 提供与原实现同名的异常层次（类由 Rust 扩展定义，
Python 侧只是再导出，因此 Rust 抛出的就是这些类）：

```
Exception
├── TdxError                     所有 easy-tdx 异常的基类
│   ├── TdxConnectionError       TCP 连接失败或超时
│   ├── TdxDecodeError           响应报文解析失败
│   ├── TdxCommandError          命令执行失败（服务器返回错误）
│   ├── TdxFileNotFoundError     本地数据文件不存在
│   ├── TdxOfflineError          离线数据读取失败
│   └── TdxIOError               本地文件读写失败（同时也是 OSError）
└── OSError
    └── TdxIOError               同上：`TdxIOError` 同时继承 `TdxError` 与 `OSError`
```

Rust 错误到 Python 异常的映射：

| Rust `TdxError` | Python 异常 |
| --- | --- |
| `Connection` / socket IO | `TdxConnectionError` |
| `Decode` | `TdxDecodeError` |
| `Command` | `TdxCommandError` |
| `InvalidArgument` | `ValueError` |
| `Io`（配置文件读写） | `TdxIOError`（也是 `OSError`） |

```python
from easy_tdx.exceptions import TdxConnectionError, TdxDecodeError

try:
    client.get_security_bars(Market.SH, "600000", KlineCategory.DAY, 0, 100)
except TdxConnectionError:
    ...   # 连接/超时
except TdxDecodeError:
    ...   # 响应解析失败
```

### Handshake note

The handshake only sends setup cmd1 + cmd2. Sending setup cmd3 (engine version
report) makes most public TDX servers silently drop market data: K-line/quotes
responses shrink to a 2-byte body (`0x0320`) with no records. Set
`EASY_TDX_SETUP_CMD3=1` only for servers that explicitly require cmd3.

The reference `easy_tdx` implementation always sends cmd1 + cmd2 + cmd3, so this
is a deliberate deviation (see the table below).

### 与参考实现（`easy_tdx`）的差异

本项目以参考实现为基准，但在下列几处**有意偏离**，全部为实测结论：

| 项目 | 参考实现 | 本项目 | 原因 |
| --- | --- | --- | --- |
| 握手命令 | 固定发送 cmd1+cmd2+cmd3 | 默认只发 cmd1+cmd2（`EASY_TDX_SETUP_CMD3=1` 可恢复） | 发 cmd3 会让多数公共服务器静默丢弃行情（响应只剩 2 字节 `0x0320`） |
| ex 协议登录 | 不发登录命令 | 连接后恒发一次登录（`0x2454`） | ex 服务器未登录时只应答 `get_instrument_count`，其余命令读超时 |
| 握手响应被截断 | 继续使用已经错位的流 | 直接判定连接失败 | 错位后第一个业务命令会解析出完全错误的数据且不报错 |
| 握手残留字节 | 不处理 | 握手结束后丢弃残留字节 | 迟到的握手响应会污染第一个业务命令 |
| 连接已损坏 | 仍往死 socket 写，白等一个完整读超时 | 立即报错（提示重连） | 避免无谓等待 |
| 关闭连接 | 先 join 心跳线程（最多 2 秒）再关 socket | 先关 socket 再停心跳（最多 2 秒） | 心跳阻塞在读上时不会把 `close()` 拖到超时 |
| 断线重连 | 同一台主机重试 4 次，不做节点切换 | 复用上次探测到的节点排名，失败后重新探测 | 参考实现实际上没有故障转移 |
| 配置损坏 | 静默忽略 | 另存为 `config.json.corrupt`（已有备份不覆盖） | 避免用户数据被直接覆盖 |
| 配置时间戳 | `best_host` 用上海时区，`best_ex_host` / `best_mac_ex_host` 用 naive 本地时间 | 统一为上海时区 ISO 8601（微秒 + `+08:00`） | 与参考实现的 `best_host` 格式一致，同时消除两种格式并存 |
| `from_best_host` 保存失败 | 抛错 | 抛错 | 与参考实现一致（不静默吞掉写入失败） |
| GIL | 纯 Python 实现天然释放 | 连接 / 测速路径用 `allow_threads` 释放 | 避免连接期间（最长一个超时）冻住整个解释器 |
| EX 请求序号 | 第 256 次请求 `struct.pack("<B", ...)` 抛 `struct.error` | 在 `1..=255` 内循环，不会发出 0 | 参考实现的计数器永不复位，第 256 次请求必然失败 |
| mac 报价列表分页 | 末页仍请求 80 条（超出 `count`） | 每页按剩余条数裁剪，精确返回 `count` 行 | 参考实现两处行为本身不一致（板块成员是循环内裁剪），本项目取“精确”的一版 |
| 重连失败时的错误 | 只报最后一个错误 | 同时报出首个原因与最后一次失败 | 首个错误才是真实原因，否则“读超时”会被重连的“连接超时”盖掉 |
| ex 字段选择字符串 | 不支持（字符串会被按字符逐个迭代） | 支持预设名（`"COMMON"` / `"DEBUG"`）与单字段名（`"OPEN"`） | 与 mac 层的字段解析规则统一；`"DEBUG"` 会请求全部字段（位图 20 字节 0xFF） |
| 异步客户端的实现方式 | 真异步（asyncio 流，单事件循环线程） | 真异步（tokio 传输层 + PyO3 `experimental-async`，扩展模块自带 worker 线程） | 核心调用语义一致；`await` 不阻塞调用方线程，数据请求不需要线程池 |
| 异步客户端的心跳报文 | 发业务命令（`get_security_count` 等），失败即触发重连 | 发 setup 保活包（与本项目同步内核一致），失败只标记连接损坏 | 与本项目同步内核保持一致；心跳不占用业务响应解析路径 |
| 异步 ex / mac-ex 客户端的心跳 | 有（`heartbeat_interval`，默认 60 秒） | 无（与本项目同步 ex 客户端一致） | 长时间空闲后连接可能被服务端断开；`auto_reconnect` 会在下一条命令时自动重连 |
| 异步客户端的 `ensure_connected` / `disconnect` / `is_connected` | 仅 `AsyncMacClient` 有 `ensure_connected` / `disconnect`；全库无 `is_connected` | 四个异步客户端统一由 `AsyncClientBase` 提供（都是协程） | 统一生命周期接口 |
| 异步 `from_best_host` 的参数 | 支持 `port` / `timeout` / `ping_timeout` / `auto_reconnect` / `heartbeat_interval` | 与本项目同步版一致（仅 `hosts`） | 同步与异步接口保持一致 |
| `from_best_host` 全部测速失败 | 回退到第一个候选（`hosts[0]`） | 回退到第一个候选（`hosts[0]`） | 与参考实现一致；候选列表为空才抛 `TdxConnectionError` |

### Python usage

```python
from easy_tdx import TdxClient
from easy_tdx.models.enums import KlineCategory, Market

with TdxClient("110.41.147.114", 7709, 10) as client:
    df = client.get_security_bars(Market.SH, "600000", KlineCategory.DAY, 0, 800)
    quotes = client.get_security_quotes([(Market.SH, "600000")])
    stocks = client.get_security_list_all()          # 沪深 A 股全量 + 行业
    stat = client.get_market_stat()                  # 全市场涨跌统计

# 自动挑选延迟最低的节点（结果写入 ~/.easy_tdx/config.json）
client = TdxClient.from_best_host()
```

## Verify

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p easy_tdx_py
```

For local Python testing, copy the built extension into the package:

```powershell
Copy-Item target\debug\_core.dll python\easy_tdx\_core.pyd
$env:PYTHONPATH = "python"
python -m unittest discover -s python\tests -v
```

Or build/install with maturin:

```bash
pip install maturin
maturin develop
```

### 实盘对比脚本

两个包同名 `easy_tdx`，需要分别在不同进程里跑（原实现用源码目录，本项目用 `python/`）：

| 脚本 | 覆盖范围 |
| --- | --- |
| `scripts/compare_df_schema.py` | 离线 fixture 的 DataFrame 列名/列序/取值 |
| `scripts/compare_indicators.py` | 技术指标数值（解码 → DataFrame → 指标，全部 34 个指标） |
| `scripts/compare_live_minute_bars.py` | 分钟级 K 线（实盘） |
| `scripts/compare_live_high_level.py` | A 股高层 API（实盘） |
| `scripts/compare_live_exceptions.py` | 异常类型（实盘） |
| `scripts/compare_live_ex.py` | 扩展行情 ex 协议（实盘） |
| `scripts/compare_live_mac.py` | MAC 协议（实盘） |
| `scripts/test_ex_from_connect_cfg.py` | 从通达信 `connect.cfg` 读 ex 节点并逐个测试 |

```powershell
$env:PYTHONPATH = "H:\open-source\easy_tdx\src"
python scripts\compare_live_ex.py --side ref  --out ex_ref.json
$env:PYTHONPATH = "H:\code\rust-easy-tdx\python"
python scripts\compare_live_ex.py --side rust --out ex_rust.json
python scripts\compare_live_ex.py --compare ex_ref.json ex_rust.json
```

指标层的比对同样需要分进程（两个包同名）：

```powershell
$env:PYTHONPATH = "H:\open-source\easy_tdx\src"
python scripts\compare_indicators.py --side ref  --out ind_ref.json
$env:PYTHONPATH = "H:\code\rust-easy-tdx\python"
python scripts\compare_indicators.py --side rust --out ind_rust.json
python scripts\compare_indicators.py --compare ind_ref.json ind_rust.json
```

> 指标层的代码本项目与参考实现逐字节相同，上面这条脚本的作用是**防回归**；
> CI 不需要安装参考实现，可直接跑 `python/tests/test_indicators.py`（黄金值由参考实现一侧生成）。

## Performance

详细结果见 [`docs/performance.md`](docs/performance.md)。

摘要（release 构建，同一批真实响应字节，离线解码）：

| 协议 | 原 Python | Rust | 加速 |
| --- | ---: | ---: | ---: |
| `quotes` (20条) | 1061 us | 146 us | 7.2x |
| `bars` (800条) | 11242 us | 2167 us | 5.2x |
| `index_bars` (800条) | 12270 us | 2320 us | 5.3x |
| `minute_time` (240条) | 721 us | 113 us | 6.4x |
| `transaction` (800条) | 4052 us | 704 us | 5.8x |
| `security_list` (1000条) | 8666 us | 2771 us | 3.1x |
| `xdxr_info` (88条) | 1535 us | 316 us | 4.9x |
| `finance_info` (1条) | 11.8 us | 5.4 us | 2.2x |

`scripts/bench_protocol.py` 对比 Rust 实现与原 Python 实现（`easy-tdx` PyPI 包）。
两个包同名 `easy_tdx`，需在不同进程里运行。

```powershell
# 1) 抓取真实响应 body（用原 Python 包构造请求，裸 socket 收帧；默认落到 bench/bodies/）
python scripts\bench_protocol.py capture --host 111.229.247.189

# 2) 离线解码基准（同一批 body 字节，两边各自解析；语料默认读 tests/fixtures/bench）
python scripts\bench_protocol.py decode --side ref  --out bench\results\ref.json
python scripts\bench_protocol.py decode --side rust --out bench\results\rust.json
python scripts\bench_protocol.py compare bench\results\ref.json bench\results\rust.json

# 3) 线上端到端基准（同一台服务器，同样的请求）
python scripts\bench_protocol.py live --side ref  --host 111.229.247.189 --out bench\results\ref_live.json
python scripts\bench_protocol.py live --side rust --host 111.229.247.189 --out bench\results\rust_live.json
python scripts\bench_protocol.py compare bench\results\ref_live.json bench\results\rust_live.json
```

语料（真实响应 body）已随仓库提交在 `tests/fixtures/bench/`，因此离线解码基准
不联网也能复现 Rust 侧数字；`tests/fixtures/bench/expected.json` 记录了原 Python
实现对同一批 body 的解析结果，`python/tests/test_bench.py` 会断言 Rust 侧逐字段一致。
原始测量结果保存在 `bench/results/`，表格可用 `python scripts\bench_report.py` 重新生成。

注意：

- `decode --stage df` 在解码后再构造 DataFrame，衡量完整离线链路。
- 跑 Rust 侧前需要 `set PYTHONPATH=python`，并把 **release** 编译产物
  拷到 `python\easy_tdx\_core.pyd`（debug 构建会让 Rust 慢约 2 倍）。
- 原 Python 包握手会多发一条 setup cmd3，多数服务器因此不供 K 线；
  基准脚本会把两边的握手统一成 cmd1 + cmd2 以保证可比。
- 部分服务器在返回一次 `security_list` 后会关闭连接，脚本对该协议
  每次迭代重新建连。

