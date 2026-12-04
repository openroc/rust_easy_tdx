# easy_tdx 示例

每个公开接口都有一个可独立运行的示例脚本，按功能分目录编号。

## 运行方式

```bash
pip install easy_tdx-rust        # 或从源码 pip install -e .
python examples/03_kline/security_bars.py
```

大多数示例需要联网：

- A 股行情走 `TdxClient`（端口 7709）；
- 扩展行情（期货/港股/美股）走 `ExTdxClient`（端口 7727）；
- MAC 协议走 `MacClient`（端口 7709），MAC 扩展行情走 `MacExClient`（端口 7727）；
- 新浪 / 巨潮为纯 HTTP 数据源。

首次使用建议先跑一次 `01_connection/connect.py`，它会把测速最快的节点写入
`~/.easy_tdx/config.json`；之后 `TdxClient()` 会直接复用该配置。

## 目录

### 01_connection —— 连接与保活

| 文件 | 接口 |
| --- | --- |
| `connect.py` | `TdxClient()` / `TdxClient.from_best_host()` / `TdxClient(host)` |
| `ping_servers.py` | `ping_all` / `ping_mac_all` / `ping_host` |
| `heartbeat.py` | `connect` / `disconnect` / `ensure_connected` / 心跳与自动重连 |
| `error_handling.py` | 异常体系：`TdxError` / `TdxConnectionError` / `TdxIOError` 等 |

### 02_market_info —— 市场信息

| 文件 | 接口 |
| --- | --- |
| `security_count.py` | `get_security_count` |
| `security_quotes.py` | `get_security_quotes` |
| `security_list.py` | `get_security_list` |
| `security_list_all.py` | `get_security_list_all` |
| `market_stat.py` | `get_market_stat` |

### 03_kline —— K 线

| 文件 | 接口 |
| --- | --- |
| `security_bars.py` | `get_security_bars` |
| `index_bars.py` | `get_index_bars` |

### 04_minute —— 分时

| 文件 | 接口 |
| --- | --- |
| `minute_time_data.py` | `get_minute_time_data` |
| `history_minute_data.py` | `get_history_minute_time_data` |

### 05_transaction —— 逐笔成交

| 文件 | 接口 |
| --- | --- |
| `transaction_data.py` | `get_transaction_data` |
| `history_transaction.py` | `get_history_transaction_data` |

### 06_finance —— 财务与资金流

| 文件 | 接口 |
| --- | --- |
| `finance_info.py` | `get_finance_info` |
| `xdxr_info.py` | `get_xdxr_info` |
| `company_info.py` | `get_company_info_category` / `get_company_info_content` |
| `price_limits.py` | `get_price_limits` |
| `fund_flow.py` | `get_fund_flow` |
| `history_fund_flow.py` | `get_history_fund_flow` |
| `financial_file.py` | `get_financial_file_list` / `get_financial_file` / `get_financial_records` |

### 07_block —— 板块

| 文件 | 接口 |
| --- | --- |
| `block_info.py` | `get_block_info` / `get_block_info_meta` / `get_block_info_chunk` |

### 08_file_download —— 文件下载

| 文件 | 接口 |
| --- | --- |
| `report_file.py` | `get_report_file` / `get_report_file_chunk` |

### 09_models —— 数据模型

| 文件 | 接口 |
| --- | --- |
| `model_objects.py` | `easy_tdx.models` 的 14 个 dataclass / `from_dataframe` / `as_models=True` |

### 10_ex —— 扩展行情协议

| 文件 | 接口 |
| --- | --- |
| `ex_markets.py` | `get_markets` |
| `ex_instrument_count.py` | `get_instrument_count` |
| `ex_instrument_info.py` | `get_instrument_info` |
| `ex_instrument_quote.py` | `get_instrument_quote` |
| `ex_instrument_quote_list.py` | `get_instrument_quote_list` |
| `ex_instrument_bars.py` | `get_instrument_bars` |
| `ex_history_bars_range.py` | `get_history_instrument_bars_range` |
| `ex_minute_time.py` | `get_minute_time_data` |
| `ex_history_minute_time.py` | `get_history_minute_time_data` |
| `ex_transaction.py` | `get_transaction_data` |
| `ex_history_transaction.py` | `get_history_transaction_data` |
| `ex_mac_ex_mode.py` | `mac_ex_mode`（EX / MAC EX 的模式位） |

### 11_mac —— MAC 协议

| 文件 | 接口 |
| --- | --- |
| `mac_stock_quotes.py` | `get_stock_quotes` |
| `mac_stock_quotes_list.py` | `get_stock_quotes_list` |
| `mac_stock_kline.py` | `get_stock_kline` |
| `mac_stock_kline_indicators.py` | `get_stock_kline_with_indicators` |
| `mac_kline_offset.py` | `get_kline_offset` |
| `mac_tick_chart.py` | `get_tick_chart` |
| `mac_tick_charts.py` | `get_tick_charts` |
| `mac_chart_sampling.py` | `get_chart_sampling` |
| `mac_transactions.py` | `get_transactions` |
| `mac_belong_board.py` | `get_belong_board` |
| `mac_board_list.py` | `get_board_list` |
| `mac_board_members.py` | `get_board_members` |
| `mac_board_ranking.py` | `get_board_ranking` |
| `mac_board_change_ranking.py` | `get_board_change_ranking` |
| `mac_board_summary.py` | `get_board_summary` |
| `mac_capital_flow.py` | `get_capital_flow` |
| `mac_auction.py` | `get_auction` |
| `mac_server_info.py` | `get_server_info` |
| `mac_symbol_info.py` | `get_symbol_info` |
| `mac_unusual.py` | `get_unusual` |
| `mac_goods_list.py` | `get_goods_list` |
| `mac_download_file.py` | `get_file_meta` / `download_file` / `download_file_chunk` |

### 12_mac_ex —— MAC 扩展行情

| 文件 | 接口 |
| --- | --- |
| `mac_ex_goods_list.py` | `goods_list` |
| `mac_ex_goods_count.py` | `goods_count` |
| `mac_ex_goods_quotes.py` | `goods_quotes` |
| `mac_ex_goods_quotes_list.py` | `goods_quotes_list` |
| `mac_ex_goods_kline.py` | `goods_kline` |
| `mac_ex_goods_tick_chart.py` | `goods_tick_chart` |
| `mac_ex_goods_transaction.py` | `goods_transaction` |
| `mac_ex_goods_transaction_all.py` | `goods_transaction_all` |
| `mac_ex_goods_chart_sampling.py` | `goods_chart_sampling` |

### 13_http —— HTTP 数据源

| 文件 | 接口 |
| --- | --- |
| `sina_financial_report.py` | `SinaClient.get_financial_report` |
| `cninfo_announcements.py` | `CninfoClient.get_announcements` |
| `cninfo_download_pdf.py` | `CninfoClient.download_pdf` |

### 14_indicator —— 技术指标

| 文件 | 接口 |
| --- | --- |
| `basic_indicators.py` | `easy_tdx.indicator.list_indicators` / `compute_indicators` |

### 15_async —— 异步客户端

| 文件 | 接口 |
| --- | --- |
| `async_tdx_client.py` | `AsyncTdxClient`（`async with` / `await get_*`） |
| `async_mac_client.py` | `AsyncMacClient` / `AsyncUnifiedTdxClient` |
| `async_ex_client.py` | `AsyncExTdxClient` / `AsyncMacExClient`（扩展行情协议） |
| `async_concurrency.py` | 多客户端并发取数（`asyncio.gather`） |

## 约定

- 所有脚本都是 `if __name__ == "__main__":` 入口，可直接 `python <file>` 运行；
- 客户端统一用 `with` 语句，退出时自动关闭连接；
- 关键参数都写在脚本顶部，改数字即可切换标的。
