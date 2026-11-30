//! The OIDC client of the portal (RFC 0007 §5.2, §6.3): discovery, the
//! authorization request (`state`, `nonce`, PKCE S256), the code exchange
//! with the client secret, and the ID token verified before use.
//! Written by hand on `reqwest` + `jsonwebtoken`: `openidconnect` pulls
//! `rsa`, under RUSTSEC-2023-0071 with no fix (docs/briques.md).

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::jwk::JwkSet;
use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::{AuthError, Secret, Verifier, VerifierConfig, Viewer};

const TIMEOUT: Duration = Duration::from_secs(10);

pub struct OidcConfig {
    /// `https://`; plain `http://` only on a loopback host (tests).
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Secret,
    /// `<public_url>/auth/callback`.
    pub redirect_uri: String,
    /// The apiserver's audience (`weebo-kube`).
    pub audience: String,
    /// Extra CA (PEM) for the issuer, when it is signed by an internal CA.
    pub ca_pem: Option<Vec<u8>>,
}

#[derive(Deserialize)]
struct ProviderMetadata {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

/// What the browser carries between `/auth/login` and `/auth/callback`,
/// in an encrypted cookie: the callback must present the same `state`, the
/// token the same `nonce`, the exchange the PKCE verifier.
#[derive(Serialize, Deserialize)]
pub struct LoginState {
    pub state: String,
    pub nonce: String,
    pub verifier: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: String,
}

pub struct Oidc {
    http: reqwest::Client,
    config: OidcConfig,
    authorization_endpoint: Url,
    token_endpoint: Url,
    jwks_uri: Url,
    verifier: Verifier,
}

fn issuer_error(e: impl std::fmt::Display) -> AuthError {
    AuthError::Issuer(e.to_string())
}

/// 32 random bytes, base64url: `state`, `nonce` and the PKCE verifier.
pub(crate) fn random_token() -> Result<String, AuthError> {
    let mut bytes = [0_u8; 32];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| issuer_error("no randomness"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub(crate) fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(aws_lc_rs::digest::digest(
        &aws_lc_rs::digest::SHA256,
        verifier.as_bytes(),
    ))
}

/// `https://`, or `http://` to a loopback host.
pub(crate) fn allowed_url(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")),
        _ => false,
    }
}

impl Oidc {
    /// Reads the issuer's metadata and keys. Fails closed: no portal
    /// without a verified issuer (`/readyz` stays red, RFC 0007 §10.2).
    pub async fn discover(config: OidcConfig) -> Result<Self, AuthError> {
        let issuer = Url::parse(&config.issuer).map_err(issuer_error)?;
        if !allowed_url(&issuer) {
            return Err(issuer_error("the issuer must be https://"));
        }
        let mut builder = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none());
        if let Some(pem) = &config.ca_pem {
            builder = builder
                .add_root_certificate(reqwest::Certificate::from_pem(pem).map_err(issuer_error)?);
        }
        let http = builder.build().map_err(issuer_error)?;
        let well_known = format!(
            "{}/.well-known/openid-configuration",
            config.issuer.trim_end_matches('/')
        );
        let metadata: ProviderMetadata = http
            .get(well_known)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(issuer_error)?
            .json()
            .await
            .map_err(issuer_error)?;
        if metadata.issuer != config.issuer {
            return Err(issuer_error("discovery names another issuer"));
        }
        let endpoint = |s: &str| -> Result<Url, AuthError> {
            let url = Url::parse(s).map_err(issuer_error)?;
            if allowed_url(&url) {
                Ok(url)
            } else {
                Err(issuer_error("an endpoint is not https://"))
            }
        };
        let oidc = Self {
            authorization_endpoint: endpoint(&metadata.authorization_endpoint)?,
            token_endpoint: endpoint(&metadata.token_endpoint)?,
            jwks_uri: endpoint(&metadata.jwks_uri)?,
            verifier: Verifier::new(
                VerifierConfig {
                    issuer: config.issuer.clone(),
                    client_id: config.client_id.clone(),
                    audience: config.audience.clone(),
                },
                JwkSet { keys: Vec::new() },
            ),
            http,
            config,
        };
        oidc.refresh_keys().await?;
        Ok(oidc)
    }

    /// Fetches the issuer's JWKS again (key rotation).
    pub async fn refresh_keys(&self) -> Result<(), AuthError> {
        let keys: JwkSet = self
            .http
            .get(self.jwks_uri.clone())
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(issuer_error)?
            .json()
            .await
            .map_err(issuer_error)?;
        self.verifier.set_keys(keys);
        Ok(())
    }

    /// The URL to send the browser to, and what it must bring back. The
    /// scope asks Dex for a token the apiserver accepts (`aud` = audience).
    pub fn begin(&self) -> Result<(Url, LoginState), AuthError> {
        let login = LoginState {
            state: random_token()?,
            nonce: random_token()?,
            verifier: random_token()?,
        };
        let mut url = self.authorization_endpoint.clone();
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.config.client_id)
            .append_pair("redirect_uri", &self.config.redirect_uri)
            .append_pair(
                "scope",
                &format!(
                    "openid email profile groups audience:server:client_id:{}",
                    self.config.audience
                ),
            )
            .append_pair("state", &login.state)
            .append_pair("nonce", &login.nonce)
            .append_pair("code_challenge", &pkce_challenge(&login.verifier))
            .append_pair("code_challenge_method", "S256");
        Ok((url, login))
    }

    /// The callback: `state` must match (T3, CSRF and session fixation),
    /// then the code is exchanged with the PKCE verifier and the token is
    /// verified with its `nonce` (T3, replay).
    pub async fn finish(
        &self,
        code: &str,
        state: &str,
        login: &LoginState,
    ) -> Result<Viewer, AuthError> {
        if state.is_empty() || state != login.state {
            return Err(AuthError::State);
        }
        let response = self
            .http
            .post(self.token_endpoint.clone())
            .basic_auth(
                &self.config.client_id,
                Some(self.config.client_secret.expose()),
            )
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", self.config.redirect_uri.as_str()),
                ("code_verifier", login.verifier.as_str()),
            ])
            .send()
            .await
            .map_err(issuer_error)?;
        if !response.status().is_success() {
            // The status only: Dex's body may echo the request.
            return Err(issuer_error(format!(
                "token endpoint answered {}",
                response.status()
            )));
        }
        let tokens: TokenResponse = response.json().await.map_err(issuer_error)?;
        match self
            .verifier
            .verify(tokens.id_token.clone(), Some(&login.nonce))
        {
            // The issuer rotated its key since the last refresh: read the
            // keys once more (the callback is rate limited) and verify again.
            Err(AuthError::UnknownKey) => {
                self.refresh_keys().await?;
                self.verifier.verify(tokens.id_token, Some(&login.nonce))
            }
            verified => verified,
        }
    }

    /// A session's token, verified again at every request.
    pub fn session(&self, token: String) -> Result<Viewer, AuthError> {
        self.verifier.verify(token, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 7636 appendix B.
    #[test]
    fn pkce_challenge_is_s256() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn only_https_or_loopback_http() {
        for ok in [
            "https://dex.weebo.poc",
            "http://127.0.0.1:5556",
            "http://localhost/x",
        ] {
            assert!(allowed_url(&Url::parse(ok).unwrap()), "{ok}");
        }
        for bad in ["http://dex.weebo.poc", "ftp://x", "http://10.0.0.1"] {
            assert!(!allowed_url(&Url::parse(bad).unwrap()), "{bad}");
        }
    }

    #[test]
    fn random_tokens_differ() {
        assert_ne!(random_token().unwrap(), random_token().unwrap());
    }
}
