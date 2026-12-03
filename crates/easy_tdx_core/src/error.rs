use thiserror::Error;

#[derive(Debug, Error)]
pub enum TdxError {
    #[error("TCP 连接失败或超时: {0}")]
    Connection(String),
    #[error("响应报文解析失败: {0}")]
    Decode(String),
    #[error("命令执行失败: {0}")]
    Command(String),
    #[error("参数错误: {0}")]
    InvalidArgument(String),
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, TdxError>;
