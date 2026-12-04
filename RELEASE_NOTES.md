# easy-tdx-rust 0.1.0

Rust 实现的新浪通达信（TDX）协议客户端，带 pandas 绑定。

## 特性

- 完整对齐 Python 参考实现 `easy_tdx` 的请求字节与解析结果
  （行情、K 线、盘口、财务数据、板块列表等）。
- 异步客户端 `AsyncTdxClient`，基于 Tokio。
- `pandas` DataFrame 级别的接口（`get_security_quotes`、`get_security_bars` 等）。
- 支持 `from_best_host()` 自动选最快行情服务器。

## 产物

- Linux：`manylinux_2_28` wheel（x86_64）
- Windows：`win_amd64` wheel
- macOS：`arm64` 与 `x86_64` wheel
- sdist：源码包

## 安装

```bash
pip install easy-tdx-rust
```

支持的 Python 版本：3.10 – 3.13。

## 许可

见仓库内的 LICENSE 与 NOTICE。
