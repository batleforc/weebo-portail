//! The Forgejo OAuth2 client of the portal (RFC 0010 phase 2, §6.2): the
//! authorization request (`state`, PKCE S256) and the code exchange as a
//! confidential client. Written by hand on `reqwest`, next to the Dex flow.
//!
//! The client credentials are files (the Secret written by the Forgejo
//! operator, mounted, optional), read again at each use: a rotation needs
//! no restart, a missing file only disables the phase 2 button (§4.1).
//! The access token comes back as a [`Secret`]; the token response has no
//! `Debug`, is never logged, not even its parse error (threat T5), and its
//! refresh token is never read (serde skips the field).

use std::path::PathBuf;
use std::time::Duration;

use reqwest::Url;
use serde::Deserialize;

use crate::Secret;
use crate::oidc::{allowed_url, pkce_challenge, random_token};

/// RFC 0010 §6.2: 2 s to connect, 5 s per call to Forgejo.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// A token response, a user, a file or a pull request: well under this.
pub const MAX_ANSWER_BYTES: usize = 256 * 1024;
/// A client id or secret file is a few dozen bytes.
const MAX_CREDENTIAL_BYTES: u64 = 4096;

pub struct ForgejoOAuthConfig {
    /// `https://<host>` (`http://` only on a loopback host, tests).
    pub forge_url: String,
    /// `<public_url>/auth/forgejo/callback`, the application's only URI.
    pub redirect_uri: String,
    pub client_id_file: PathBuf,
    pub client_secret_file: PathBuf,
    /// Extra CA (PEM), when the forge is signed by an internal CA.
    pub ca_pem: Option<Vec<u8>>,
}

/// Why the Forgejo flow stopped. Carries no part of a token or a body.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ForgeAuthError {
    #[error("forge configuration: {0}")]
    Config(String),
    #[error("client credentials file missing, empty or unreadable")]
    Credentials,
    #[error("forgejo refused the client credentials (invalid_client)")]
    InvalidClient,
    #[error("forgejo refused the code (invalid_grant)")]
    InvalidGrant,
    #[error("forgejo did not answer")]
    Unavailable,
    #[error("token endpoint answered {0}")]
    Refused(u16),
    #[error("token response unreadable")]
    Unreadable,
}

/// What the flow cookie keeps for the callback: the `state` to compare,
/// the PKCE verifier to send, and the branch suffix (RFC 0010 §4.2: 64
/// random bits once per flow, 16 hex digits; threat T14).
pub struct ForgeGrant {
    pub state: String,
    pub verifier: String,
    pub suffix: String,
}

fn suffix() -> Result<String, ForgeAuthError> {
    let mut bytes = [0_u8; 8];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| ForgeAuthError::Unavailable)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// No `Debug`, no `Serialize`: it cannot be printed. `refresh_token`,
/// `id_token`, `expires_in` are not fields, so they are never read.
#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
}

/// The only part of an error body read: RFC 6749 §5.2 `error`.
#[derive(Deserialize)]
struct TokenError {
    error: String,
}

pub struct ForgejoOAuth {
    http: reqwest::Client,
    authorize: Url,
    token: Url,
    redirect_uri: String,
    client_id_file: PathBuf,
    client_secret_file: PathBuf,
}

fn config_error(e: impl std::fmt::Display) -> ForgeAuthError {
    ForgeAuthError::Config(e.to_string())
}

/// A credential file, trimmed; missing, empty or oversized: `Credentials`.
fn read_credential(path: &std::path::Path) -> Result<Secret, ForgeAuthError> {
    let too_big = std::fs::metadata(path)
        .map(|m| m.len() > MAX_CREDENTIAL_BYTES)
        .unwrap_or(true);
    if too_big {
        return Err(ForgeAuthError::Credentials);
    }
    let text = std::fs::read_to_string(path).map_err(|_| ForgeAuthError::Credentials)?;
    let value = text.trim();
    if value.is_empty() {
        return Err(ForgeAuthError::Credentials);
    }
    Ok(Secret::new(value.to_owned()))
}

/// The body of `response`, at most `max` bytes; `None` past it or on a
/// cut. Shared with the portal's Forgejo write client.
pub async fn read_capped(mut response: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if body.len().saturating_add(chunk.len()) > max {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    Some(body)
}

impl ForgejoOAuth {
    /// Builds the client; reads no credential yet.
    pub fn new(config: ForgejoOAuthConfig) -> Result<Self, ForgeAuthError> {
        let base = Url::parse(config.forge_url.trim_end_matches('/')).map_err(config_error)?;
        if !allowed_url(&base) {
            return Err(config_error("the forge must be https://"));
        }
        let mut builder = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(CALL_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none());
        if let Some(pem) = &config.ca_pem {
            builder = builder
                .add_root_certificate(reqwest::Certificate::from_pem(pem).map_err(config_error)?);
        }
        let join = |p: &str| base.join(p).map_err(config_error);
        Ok(Self {
            http: builder.build().map_err(config_error)?,
            authorize: join("/login/oauth/authorize")?,
            token: join("/login/oauth/access_token")?,
            redirect_uri: config.redirect_uri,
            client_id_file: config.client_id_file,
            client_secret_file: config.client_secret_file,
        })
    }

    /// The HTTP client, with the §6.2 timeouts, for the API calls too.
    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Both credential files are there: the phase 2 button is enabled.
    pub fn ready(&self) -> bool {
        read_credential(&self.client_id_file).is_ok()
            && read_credential(&self.client_secret_file).is_ok()
    }

    /// The URL the browser follows, and what the callback must bring back.
    /// No `scope`: Forgejo 16 has none for OAuth2 (RFC 0010 [R9]).
    pub fn begin(&self) -> Result<(Url, ForgeGrant), ForgeAuthError> {
        let client_id = read_credential(&self.client_id_file)?;
        let rand = |_| ForgeAuthError::Unavailable;
        let grant = ForgeGrant {
            state: random_token().map_err(rand)?,
            verifier: random_token().map_err(rand)?,
            suffix: suffix()?,
        };
        let mut url = self.authorize.clone();
        url.query_pairs_mut()
            .append_pair("client_id", client_id.expose())
            .append_pair("redirect_uri", &self.redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("state", &grant.state)
            .append_pair("code_challenge", &pkce_challenge(&grant.verifier))
            .append_pair("code_challenge_method", "S256");
        Ok((url, grant))
    }

    /// The code exchanged for the person's access token, with the PKCE
    /// verifier and the client secret (read now: rotation). The caller has
    /// already compared `state` (threat T11).
    pub async fn exchange(&self, code: &str, verifier: &str) -> Result<Secret, ForgeAuthError> {
        let client_id = read_credential(&self.client_id_file)?;
        let client_secret = read_credential(&self.client_secret_file)?;
        let response = self
            .http
            .post(self.token.clone())
            .basic_auth(client_id.expose(), Some(client_secret.expose()))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("code_verifier", verifier),
            ])
            .send()
            .await
            .map_err(|_| ForgeAuthError::Unavailable)?;
        let status = response.status();
        let body = read_capped(response, MAX_ANSWER_BYTES)
            .await
            .ok_or(ForgeAuthError::Unavailable)?;
        if !status.is_success() {
            // Forgejo answers 400 with `error` (RFC 6749 §5.2); only that
            // word is read, never echoed.
            let error = serde_json::from_slice::<TokenError>(&body).map(|e| e.error);
            return Err(match error.as_deref() {
                Ok("invalid_client") => ForgeAuthError::InvalidClient,
                Ok("invalid_grant") => ForgeAuthError::InvalidGrant,
                _ if status == reqwest::StatusCode::UNAUTHORIZED => ForgeAuthError::InvalidClient,
                _ => ForgeAuthError::Refused(status.as_u16()),
            });
        }
        // The parse error is dropped: serde may quote the value it read.
        let tokens: TokenResponse =
            serde_json::from_slice(&body).map_err(|_| ForgeAuthError::Unreadable)?;
        if tokens.access_token.is_empty() {
            return Err(ForgeAuthError::Unreadable);
        }
        Ok(Secret::new(tokens.access_token))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(dir: &std::path::Path, id: Option<&str>, secret: Option<&str>) -> ForgejoOAuth {
        let idf = dir.join("FORGEJO_CLIENT_ID");
        let sf = dir.join("FORGEJO_CLIENT_SECRET");
        for (p, v) in [(&idf, id), (&sf, secret)] {
            match v {
                Some(v) => std::fs::write(p, v).unwrap(),
                None => drop(std::fs::remove_file(p)),
            }
        }
        ForgejoOAuth::new(ForgejoOAuthConfig {
            forge_url: "https://git.weebo.poc".into(),
            redirect_uri: "https://portal.weebo.poc/auth/forgejo/callback".into(),
            client_id_file: idf,
            client_secret_file: sf,
            ca_pem: None,
        })
        .unwrap()
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("portal-auth-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn begin_asks_for_a_code_with_pkce_and_no_scope() {
        let d = dir("begin");
        let oauth = files(&d, Some("client-1\n"), Some("x"));
        assert!(oauth.ready());
        let (url, grant) = oauth.begin().unwrap();
        assert!(
            url.as_str()
                .starts_with("https://git.weebo.poc/login/oauth/authorize?")
        );
        let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(q["client_id"], "client-1");
        assert_eq!(q["state"], grant.state);
        assert_eq!(q["code_challenge"], pkce_challenge(&grant.verifier));
        assert_eq!(q["code_challenge_method"], "S256");
        assert!(!q.contains_key("scope"));
        assert_eq!(grant.suffix.len(), 16);
        assert!(grant.suffix.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(grant.suffix, oauth.begin().unwrap().1.suffix);
    }

    /// RFC 0010 §4.1, §10.2: a missing or empty file disables phase 2 only.
    #[test]
    fn missing_or_empty_credentials_are_not_ready() {
        let d = dir("missing");
        assert!(!files(&d, None, Some("x")).ready());
        assert!(!files(&d, Some("id"), Some("  \n")).ready());
        let oauth = files(&d, None, None);
        assert_eq!(oauth.begin().err(), Some(ForgeAuthError::Credentials));
    }

    #[test]
    fn only_https_forges() {
        let d = dir("https");
        let r = ForgejoOAuth::new(ForgejoOAuthConfig {
            forge_url: "http://git.weebo.poc".into(),
            redirect_uri: String::new(),
            client_id_file: d.join("a"),
            client_secret_file: d.join("b"),
            ca_pem: None,
        });
        assert!(matches!(r, Err(ForgeAuthError::Config(_))));
    }
}
