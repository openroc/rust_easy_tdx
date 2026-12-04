use crate::error::Result;

pub trait Command {
    type Response;
    fn build_request(&self) -> Vec<u8>;
    fn parse_response(&self, body: &[u8]) -> Result<Self::Response>;

    /// 发包前的参数校验。
    ///
    /// 默认不做任何检查。命令若存在「构造时无法判定、但发包前必须拒绝」的
    /// 参数（例如字段位号超出 16 字节位图能表示的范围、排除标志之和溢出
    /// 1 字节），在这里返回错误，避免把非法请求发给服务器、或静默截断后
    /// 发出一个自洽但内容错误的报文。
    fn validate(&self) -> Result<()> {
        Ok(())
    }
}
