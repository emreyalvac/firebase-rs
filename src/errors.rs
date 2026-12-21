use std::{
    error::Error,
    fmt::{Display, Formatter},
};

pub type UrlParseResult<T> = Result<T, UrlParseError>;

#[derive(Debug)]
#[non_exhaustive]
pub enum UrlParseError {
    NoPath,
    NotHttps,
    Parser(url::ParseError),
}

impl Error for UrlParseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Parser(err) => Some(err),
            Self::NoPath | Self::NotHttps => None,
        }
    }
}

impl From<url::ParseError> for UrlParseError {
    fn from(err: url::ParseError) -> Self {
        Self::Parser(err)
    }
}

impl Display for UrlParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPath => write!(f, "URL path is missing."),
            Self::NotHttps => write!(f, "The URL protocol should be https."),
            Self::Parser(e) => write!(f, "Error while parsing the URL: {e}"),
        }
    }
}

pub type RequestResult<T> = Result<T, RequestError>;

#[derive(Debug)]
#[non_exhaustive]
pub enum RequestError {
    NotJSON,
    NoUTF8,
    NetworkError,
    SerializeError(serde_json::Error),
    DeserializeError(serde_json::Error),
    NotFoundOrNullBody,
    Unauthorized,
}

impl Error for RequestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SerializeError(err) | Self::DeserializeError(err) => Some(err),
            Self::NotJSON
            | Self::NoUTF8
            | Self::NetworkError
            | Self::NotFoundOrNullBody
            | Self::Unauthorized => None,
        }
    }
}

impl Display for RequestError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotJSON => write!(f, "Invalid JSON"),
            Self::NoUTF8 => write!(f, "Utf8 error"),
            Self::NetworkError => write!(f, "Network error"),
            Self::SerializeError(e) => write!(f, "Failed to serialize request: {e}"),
            Self::DeserializeError(e) => write!(f, "Failed to deserialize response: {e}"),
            Self::NotFoundOrNullBody => write!(f, "Body is null or record is not found"),
            Self::Unauthorized => write!(f, "Unauthorized"),
        }
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum ServerEventError {
    ConnectionError,
    StreamEnded,
    InvalidStatusCode(u16),
    InvalidContentType(String),
    ParseError(String),
    TransportError(String),
}

impl Error for ServerEventError {}

impl Display for ServerEventError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConnectionError => write!(f, "Connection error for server events"),
            Self::StreamEnded => write!(f, "Server event stream ended"),
            Self::InvalidStatusCode(status) => {
                write!(f, "Unexpected HTTP status code for server events: {status}")
            }
            Self::InvalidContentType(ct) => {
                write!(f, "Unexpected content type for server events: {ct}")
            }
            Self::ParseError(err) => write!(f, "Failed to parse server event: {err}"),
            Self::TransportError(err) => write!(f, "Server event transport error: {err}"),
        }
    }
}

impl From<reqwest_eventsource::Error> for ServerEventError {
    fn from(err: reqwest_eventsource::Error) -> Self {
        match err {
            reqwest_eventsource::Error::StreamEnded => Self::StreamEnded,
            reqwest_eventsource::Error::InvalidStatusCode(status, _) => {
                Self::InvalidStatusCode(status.as_u16())
            }
            reqwest_eventsource::Error::InvalidContentType(ct, _) => {
                Self::InvalidContentType(ct.to_str().unwrap_or("<non-utf8>").to_owned())
            }
            reqwest_eventsource::Error::Transport(err) => Self::TransportError(err.to_string()),
            reqwest_eventsource::Error::Utf8(err) => Self::ParseError(err.to_string()),
            reqwest_eventsource::Error::Parser(err) => Self::ParseError(err.to_string()),
            reqwest_eventsource::Error::InvalidLastEventId(id) => {
                Self::ParseError(format!("Invalid last event id: {id}"))
            }
        }
    }
}
