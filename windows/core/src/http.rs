//! The single HTTP transport boundary. Tests plug in a fake `HttpClient`; the app uses `UreqClient`.

use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
}

impl Request {
    pub const TIMEOUT: Duration = Duration::from_secs(20);

    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: "GET",
            url: url.into(),
            headers: Vec::new(),
            body: None,
            timeout: Self::TIMEOUT,
        }
    }

    pub fn post_json(url: impl Into<String>, body: Vec<u8>) -> Self {
        Self {
            method: "POST",
            url: url.into(),
            headers: vec![("Content-Type", "application/json".to_owned())],
            body: Some(body),
            timeout: Self::TIMEOUT,
        }
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Never follows redirects (tokens never leave the validated origin), stores no cookies,
/// returns any HTTP status as `Ok(Response)`, and maps transport errors to `Err(String)`.
pub trait HttpClient: Send + Sync {
    fn send(&self, req: &Request) -> Result<Response, String>;
}

const MAX_BODY: u64 = 16 << 20;

pub struct UreqClient {
    agent: ureq::Agent,
}

impl UreqClient {
    pub fn new() -> Self {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        // `server_url` enforces HTTPS-only except `http://localhost`; `https_only(false)` allows that exception.
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(false)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Request::TIMEOUT))
            .user_agent("Meantime/2.0")
            .build()
            .into();
        Self { agent }
    }
}

impl Default for UreqClient {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpClient for UreqClient {
    fn send(&self, req: &Request) -> Result<Response, String> {
        let mut builder = ureq::http::Request::builder()
            .method(req.method)
            .uri(&req.url);
        for (name, value) in &req.headers {
            builder = builder.header(*name, value);
        }
        let result = match &req.body {
            Some(body) => {
                let request = builder.body(body.as_slice()).map_err(|e| e.to_string())?;
                let request = self
                    .agent
                    .configure_request(request)
                    .timeout_global(Some(req.timeout))
                    .build();
                self.agent.run(request)
            }
            None => {
                let request = builder.body(()).map_err(|e| e.to_string())?;
                let request = self
                    .agent
                    .configure_request(request)
                    .timeout_global(Some(req.timeout))
                    .build();
                self.agent.run(request)
            }
        };
        let mut response = result.map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        Ok(Response { status, body })
    }
}
