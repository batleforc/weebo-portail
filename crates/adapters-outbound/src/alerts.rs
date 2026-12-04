//! The alert sources (RFC 0019 §6.2): one client per configured source,
//! bound to its URL (`https://<host>` or `http://<svc>.<ns>.svc`, checked at
//! start), redirects not followed, 10 s per call, 4 MiB at most, its token
//! sent as a bearer or a basic password. Each tool's shape stays in its own
//! module; errors are a short cause, never a body, a token nor a URL (T8).

use catalog_application::alerts::AlertSource;
use catalog_application::components::ForgeFailure;
use catalog_domain::alerts::{FiringAlert, MAX_ANSWER, SourceKind};
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};

pub use crate::http::ForgeError;
use crate::http::{Body, ReadHttp};

mod alertmanager;
mod gatus;
mod kuma;

/// How a source is authenticated.
#[derive(Clone)]
pub enum Auth {
    None,
    /// `Authorization: Bearer <token>` (Alertmanager, Grafana, Gatus).
    Bearer(String),
    /// Uptime Kuma's API key, as the password of a basic auth.
    BasicPassword(String),
}

/// One configured source, or one disabled at start (its secret could not
/// be read, decision 14): it then always answers `SecretUnreadable`.
pub struct HttpAlertSource {
    kind: SourceKind,
    client: Option<ReadHttp>,
    auth: Option<HeaderValue>,
}

impl HttpAlertSource {
    pub fn new(kind: SourceKind, url: &str, auth: Auth) -> Result<Self, ForgeError> {
        let header = match auth {
            Auth::None => None,
            Auth::Bearer(token) => Some(format!("Bearer {}", token.trim())),
            Auth::BasicPassword(key) => Some(format!("Basic {}", basic(key.trim()))),
        };
        let auth = header
            .map(|h| {
                HeaderValue::from_str(&h)
                    .map(|mut v| {
                        v.set_sensitive(true);
                        v
                    })
                    .map_err(|_| ForgeError::Client("the token is not a header value".into()))
            })
            .transpose()?;
        Ok(Self {
            kind,
            client: Some(ReadHttp::new(url, None)?),
            auth,
        })
    }

    /// Disabled (`SecretUnreadable`): every read is refused.
    pub fn is_disabled(&self) -> bool {
        self.client.is_none()
    }

    pub fn disabled(kind: SourceKind) -> Self {
        Self {
            kind,
            client: None,
            auth: None,
        }
    }

    /// `GET {base}{path}?{query}` within `MAX_ANSWER`, as bytes.
    async fn get(
        &self,
        client: &ReadHttp,
        path: &str,
        query: Option<&str>,
    ) -> Result<Vec<u8>, String> {
        let mut url = client
            .url(path)
            .map_err(|_| "URL left the configured host".to_owned())?;
        url.set_query(query);
        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/plain"),
        );
        if let Some(auth) = &self.auth {
            headers.insert(AUTHORIZATION, auth.clone());
        }
        match client.get(url, headers, MAX_ANSWER).await {
            Ok(Body::Ok(bytes)) => Ok(bytes),
            Ok(Body::NotFound) => Err("HTTP 404".into()),
            Ok(Body::TooLarge) => Err("answer too large".into()),
            Err(ForgeFailure::Unreachable(m) | ForgeFailure::Down(m)) => Err(m),
            Err(ForgeFailure::Forbidden) => Err("HTTP 403".into()),
            Err(ForgeFailure::Quota { .. }) => Err("rate limited".into()),
        }
    }
}

/// Base64 of `:<password>` (no user), without a dependency of its own.
fn basic(password: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(format!(":{password}"))
}

impl AlertSource for HttpAlertSource {
    async fn firing(&self) -> Result<Vec<FiringAlert>, String> {
        let Some(client) = &self.client else {
            return Err("SecretUnreadable".into());
        };
        match self.kind {
            SourceKind::Alertmanager => {
                let body = self
                    .get(client, alertmanager::PATH, Some(alertmanager::QUERY))
                    .await?;
                alertmanager::parse(&body)
            }
            // shortcut: RFC 0019 decision 7 and §6.P.6, the path of Grafana's
            // built-in Alertmanager is the one the RFC names, not yet
            // confirmed against Grafana 13 (nor that a weak role gets 403).
            SourceKind::Grafana => {
                let body = self
                    .get(
                        client,
                        alertmanager::GRAFANA_PATH,
                        Some(alertmanager::QUERY),
                    )
                    .await?;
                alertmanager::parse(&body)
            }
            SourceKind::Gatus => gatus::parse(&self.get(client, gatus::PATH, None).await?),
            SourceKind::UptimeKuma => kuma::parse(&self.get(client, kuma::PATH, None).await?),
            // A plugin's kind has its own source (RFC 0020 §6.3).
            SourceKind::Plugin => Err("not a core kind".into()),
        }
    }
}
