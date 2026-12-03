use crate::error::Result;

pub trait Command {
    type Response;
    fn build_request(&self) -> Vec<u8>;
    fn parse_response(&self, body: &[u8]) -> Result<Self::Response>;
}
