use std::pin::Pin;

use futures_util::{Stream, StreamExt};
use reqwest_eventsource::{Event, EventSource};
use url::Url;

use crate::errors::ServerEventError;

pub type EventStream =
    Pin<Box<dyn Stream<Item = Result<(String, Option<String>), ServerEventError>> + Send>>;

pub struct ServerEvents {
    event_source: EventSource,
}

impl ServerEvents {
    pub fn new(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        Self::with_client(url, reqwest::Client::new())
    }

    pub(crate) fn with_client(url: Url, client: reqwest::Client) -> Option<Self> {
        let event_source = EventSource::new(client.get(url)).ok()?;
        Some(Self { event_source })
    }

    pub async fn listen(
        self,
        stream_event: impl Fn(String, Option<String>),
        stream_err: impl Fn(ServerEventError),
        keep_alive_friendly: bool,
    ) {
        self.stream(keep_alive_friendly)
            .for_each(|event| {
                match event {
                    Ok((event_type, maybe_data)) => stream_event(event_type, maybe_data),
                    Err(err) => stream_err(err),
                }
                futures_util::future::ready(())
            })
            .await;
    }

    pub fn stream(self, keep_alive_friendly: bool) -> EventStream {
        Box::pin(self.event_source.filter_map(move |event| async move {
            match event {
                Ok(Event::Open) => None,
                Ok(Event::Message(ev)) => {
                    if ev.event == "keep-alive" && !keep_alive_friendly {
                        return None;
                    }

                    let data = (ev.data != "null").then_some(ev.data);
                    Some(Ok((ev.event, data)))
                }
                Err(err) => Some(Err(ServerEventError::from(err))),
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use url::Url;

    use crate::{Firebase, ServerEventError, ServerEvents};

    async fn spawn_sse_server(response: String) -> (Url, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
            socket.write_all(response.as_bytes()).await.unwrap();
            let _ = socket.shutdown().await;
            request
        });

        let url = Url::parse(&format!("http://{addr}")).unwrap();
        (url, handle)
    }

    #[test]
    fn invalid_url_returns_none() {
        assert!(ServerEvents::new("not a valid url").is_none());
    }

    #[tokio::test]
    async fn firebase_sse_events_filter_keep_alive() {
        let body = concat!(
            "event: put\n",
            "data: {\"path\":\"/\",\"data\":{\"name\":\"Ada\"}}\n\n",
            "event: keep-alive\n",
            "data: null\n\n",
            "event: patch\n",
            "data: {\"path\":\"/\",\"data\":{\"age\":36}}\n\n",
            "event: cancel\n",
            "data: null\n\n",
            "event: auth_revoked\n",
            "data: credential is no longer valid\n\n",
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n{body}"
        );

        let (url, handle) = spawn_sse_server(response).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("users");
        let mut stream = firebase.with_realtime_events().unwrap().stream(false);

        let events: Vec<_> = (&mut stream)
            .take(4)
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .map(Result::unwrap)
            .collect();

        assert_eq!(
            events,
            vec![
                (
                    "put".to_owned(),
                    Some(r#"{"path":"/","data":{"name":"Ada"}}"#.to_owned()),
                ),
                (
                    "patch".to_owned(),
                    Some(r#"{"path":"/","data":{"age":36}}"#.to_owned()),
                ),
                ("cancel".to_owned(), None),
                (
                    "auth_revoked".to_owned(),
                    Some("credential is no longer valid".to_owned()),
                ),
            ]
        );

        let raw_req = handle.await.unwrap();
        assert!(raw_req.starts_with("GET /users.json HTTP/1.1"));
        assert!(
            raw_req
                .to_ascii_lowercase()
                .contains("accept: text/event-stream")
        );
    }

    #[tokio::test]
    async fn firebase_sse_keep_alive_friendly_emits_keep_alive() {
        let body =
            "event: keep-alive\ndata: null\n\nevent: put\ndata: {\"path\":\"/\",\"data\":1}\n\n";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{body}"
        );

        let (url, _) = spawn_sse_server(response).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("counter");
        let mut stream = firebase.with_realtime_events().unwrap().stream(true);

        let first = stream.next().await.unwrap().unwrap();
        let second = stream.next().await.unwrap().unwrap();

        assert_eq!(first, ("keep-alive".to_owned(), None));
        assert_eq!(
            second,
            (
                "put".to_owned(),
                Some(r#"{"path":"/","data":1}"#.to_owned())
            )
        );
    }

    #[tokio::test]
    async fn firebase_sse_follows_307_redirect() {
        let target_body = "event: put\ndata: {\"path\":\"/\",\"data\":\"ok\"}\n\n";
        let target_response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{target_body}"
        );
        let (target_url, _) = spawn_sse_server(target_response).await;

        let redirect_response = format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: {target_url}users.json\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let (redirect_url, _) = spawn_sse_server(redirect_response).await;

        let firebase = Firebase::from_parts(redirect_url, reqwest::Client::new()).at("users");
        let mut stream = firebase.with_realtime_events().unwrap().stream(false);

        let event = stream.next().await.unwrap().unwrap();
        assert_eq!(
            event,
            (
                "put".to_owned(),
                Some(r#"{"path":"/","data":"ok"}"#.to_owned())
            )
        );
    }

    #[tokio::test]
    async fn firebase_sse_error_status_and_content_type() {
        let unauthorized =
            "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_owned();
        let (url, _) = spawn_sse_server(unauthorized).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("secret");
        let mut stream = firebase.with_realtime_events().unwrap().stream(false);
        let err = stream.next().await.unwrap().unwrap_err();
        assert!(matches!(err, ServerEventError::InvalidStatusCode(401)));

        let wrong_ct = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".to_owned();
        let (url, _) = spawn_sse_server(wrong_ct).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("users");
        let mut stream = firebase.with_realtime_events().unwrap().stream(false);
        let err = stream.next().await.unwrap().unwrap_err();
        assert!(matches!(err, ServerEventError::InvalidContentType(_)));
    }
}
