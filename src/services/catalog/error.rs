use laravel::errors::Status;

#[derive(Debug, thiserror::Error, Status)]
pub enum CatalogError {
    #[error("Catalog provider `{provider}` is currently unavailable: {message}")]
    #[status(503)]
    Unavailable {
        provider: &'static str,
        message: String,
    },

    #[error("Catalog provider `{provider}` timed out")]
    #[status(504)]
    Timeout { provider: &'static str },

    #[error("Catalog provider `{provider}` returned HTTP {status}: {message}")]
    #[status(502)]
    UpstreamHttp {
        provider: &'static str,
        status: u16,
        message: String,
    },

    #[error("Catalog provider `{provider}` returned an invalid response: {message}")]
    #[status(502)]
    InvalidResponse {
        provider: &'static str,
        message: String,
    },

    #[error("Resource `{resource}` was not found in provider `{provider}`")]
    #[status(404)]
    NotFound {
        provider: &'static str,
        resource: String,
    },

    #[error("Operation `{operation}` is not supported by provider `{provider}`")]
    #[status(501)]
    Unsupported {
        provider: &'static str,
        operation: &'static str,
    },

    #[error("Catalog provider `{provider}` configuration is invalid: {message}")]
    #[status(500)]
    Configuration {
        provider: &'static str,
        message: String,
    },
}
