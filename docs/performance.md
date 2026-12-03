# 性能对比：Rust 实现 vs 原 Python 实现

对比对象：

| | 说明 |
| --- | --- |
| **原 Python** | PyPI 包 `easy-tdx` 1.20.6（纯 Python，`easy_tdx.commands` + `easy_tdx.codec`） |
| **Rust** | 本仓库 `crates/easy_tdx_core` + `crates/easy_tdx_py`（PyO3 扩展 `_core`） |

对比的协议（8 个）：`quotes`、`bars`、`index_bars`、`minute_time`、
`transaction`、`security_list`、`xdxr_info`、`finance_info`。

## 测量方法

基准脚本：`scripts/bench_protocol.py`。两个包同名 `easy_tdx`，需在不同进程里运行。

```powershell
# 1) 抓取真实响应 body（原 Python 包构造请求 + 裸 socket 收帧，落到 bench/bodies/*.hex）
python scripts\bench_protocol.py capture --host 111.229.247.189

# 2) 离线解码基准（同一批 body 字节，两边各自解析）
python scripts\bench_protocol.py decode --side ref  --out bench\ref.json
python scripts\bench_protocol.py decode --side rust --out bench\rust.json
python scripts\bench_protocol.py compare bench\ref.json bench\rust.json

# 2b) 解码 + DataFrame 构造（完整离线链路）
python scripts\bench_protocol.py decode --side ref  --stage df --out bench\ref_df.json
python scripts\bench_protocol.py decode --side rust --stage df --out bench\rust_df.json

# 3) 线上端到端基准（同一台服务器，同样的请求）
python scripts\bench_protocol.py live --side ref  --host 111.229.247.189 --out bench\ref_live.json
python scripts\bench_protocol.py live --side rust --host 111.229.247.189 --out bench\rust_live.json
python scripts\bench_protocol.py compare bench\ref_live.json bench\rust_live.json
```

本次数据的采集环境：

- 机器：Windows / Python 3.12.13 / pandas 2.3.3
- Rust 构建：**release**（`cargo build --release -p easy_tdx_py`）
- 服务器：`111.229.247.189:7709`，两侧同一台
- 迭代：离线 decode 200 次 × 3 轮取最优；df 100 次 × 3 轮取最优；线上 30 次取中位数

> 离线基准的 body 是真实服务器返回的报文，两边解析的是**完全相同的字节**，
> 因此差异全部来自实现本身，不含网络与行情波动的影响。

## 结果一：协议解码（仅解析，不含 DataFrame）

Rust 平均快 **4~5.7 倍**。

| 协议 | 记录数 | 响应字节 | 原 Python | Rust | 加速 | 原 Python 吞吐 | Rust 吞吐 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `quotes` | 20 | 1486 B | 1171.4 us | 204.7 us | **5.7x** | 17,074 rec/s | 97,716 rec/s |
| `bars` | 800 | 14182 B | 12065.6 us | 2528.3 us | **4.8x** | 66,304 rec/s | 316,419 rec/s |
| `index_bars` | 800 | 21156 B | 14168.7 us | 2626.4 us | **5.4x** | 56,463 rec/s | 304,600 rec/s |
| `minute_time` | 240 | 1029 B | 598.6 us | 124.6 us | **4.8x** | 400,954 rec/s | 1,925,862 rec/s |
| `transaction` | 800 | 5882 B | 4463.7 us | 833.2 us | **5.4x** | 179,224 rec/s | 960,132 rec/s |
| `security_list` | 1000 | 29002 B | 8922.2 us | 2245.2 us | **4.0x** | 112,080 rec/s | 445,390 rec/s |
| `xdxr_info` | 88 | 2563 B | 1436.2 us | 351.5 us | **4.1x** | 61,272 rec/s | 250,355 rec/s |
| `finance_info` | 1 | 145 B | 12.5 us | 7.0 us | **1.8x** | 79,955 rec/s | 141,864 rec/s |

## 结果二：解码 + DataFrame 构造

加上 pandas 之后优势收窄——因为两边现在都把时间花在 pandas 上，
而 pandas 部分是共用的 Python 代码。批量越大，Rust 的协议层优势保留得越多。

| 协议 | 记录数 | 响应字节 | 原 Python | Rust | 加速 | 原 Python 吞吐 | Rust 吞吐 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `quotes` | 20 | 1486 B | 3376.7 us | 2921.6 us | **1.2x** | 5,923 rec/s | 6,846 rec/s |
| `bars` | 800 | 14182 B | 29897.3 us | 10873.9 us | **2.7x** | 26,758 rec/s | 73,571 rec/s |
| `index_bars` | 800 | 21156 B | 31324.2 us | 11713.4 us | **2.7x** | 25,539 rec/s | 68,298 rec/s |
| `minute_time` | 240 | 1029 B | 4796.3 us | 4210.5 us | **1.1x** | 50,039 rec/s | 57,000 rec/s |
| `transaction` | 800 | 5882 B | 14921.6 us | 5263.2 us | **2.8x** | 53,614 rec/s | 152,000 rec/s |
| `security_list` | 1000 | 29002 B | 23312.0 us | 5605.4 us | **4.2x** | 42,896 rec/s | 178,399 rec/s |
| `xdxr_info` | 88 | 2563 B | 5947.8 us | 4980.9 us | **1.2x** | 14,795 rec/s | 17,667 rec/s |
| `finance_info` | 1 | 145 B | 1375.1 us | 1959.3 us | **0.7x** | 727 rec/s | 510 rec/s |

`finance_info` 是单条记录，绝对耗时在 1~2 ms 量级，此时差异主要来自
PyO3 边界上的对象构造开销，而不是解码本身。

## 结果三：线上端到端延迟

真实场景（含网络往返 + 解码 + DataFrame）。网络是主要成本，
所以整体优势远小于离线数字，但批量大的协议仍能看出差别。

| 协议 | 原 Python 中位 | Rust 中位 | 加速 | 原 Python 最小 / P90 | Rust 最小 / P90 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `quotes` | 40.4 ms | 37.9 ms | **1.07x** | 39.0 / 42.1 ms | 36.5 / 45.0 ms |
| `bars` | 101.7 ms | 69.3 ms | **1.47x** | 98.4 / 105.6 ms | 66.5 / 71.3 ms |
| `index_bars` | 94.9 ms | 71.8 ms | **1.32x** | 89.7 / 101.9 ms | 69.9 / 75.0 ms |
| `minute_time` | 40.8 ms | 39.3 ms | **1.04x** | 38.8 / 42.8 ms | 37.1 / 43.6 ms |
| `transaction` | 51.5 ms | 48.7 ms | **1.06x** | 48.7 / 54.6 ms | 47.1 / 51.0 ms |
| `security_list` | 94.4 ms | 74.9 ms | **1.26x** | 87.7 / 106.5 ms | 68.7 / 83.6 ms |
| `xdxr_info` | 42.5 ms | 39.7 ms | **1.07x** | 40.5 / 44.2 ms | 37.2 / 41.2 ms |
| `finance_info` | 36.3 ms | 35.6 ms | **1.02x** | 34.5 / 37.5 ms | 33.8 / 37.0 ms |

单条/少量记录的协议（quotes、minute_time、finance_info）延迟几乎完全由
网络往返决定（~35~40 ms 的基线），协议层差异被淹没。

## 结论

1. **协议解码层 Rust 稳定快 4~5 倍**，批量越大收益越明显；
   `security_list`（1000 条）在完整链路上仍有 **4.2x**。
2. **端到端收益取决于网络占比**。本地/低延迟节点、或批量拉取场景
   （`bars` 1.47x、`index_bars` 1.32x、`security_list` 1.26x）收益明显；
   单条查询受网络基线限制，差异在 5% 以内。
3. **两侧输出完全一致**：同样的 body 输入下，两边生成的 DataFrame
   列名列序与取值逐行相同，因此以上耗时对比的是等价工作量。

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
