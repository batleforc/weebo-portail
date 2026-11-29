//! The portal's TOML (RFC 0007 §4.1, §4.3). Secrets are files. Refused at
//! start: an incomplete `[auth]`, a session key under 64 bytes, a non-https
//! public URL or issuer, an unknown key.

use std::net::SocketAddr;
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub server: Server,
    pub auth: Auth,
    pub kube: Kube,
    pub catalog: Catalog,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    pub listen: SocketAddr,
    pub health_listen: SocketAddr,
    pub public_url: String,
    /// The built UI (`ui/dist`); absent: API only.
    pub static_dir: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Auth {
    pub issuer: String,
    pub client_id: String,
    pub client_secret_file: PathBuf,
    pub kube_audience: String,
    pub session_key_file: PathBuf,
    pub ca_file: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kube {
    pub api_url: String,
    pub ca_file: PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub public_namespace: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("portal config: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("portal config: {0}")]
    Invalid(&'static str),
}

pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let config: Config = toml::from_str(text)?;
    if !config.server.public_url.starts_with("https://") {
        return Err(ConfigError::Invalid("server.public_url must be https://"));
    }
    for (value, what) in [
        (&config.auth.issuer, "auth.issuer is empty"),
        (&config.auth.client_id, "auth.client_id is empty"),
        (&config.auth.kube_audience, "auth.kube_audience is empty"),
        (
            &config.catalog.public_namespace,
            "catalog.public_namespace is empty",
        ),
    ] {
        if value.trim().is_empty() {
            return Err(ConfigError::Invalid(what));
        }
    }
    if !config.auth.issuer.starts_with("https://") {
        return Err(ConfigError::Invalid("auth.issuer must be https://"));
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const OK: &str = r#"
[server]
listen = "0.0.0.0:8080"
health_listen = "0.0.0.0:8081"
public_url = "https://portal.weebo.poc"
static_dir = "/app/ui/dist"

[auth]
issuer = "https://dex.weebo.poc"
client_id = "portal"
client_secret_file = "/run/secrets/oidc/client_secret"
kube_audience = "weebo-kube"
session_key_file = "/run/secrets/session/key"

[kube]
api_url = "https://kubernetes.default.svc"
ca_file = "/run/kube/ca.crt"

[catalog]
public_namespace = "catalog-public"
"#;

    #[test]
    fn the_chart_config_parses() {
        assert_eq!(parse(OK).unwrap().auth.client_id, "portal");
    }

    #[test]
    fn closed_on_missing_auth_typos_and_plain_http() {
        assert!(parse(&OK.replace("client_id = \"portal\"", "")).is_err());
        assert!(
            parse(&OK.replace("kube_audience = \"weebo-kube\"", "kube_audience = \" \"")).is_err()
        );
        assert!(parse(&OK.replace("issuer =", "isuer =")).is_err());
        assert!(parse(&OK.replace("https://dex", "http://dex")).is_err());
        assert!(parse(&OK.replace("https://portal", "http://portal")).is_err());
    }
}
