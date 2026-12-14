// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use serde::{Serialize, Serializer};
use url::Url;

/// Errors that can happen while using the HTTP plugin.
///
/// The error is serialized to the frontend as its [`Display`](std::fmt::Display) string followed
/// by its [sources](std::error::Error::source).
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// JSON serialization or deserialization error.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// File system error, raised for instance when the cookie store file cannot be created or
    /// opened on startup.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// Error from the underlying [`reqwest`] client, raised while building the client, sending the
    /// request or reading the response body.
    #[error(transparent)]
    Network(#[from] reqwest::Error),
    /// Error from the [`http`] crate, raised while building the response of a `data:` URL.
    #[error(transparent)]
    Http(#[from] http::Error),
    /// The response status cannot be represented by the JavaScript Fetch API.
    #[error("response status {0} is not supported by the Fetch API")]
    InvalidResponseStatus(u16),
    /// A header name given by the frontend is not a valid HTTP header name.
    #[error(transparent)]
    HttpInvalidHeaderName(#[from] http::header::InvalidHeaderName),
    /// A header value is not a valid HTTP header value.
    #[error(transparent)]
    HttpInvalidHeaderValue(#[from] http::header::InvalidHeaderValue),
    /// URL not allowed by the scope.
    ///
    /// Raised for the URL requested by the frontend, and - when the
    /// [`scope_redirects`](crate::Config::scope_redirects) configuration is enabled - for any
    /// redirect target that is not allowed by the scope.
    #[error("url not allowed on the configured scope: {0}")]
    UrlNotAllowed(Url),
    /// Failed to parse a URL.
    #[error(transparent)]
    UrlParseError(#[from] url::ParseError),
    /// HTTP method error.
    #[error(transparent)]
    HttpMethod(#[from] http::method::InvalidMethod),
    /// The requested URL uses an unsupported scheme. Only `http`, `https` and `data` are handled.
    #[error("scheme {0} not supported")]
    SchemeNotSupport(String),
    /// The request or response body was canceled.
    #[error("Request canceled")]
    RequestCanceled,
    /// Error from the file system plugin.
    #[error(transparent)]
    FsError(#[from] tauri_plugin_fs::Error),
    /// The `data:` URL could not be processed.
    #[error("failed to process data url")]
    DataUrlError,
    /// The body of the `data:` URL could not be decoded into bytes.
    #[error("failed to decode data url into bytes")]
    DataUrlDecodeError,
    /// Error from the Tauri APIs, raised for instance while resolving a path or while reading the
    /// webview resource table.
    #[error(transparent)]
    Tauri(#[from] tauri::Error),
    // TODO(v3): remove this
    /// A value is not valid UTF-8. No longer returned by this plugin: response header values are
    /// forwarded to the frontend as byte strings.
    #[error(transparent)]
    Utf8(#[from] std::string::FromUtf8Error),
    /// The frontend requested dangerous client settings, but the `dangerous-settings` Cargo
    /// feature is not enabled.
    #[error("dangerous settings used but are not enabled")]
    DangerousSettings,
}

impl Serialize for Error {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        // reqwest's own message leaves out the cause (connection refused, DNS, TLS, proxy), which
        // is only reachable through the sources
        let mut message = self.to_string();
        let mut source = std::error::Error::source(self);
        while let Some(error) = source {
            message.push_str(": ");
            message.push_str(&error.to_string());
            source = error.source();
        }
        serializer.serialize_str(&message)
    }
}

/// Alias for a [`Result`](std::result::Result) with the error type [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_error_includes_its_sources() {
        let error = reqwest::Proxy::all("http://[::1").unwrap_err();

        assert_eq!(
            serde_json::to_value(Error::Network(error)).unwrap(),
            "builder error: builder error: invalid IPv6 address"
        );
    }

    #[test]
    fn error_without_sources_is_unchanged() {
        let serialized = serde_json::to_value(Error::RequestCanceled).unwrap();
        assert_eq!(serialized, "Request canceled");
    }
}
