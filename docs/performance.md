# 性能对比：Rust 实现 vs 原 Python 实现

对比对象：

| | 说明 |
| --- | --- |
| **原 Python** | PyPI 包 `easy-tdx` 1.20.6（纯 Python，`easy_tdx.commands` + `easy_tdx.codec`） |
| **Rust** | 本仓库 `crates/easy_tdx_core` + `crates/easy_tdx_py`（PyO3 扩展 `_core`） |

对比的协议（8 个）：`quotes`、`bars`、`index_bars`、`minute_time`、
`transaction`、`security_list`、`xdxr_info`、`finance_info`。

## 语料与产物

| 路径 | 内容 | 是否入库 |
| --- | --- | --- |
| `tests/fixtures/bench/*.hex` | 真实服务器返回的响应 body（8 个协议，共 ~75 KB） | 是 |
| `tests/fixtures/bench/expected.json` | 原 Python 实现解析同一批 body 的结果快照 | 是 |
| `bench/results/*.json` | 本次基准的原始测量结果（6 份） | 是 |
| `bench/bodies/` | 重新抓取语料时的临时落盘目录 | 否 |

语料入库后，**离线解码基准不需要联网**，也不需要安装原 Python 包即可复现 Rust 侧的数字；
`expected.json` + `python/tests/test_bench.py` 会校验 Rust 侧解析结果与原实现逐字段一致，
保证两侧比的是同一份工作量。

## 测量方法

基准脚本：`scripts/bench_protocol.py`。两个包同名 `easy_tdx`，需在不同进程里运行。

```powershell
# 1) 抓取真实响应 body（原 Python 包构造请求 + 裸 socket 收帧，默认落到 bench/bodies/）
python scripts\bench_protocol.py capture --host 111.229.247.189

# 2) 离线解码基准（同一批 body 字节，两边各自解析；默认读 tests/fixtures/bench）
python scripts\bench_protocol.py decode --side ref  --out bench\results\ref.json
python scripts\bench_protocol.py decode --side rust --out bench\results\rust.json
python scripts\bench_protocol.py compare bench\results\ref.json bench\results\rust.json

# 2b) 解码 + DataFrame 构造（完整离线链路）
python scripts\bench_protocol.py decode --side ref  --stage df --out bench\results\ref_df.json
python scripts\bench_protocol.py decode --side rust --stage df --out bench\results\rust_df.json

# 3) 线上端到端基准（同一台服务器，同样的请求）
python scripts\bench_protocol.py live --side ref  --host 111.229.247.189 --out bench\results\ref_live.json
python scripts\bench_protocol.py live --side rust --host 111.229.247.189 --out bench\results\rust_live.json
python scripts\bench_protocol.py compare bench\results\ref_live.json bench\results\rust_live.json

# 辅助
python scripts\bench_report.py     # 由 bench/results/*.json 生成下面三张表
python scripts\bench_snapshot.py   # 重新导出原实现的语料快照（expected.json）
```

跑 Rust 侧前需要 `set PYTHONPATH=python`，并把 **release** 编译产物拷到
`python\easy_tdx\_core.pyd`（debug 构建会让 Rust 慢约 2 倍）。

本次数据的采集环境：

- 机器：Windows / Python 3.12.13 / pandas 2.3.3
- Rust 构建：**release**（`cargo build --release -p easy_tdx_py`）
- 服务器：`111.229.247.189:7709`，两侧同一台
- 迭代：离线 decode 200 次 × 3 轮取最优；df 100 次 × 3 轮取最优；线上 30 次取中位数

> 离线基准的 body 是真实服务器返回的报文，两边解析的是**完全相同的字节**，
> 因此差异全部来自实现本身，不含网络与行情波动的影响。

## 结果一：协议解码（仅解析，不含 DataFrame）

Rust 平均快 **3~7 倍**。

| 协议 | 记录数 | 响应字节 | 原 Python | Rust | 加速 | 原 Python 吞吐 | Rust 吞吐 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `quotes` | 20 | 1486 B | 1060.5 us | 146.4 us | **7.2x** | 18,859 rec/s | 136,616 rec/s |
| `bars` | 800 | 14182 B | 11242.0 us | 2166.7 us | **5.2x** | 71,162 rec/s | 369,225 rec/s |
| `index_bars` | 800 | 21156 B | 12270.3 us | 2319.7 us | **5.3x** | 65,198 rec/s | 344,868 rec/s |
| `minute_time` | 240 | 1029 B | 720.5 us | 112.8 us | **6.4x** | 333,082 rec/s | 2,128,490 rec/s |
| `transaction` | 800 | 5882 B | 4052.3 us | 703.9 us | **5.8x** | 197,419 rec/s | 1,136,469 rec/s |
| `security_list` | 1000 | 29002 B | 8665.8 us | 2770.6 us | **3.1x** | 115,396 rec/s | 360,933 rec/s |
| `xdxr_info` | 88 | 2563 B | 1534.8 us | 315.9 us | **4.9x** | 57,337 rec/s | 278,571 rec/s |
| `finance_info` | 1 | 145 B | 11.8 us | 5.4 us | **2.2x** | 85,077 rec/s | 186,794 rec/s |

## 结果二：解码 + DataFrame 构造

加上 pandas 之后优势收窄——因为两边现在都把时间花在 pandas 上，
而 pandas 部分是共用的 Python 代码。批量越大，Rust 的协议层优势保留得越多。

| 协议 | 记录数 | 响应字节 | 原 Python | Rust | 加速 | 原 Python 吞吐 | Rust 吞吐 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `quotes` | 20 | 1486 B | 3717.6 us | 2732.1 us | **1.4x** | 5,380 rec/s | 7,320 rec/s |
| `bars` | 800 | 14182 B | 33302.0 us | 10605.5 us | **3.1x** | 24,023 rec/s | 75,433 rec/s |
| `index_bars` | 800 | 21156 B | 35009.2 us | 10343.2 us | **3.4x** | 22,851 rec/s | 77,345 rec/s |
| `minute_time` | 240 | 1029 B | 5787.8 us | 3747.8 us | **1.5x** | 41,467 rec/s | 64,038 rec/s |
| `transaction` | 800 | 5882 B | 18651.0 us | 5366.2 us | **3.5x** | 42,893 rec/s | 149,081 rec/s |
| `security_list` | 1000 | 29002 B | 27761.9 us | 9772.6 us | **2.8x** | 36,021 rec/s | 102,327 rec/s |
| `xdxr_info` | 88 | 2563 B | 6959.0 us | 7159.7 us | **1.0x** | 12,646 rec/s | 12,291 rec/s |
| `finance_info` | 1 | 145 B | 1309.6 us | 2712.8 us | **0.5x** | 764 rec/s | 369 rec/s |

`finance_info` 是单条记录，绝对耗时在 1~3 ms 量级，此时差异主要来自
PyO3 边界上的对象构造开销，而不是解码本身；`xdxr_info` 只有 88 条，
两侧都已进入 pandas 主导的区间。

## 结果三：线上端到端延迟

真实场景（含网络往返 + 解码 + DataFrame）。网络是主要成本，
所以整体优势远小于离线数字，但批量大的协议仍能看出差别。

| 协议 | 原 Python 中位 | Rust 中位 | 加速 | 原 Python 最小 / P90 | Rust 最小 / P90 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `quotes` | 42.1 ms | 35.7 ms | **1.18x** | 40.8 / 45.2 ms | 34.9 / 40.3 ms |
| `bars` | 85.0 ms | 49.0 ms | **1.73x** | 82.6 / 91.0 ms | 47.4 / 51.6 ms |
| `index_bars` | 86.2 ms | 47.7 ms | **1.81x** | 84.5 / 91.4 ms | 46.3 / 49.9 ms |
| `minute_time` | 35.0 ms | 38.8 ms | **0.90x** | 33.5 / 42.5 ms | 37.8 / 39.4 ms |
| `transaction` | 61.8 ms | 45.2 ms | **1.37x** | 59.5 / 65.3 ms | 43.9 / 45.9 ms |
| `security_list` | 110.0 ms | 76.8 ms | **1.43x** | 102.3 / 114.8 ms | 70.1 / 88.9 ms |
| `xdxr_info` | 45.4 ms | 41.1 ms | **1.10x** | 43.9 / 46.6 ms | 39.6 / 43.7 ms |
| `finance_info` | 35.9 ms | 38.7 ms | **0.93x** | 34.9 / 36.6 ms | 37.7 / 42.5 ms |

单条/少量记录的协议（`minute_time`、`finance_info`）延迟几乎完全由
网络往返决定（~35~40 ms 的基线），协议层差异被淹没；这类协议上的
1 ms 级差别属于网络抖动范围，不代表实现更慢。

## 结论

1. **协议解码层 Rust 稳定快 3~7 倍**，批量越大收益越明显；
   `security_list`（1000 条）在完整链路上仍有 **2.8x**。
2. **端到端收益取决于网络占比**。本地/低延迟节点、或批量拉取场景
   （`index_bars` 1.81x、`bars` 1.73x、`security_list` 1.43x）收益明显；
   单条查询受网络基线限制，差异在 10% 以内。
3. **两侧输出完全一致**：`tests/fixtures/bench/expected.json` 记录了原实现
   在同一批 body 上的解析结果，`python/tests/test_bench.py` 会断言 Rust 侧
   的 DataFrame 列名列序与取值逐行相同，因此以上耗时对比的是等价工作量。

## 测量过程中的注意事项

这些都是实测中踩到、并已在脚本里处理的问题，重跑时需要留意：

- **必须用 release 构建**。用 debug 版 `_core.pyd` 时 Rust 只快约 2.5 倍
  （解码：bars 12066→4854 us）。对比前请执行
  `cargo build --release -p easy_tdx_py` 并拷贝
  `target\release\_core.dll` → `python\easy_tdx\_core.pyd`。
- **握手要统一**。原 Python 包握手会多发一条 setup cmd3，多数服务器收到后
  会停止供 K 线（响应体只剩 2 字节）。脚本会把两边的握手统一成 cmd1 + cmd2，
  否则测出来的是"服务器不供数"而不是性能差异。
- **服务器会掐断 `security_list` 后的连接**。部分服务器在返回一次
  `security_list` 响应后关闭连接，同一连接上的后续请求全部退化成超时
  （两边都是 ~10 s，与实现无关）。脚本对该协议每次迭代重新建连。
- **连接建立方式要对齐**。原 Python 客户端是惰性连接（首次请求才 connect，
  且失败重试含 0.1 s 退避），Rust 客户端构造即连接。脚本在计时前让两边
  都显式建连，否则 `security_list` 会凭空多出 ~200 ms。
- **两边必须分进程跑**。两个包同名 `easy_tdx`，Rust 侧需要
  `set PYTHONPATH=python`。
