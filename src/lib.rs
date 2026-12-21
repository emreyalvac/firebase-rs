use constants::{AUTH, Method};
use reqwest::StatusCode;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;
use utils::check_uri;

pub use constants::Response;
pub use errors::{RequestError, RequestResult, ServerEventError, UrlParseError, UrlParseResult};
pub use params::Params;
pub use sse::ServerEvents;

mod constants;
mod errors;
mod params;
mod sse;
mod utils;

#[derive(Debug, Clone)]
pub struct Firebase {
    uri: Url,
    client: reqwest::Client,
}

impl Firebase {
    /// ```rust
    /// use firebase_rs::Firebase;
    ///
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap();
    /// ```
    pub fn new(uri: &str) -> UrlParseResult<Self> {
        Self::with_client(uri, reqwest::Client::new())
    }

    /// Creates a new [`Firebase`] instance using a custom [`reqwest::Client`].
    pub fn with_client(uri: &str, client: reqwest::Client) -> UrlParseResult<Self> {
        let uri = check_uri(uri)?;
        Ok(Self { uri, client })
    }

    /// ```rust
    /// const URI: &str = "https://myfirebase.firebaseio.com";
    /// const AUTH_KEY: &str = "my-auth-key";
    ///
    /// use firebase_rs::Firebase;
    ///
    /// let firebase = Firebase::auth(URI, AUTH_KEY).unwrap();
    /// ```
    pub fn auth(uri: &str, auth_key: &str) -> UrlParseResult<Self> {
        let mut uri = check_uri(uri)?;
        uri.query_pairs_mut().append_pair(AUTH, auth_key);
        Ok(Self {
            uri,
            client: reqwest::Client::new(),
        })
    }

    pub(crate) fn from_parts(uri: Url, client: reqwest::Client) -> Self {
        Self { uri, client }
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    ///
    /// # async fn run() {
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().with_params().start_at(1).order_by("name").equal_to(5).finish();
    /// let result = firebase.get::<String>().await;
    /// # }
    /// ```
    pub fn with_params(&self) -> Params {
        Params::with_client(self.uri.clone(), self.client.clone())
    }

    /// To use simple interface with synchronous callbacks, pair with `.listen()`:
    /// ```rust
    /// use firebase_rs::Firebase;
    /// # async fn run() {
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users");
    /// let stream = firebase.with_realtime_events().unwrap();
    /// stream.listen(|event_type, data| {
    ///                     println!("{:?} {:?}", event_type, data);
    ///                 }, |err| println!("{:?}", err), false).await;
    /// # }
    /// ```
    ///
    /// To use streaming interface for async code, pair with `.stream()`:
    /// ```rust
    /// use firebase_rs::Firebase;
    /// use futures_util::StreamExt;
    ///
    /// # async fn run() {
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users");
    /// let stream = firebase.with_realtime_events()
    ///              .unwrap()
    ///              .stream(true);
    /// stream.for_each(|event| {
    ///           match event {
    ///               Ok((event_type, maybe_data)) => println!("{:?} {:?}", event_type, maybe_data),
    ///               Err(err) => println!("{:?}", err),
    ///           }
    ///           futures_util::future::ready(())
    ///        }).await;
    /// # }
    /// ```
    pub fn with_realtime_events(&self) -> Option<ServerEvents> {
        ServerEvents::with_client(self.uri.clone(), self.client.clone())
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    ///
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users").at("USER_ID").at("f69111a8a5258c15286d3d0bd4688c55");
    /// ```
    pub fn at(&self, path: &str) -> Self {
        Self {
            uri: self.build_uri(path),
            client: self.client.clone(),
        }
    }

    fn build_uri(&self, path: &str) -> Url {
        let mut segments: Vec<&str> = self
            .uri
            .path_segments()
            .into_iter()
            .flatten()
            .filter(|segment| !segment.is_empty())
            .map(|segment| segment.trim_end_matches(".json"))
            .filter(|segment| !segment.is_empty())
            .collect();

        for segment in path.split('/').filter(|segment| !segment.is_empty()) {
            let clean = segment.trim_end_matches(".json");
            if !clean.is_empty() {
                segments.push(clean);
            }
        }

        let mut uri = self.uri.clone();
        if segments.is_empty() {
            uri.set_path("/.json");
        } else {
            uri.set_path(&format!("/{}.json", segments.join("/")));
        }

        uri
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    ///
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users");
    /// let uri = firebase.get_uri();
    /// ```
    pub fn get_uri(&self) -> String {
        self.uri.to_string()
    }

    async fn request(
        &self,
        uri: &Url,
        method: Method,
        data: Option<Value>,
    ) -> RequestResult<Response> {
        if matches!(method, Method::Put | Method::Patch | Method::Post) && data.is_none() {
            return Err(RequestError::NotFoundOrNullBody);
        }

        let mut builder = self.client.request(method.into(), uri.clone());
        if let Some(body) = data {
            builder = builder.json(&body);
        }

        let response = builder
            .send()
            .await
            .map_err(|_| RequestError::NetworkError)?;

        match response.status() {
            StatusCode::OK | StatusCode::NO_CONTENT => {
                let data = response
                    .text()
                    .await
                    .map_err(|_| RequestError::NetworkError)?;
                Ok(Response { data })
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(RequestError::Unauthorized),
            StatusCode::NOT_FOUND => Err(RequestError::NotFoundOrNullBody),
            _ => Err(RequestError::NetworkError),
        }
    }

    async fn request_generic<T>(&self, method: Method) -> RequestResult<T>
    where
        T: DeserializeOwned,
    {
        let response = self.request(&self.uri, method, None).await?;
        let value: Value =
            serde_json::from_str(&response.data).map_err(|_| RequestError::NotJSON)?;

        serde_json::from_value(value).map_err(RequestError::DeserializeError)
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    /// use serde::{Serialize, Deserialize};
    ///
    /// #[derive(Serialize, Deserialize, Debug)]
    /// struct User {
    ///    name: String
    /// }
    ///
    /// # async fn run() {
    /// let user = User { name: String::default() };
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users");
    /// let users = firebase.set(&user).await;
    /// # }
    /// ```
    pub async fn set<T>(&self, data: &T) -> RequestResult<Response>
    where
        T: Serialize,
    {
        let data = serde_json::to_value(data).map_err(RequestError::SerializeError)?;
        self.request(&self.uri, Method::Post, Some(data)).await
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    /// use serde::{Serialize, Deserialize};
    ///
    /// #[derive(Serialize, Deserialize, Debug)]
    /// struct User {
    ///    name: String
    /// }
    ///
    /// # async fn run() {
    /// let user = User { name: String::default() };
    /// let mut firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users");
    /// let users = firebase.set_with_key("myKey", &user).await;
    /// # }
    /// ```
    pub async fn set_with_key<T>(&mut self, key: &str, data: &T) -> RequestResult<Response>
    where
        T: Serialize,
    {
        let uri = self.build_uri(key);
        let data = serde_json::to_value(data).map_err(RequestError::SerializeError)?;

        self.request(&uri, Method::Put, Some(data)).await
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    ///
    /// # async fn run() {
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users");
    /// let users = firebase.get_as_string().await;
    /// # }
    /// ```
    pub async fn get_as_string(&self) -> RequestResult<Response> {
        self.request(&self.uri, Method::Get, None).await
    }

    /// ```rust
    /// use std::collections::HashMap;
    /// use firebase_rs::Firebase;
    /// use serde::{Serialize, Deserialize};
    ///
    /// #[derive(Serialize, Deserialize, Debug)]
    /// struct User {
    ///     name: String
    /// }
    ///
    /// # async fn run() {
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users").at("USER_ID");
    /// let user = firebase.get::<User>().await;
    ///
    /// // OR
    ///
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users");
    /// let user = firebase.get::<HashMap<String, User>>().await;
    /// # }
    /// ```
    pub async fn get<T>(&self) -> RequestResult<T>
    where
        T: DeserializeOwned,
    {
        self.request_generic::<T>(Method::Get).await
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    ///
    /// # async fn run() {
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users").at("USER_ID");
    /// firebase.delete().await;
    /// # }
    /// ```
    pub async fn delete(&self) -> RequestResult<Response> {
        self.request(&self.uri, Method::Delete, None).await
    }

    /// ```rust
    /// use firebase_rs::Firebase;
    /// use serde::{Serialize, Deserialize};
    ///
    /// #[derive(Serialize, Deserialize, Debug)]
    /// struct User {
    ///     name: String
    /// }
    ///
    /// # async fn run() {
    /// let user = User { name: String::default() };
    /// let firebase = Firebase::new("https://myfirebase.firebaseio.com").unwrap().at("users").at("USER_ID");
    /// let users = firebase.update(&user).await;
    /// # }
    /// ```
    pub async fn update<T>(&self, data: &T) -> RequestResult<Response>
    where
        T: Serialize,
    {
        let value = serde_json::to_value(data).map_err(RequestError::SerializeError)?;
        self.request(&self.uri, Method::Patch, Some(value)).await
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use serde::{Deserialize, Serialize};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use url::Url;

    use crate::{Firebase, RequestError, UrlParseError};

    const URI: &str = "https://firebase_id.firebaseio.com";
    const URI_WITH_SLASH: &str = "https://firebase_id.firebaseio.com/";
    const URI_NON_HTTPS: &str = "http://firebase_id.firebaseio.com/";

    #[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
    struct User {
        name: String,
    }

    async fn spawn_mock_server(
        status: &'static str,
        body: &'static str,
    ) -> (Url, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();

            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            request
        });

        let url = Url::parse(&format!("http://{addr}")).unwrap();
        (url, handle)
    }

    #[tokio::test]
    async fn simple() {
        let firebase = Firebase::new(URI).unwrap();
        assert_eq!(URI_WITH_SLASH, firebase.get_uri());
    }

    #[tokio::test]
    async fn non_https() {
        let firebase = Firebase::new(URI_NON_HTTPS).map_err(|e| e.to_string());
        assert_eq!(firebase.err(), Some(UrlParseError::NotHttps.to_string()));
    }

    #[tokio::test]
    async fn invalid_url_has_error_source() {
        let err = Firebase::new("not a valid url").unwrap_err();
        assert!(matches!(err, UrlParseError::Parser(_)));
        assert!(err.source().is_some());
    }

    #[tokio::test]
    async fn with_auth() {
        let firebase = Firebase::auth(URI, "auth_key").unwrap();
        assert_eq!(format!("{URI}/?auth=auth_key"), firebase.get_uri());
    }

    #[test]
    fn nested_at_paths_and_slashes() {
        let firebase = Firebase::new(URI)
            .unwrap()
            .at("/users/")
            .at("USER_ID.json")
            .at("profile/settings");

        assert_eq!(
            firebase.get_uri(),
            format!("{URI}/users/USER_ID/profile/settings.json")
        );
    }

    #[test]
    fn at_preserves_auth_query() {
        let firebase = Firebase::auth(URI, "secret").unwrap().at("users").at("42");
        assert_eq!(
            firebase.get_uri(),
            format!("{URI}/users/42.json?auth=secret")
        );
    }

    #[tokio::test]
    async fn http_get_and_deserialize() {
        let (url, handle) = spawn_mock_server("200 OK", r#"{"name":"Ada"}"#).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("users/1");

        let user: User = firebase.get().await.unwrap();
        assert_eq!(user, User { name: "Ada".into() });

        let raw_req = handle.await.unwrap();
        assert!(raw_req.starts_with("GET /users/1.json HTTP/1.1"));
    }

    #[tokio::test]
    async fn http_get_as_string() {
        let (url, _) = spawn_mock_server("200 OK", r#"{"ok":true}"#).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("status");

        let res = firebase.get_as_string().await.unwrap();
        assert_eq!(res.data, r#"{"ok":true}"#);
    }

    #[tokio::test]
    async fn http_set_posts_json() {
        let (url, handle) = spawn_mock_server("200 OK", r#"{"name":"-abc123"}"#).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("users");

        let res = firebase
            .set(&User {
                name: "Grace".into(),
            })
            .await
            .unwrap();
        assert_eq!(res.data, r#"{"name":"-abc123"}"#);

        let raw_req = handle.await.unwrap();
        assert!(raw_req.starts_with("POST /users.json HTTP/1.1"));
        assert!(raw_req.contains(r#"{"name":"Grace"}"#));
    }

    #[tokio::test]
    async fn http_set_with_key_puts_without_mutating_uri() {
        let (url, handle) = spawn_mock_server("200 OK", r#"{"name":"Linus"}"#).await;
        let mut firebase = Firebase::from_parts(url.clone(), reqwest::Client::new()).at("users");
        let original_uri = firebase.get_uri();

        let res = firebase
            .set_with_key(
                "linus",
                &User {
                    name: "Linus".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(res.data, r#"{"name":"Linus"}"#);
        assert_eq!(firebase.get_uri(), original_uri);

        let raw_req = handle.await.unwrap();
        assert!(raw_req.starts_with("PUT /users/linus.json HTTP/1.1"));
    }

    #[tokio::test]
    async fn http_update_and_delete() {
        let (url, handle) = spawn_mock_server("200 OK", r#"{"name":"Updated"}"#).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("users/1");
        firebase
            .update(&User {
                name: "Updated".into(),
            })
            .await
            .unwrap();
        let raw_req = handle.await.unwrap();
        assert!(raw_req.starts_with("PATCH /users/1.json HTTP/1.1"));

        let (url, handle) = spawn_mock_server("204 No Content", "").await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new()).at("users/1");
        let res = firebase.delete().await.unwrap();
        assert!(res.data.is_empty());
        let raw_req = handle.await.unwrap();
        assert!(raw_req.starts_with("DELETE /users/1.json HTTP/1.1"));
    }

    #[tokio::test]
    async fn http_error_statuses_and_invalid_json() {
        let (url, _) = spawn_mock_server("401 Unauthorized", "").await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new());
        assert!(matches!(
            firebase.get_as_string().await,
            Err(RequestError::Unauthorized)
        ));

        let (url, _) = spawn_mock_server("404 Not Found", "").await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new());
        assert!(matches!(
            firebase.get_as_string().await,
            Err(RequestError::NotFoundOrNullBody)
        ));

        let (url, _) = spawn_mock_server("200 OK", "not-json").await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new());
        assert!(matches!(
            firebase.get::<User>().await,
            Err(RequestError::NotJSON)
        ));

        let (url, _) = spawn_mock_server("200 OK", r#"{"wrong_field":123}"#).await;
        let firebase = Firebase::from_parts(url, reqwest::Client::new());
        let err = firebase.get::<User>().await.unwrap_err();
        assert!(matches!(err, RequestError::DeserializeError(_)));
        assert!(err.source().is_some());
    }
}
