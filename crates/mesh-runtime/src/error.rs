#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("invalid component: {0}")]
    Invalid(String),
    #[error("compile error: {0}")]
    Compile(String),
    #[error("code cache: {0}")]
    Cache(#[from] std::io::Error),
}
