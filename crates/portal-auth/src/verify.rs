//! Verification of a Dex ID token before any use (RFC 0007 §6.3): RS256
//! signature from the issuer's keys, `iss`, `exp`, `aud` containing the
//! apiserver's audience (`weebo-kube`) and **`azp` equal to the portal's
//! client** (threat T3, §6.P.12: a token issued to Che is refused).

use std::sync::RwLock;

use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;

use crate::{Secret, Viewer};

/// A token longer than this is refused before parsing (a cookie holds 4 KiB).
pub const MAX_TOKEN_BYTES: usize = 8192;
const LEEWAY_SECS: u64 = 30;

/// Why a token was refused. Carries no part of the token (T16).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AuthError {
    #[error("token too large")]
    TooLarge,
    #[error("token unreadable")]
    Malformed,
    #[error("no issuer key for this token")]
    UnknownKey,
    #[error("token signature, issuer, audience or expiry invalid")]
    Invalid,
    #[error("token issued to another client (azp)")]
    WrongClient,
    #[error("nonce mismatch")]
    Nonce,
    #[error("state mismatch")]
    State,
    #[error("issuer: {0}")]
    Issuer(String),
}

#[derive(Clone, Debug)]
pub struct VerifierConfig {
    pub issuer: String,
    /// The portal's own client: the token's `azp` must name it.
    pub client_id: String,
    /// The apiserver's audience: the token's `aud` must contain it.
    pub audience: String,
}

#[derive(Deserialize)]
struct Claims {
    /// Dex's subject: binds a Forgejo flow to the session that began it.
    sub: Option<String>,
    email: String,
    preferred_username: Option<String>,
    #[serde(default)]
    groups: Vec<String>,
    exp: i64,
    azp: Option<String>,
    nonce: Option<String>,
}

pub struct Verifier {
    config: VerifierConfig,
    keys: RwLock<JwkSet>,
}

impl Verifier {
    pub fn new(config: VerifierConfig, keys: JwkSet) -> Self {
        Self {
            config,
            keys: RwLock::new(keys),
        }
    }

    /// Swaps the issuer's keys (periodic refresh of the JWKS).
    pub fn set_keys(&self, keys: JwkSet) {
        match self.keys.write() {
            Ok(mut guard) => *guard = keys,
            Err(poisoned) => *poisoned.into_inner() = keys,
        }
    }

    /// Verifies `token`; `nonce` is checked at login, absent for a session.
    pub fn verify(&self, token: String, nonce: Option<&str>) -> Result<Viewer, AuthError> {
        if token.len() > MAX_TOKEN_BYTES {
            return Err(AuthError::TooLarge);
        }
        let header = jsonwebtoken::decode_header(&token).map_err(|_| AuthError::Malformed)?;
        if header.alg != Algorithm::RS256 {
            return Err(AuthError::Invalid);
        }
        let key = {
            let keys = match self.keys.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let jwk = match header.kid.as_deref() {
                Some(kid) => keys.find(kid),
                None => keys.keys.first(),
            }
            .ok_or(AuthError::UnknownKey)?;
            DecodingKey::from_jwk(jwk).map_err(|_| AuthError::UnknownKey)?
        };
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&self.config.issuer]);
        validation.set_audience(&[&self.config.audience]);
        validation.set_required_spec_claims(&["exp", "iss", "aud"]);
        validation.leeway = LEEWAY_SECS;
        let claims = jsonwebtoken::decode::<Claims>(&token, &key, &validation)
            .map_err(|_| AuthError::Invalid)?
            .claims;
        if claims.azp.as_deref() != Some(self.config.client_id.as_str()) {
            return Err(AuthError::WrongClient);
        }
        if let Some(expected) = nonce
            && claims.nonce.as_deref() != Some(expected)
        {
            return Err(AuthError::Nonce);
        }
        Ok(Viewer::new(
            claims.sub,
            claims.email,
            claims.preferred_username,
            claims.groups,
            claims.exp,
            Secret::new(token),
        ))
    }
}
