//! Portal login (Dex, OIDC authorization code + PKCE) and the verification
//! of the session's token (RFC 0007 §6.3). The session **is** the user's
//! Dex token: the portal never holds another identity.

mod oidc;
mod secret;
mod verify;

pub use oidc::{LoginState, Oidc, OidcConfig};
pub use secret::Secret;
pub use verify::{AuthError, Verifier, VerifierConfig};

/// The signed-in user, as the verified token says. Only `Viewer` carries a
/// token, and only it can make a Kubernetes client (portal-http).
pub struct Viewer {
    pub email: String,
    /// `preferred_username`, the claim Che names workspace namespaces by
    /// (RFC 0009 §4.1); absent when Dex did not send it.
    pub username: Option<String>,
    pub groups: Vec<String>,
    /// `exp` of the token, Unix seconds: the session ends with it.
    pub expires_at: i64,
    token: Secret,
}

impl Viewer {
    pub(crate) fn new(
        email: String,
        username: Option<String>,
        groups: Vec<String>,
        expires_at: i64,
        token: Secret,
    ) -> Self {
        Self {
            email,
            username,
            groups,
            expires_at,
            token,
        }
    }

    /// The bearer token for the apiserver. Not `Debug`, not `Display`.
    pub fn token(&self) -> &Secret {
        &self.token
    }
}
