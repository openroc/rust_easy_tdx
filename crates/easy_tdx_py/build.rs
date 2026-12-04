//! 构建脚本：补上 PyO3 在 macOS 上需要的链接参数。
//!
//! PyO3 0.14 起不再自动给 cdylib 加 `-undefined dynamic_lookup`
//! （Cargo 不再把 cdylib 的链接参数传递给下游 crate），官方要求项目自己补。
//! 不补的话，macOS 上 `cargo build -p easy_tdx_py` 会因为 Python C API 符号
//! 未定义而链接失败；`maturin build` 会自己加这两个参数，所以只有直接用
//! cargo 构建扩展模块时才会踩到。

fn main() {
    pyo3_build_config::add_extension_module_link_args();
}
