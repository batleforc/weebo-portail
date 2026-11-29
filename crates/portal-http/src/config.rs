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
    #[serde(default)]
    pub features: Features,
}

/// RFC 0009 §4.1: every feature is off by default.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Features {
    pub dashboard: Option<DashboardConfig>,
}

/// `[features.dashboard]` (RFC 0009 §4.1), checked by [`parse`] (§4.3).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardConfig {
    #[serde(default)]
    pub enabled: bool,
    /// `{username}` is the token's `preferred_username`.
    pub workspace_namespace: String,
    pub che_url: String,
    /// A friendly duration, `30d`.
    pub dormant_after: String,
    /// Read by `workspace-volume` (RFC 0009 phase 3).
    pub volume_watch: f64,
    /// Read by « Vérifier le clone » (RFC 0009 phase 4).
    pub log_tail_lines: u32,
}

impl DashboardConfig {
    /// `dormant_after` as a duration, days of 24 hours.
    pub fn dormant_after(&self) -> Result<jiff::SignedDuration, ConfigError> {
        self.dormant_after
            .parse::<jiff::Span>()
            .and_then(|s| s.to_duration(jiff::SpanRelativeTo::days_are_24_hours()))
            .ok()
            .filter(|d| d.is_positive())
            .ok_or(ConfigError::Invalid(
                "features.dashboard.dormant_after is not a positive duration",
            ))
    }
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
    /// RFC 0008 phase 2: show endoflife.date's data (each technology's
    /// support, `runtime-eol`). Off by default: its licence is to confirm
    /// before display (RFC 0008 §15).
    #[serde(default)]
    pub show_eol: bool,
    /// RFC 0008 §4.2: where the Build of a global brick is read.
    #[serde(default = "default_platform_namespace")]
    pub platform_namespace: String,
}

fn default_platform_namespace() -> String {
    "catalog-platform".into()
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
    if let Some(d) = &config.features.dashboard {
        // RFC 0009 §4.3: refused at start.
        if !d.workspace_namespace.contains("{username}") {
            return Err(ConfigError::Invalid(
                "features.dashboard.workspace_namespace must contain {username}",
            ));
        }
        let host = d.che_url.strip_prefix("https://").unwrap_or_default();
        if host.is_empty() || host.contains(['?', '#', '@']) {
            return Err(ConfigError::Invalid(
                "features.dashboard.che_url must be an https:// URL",
            ));
        }
        if !(1..=1000).contains(&d.log_tail_lines) {
            return Err(ConfigError::Invalid(
                "features.dashboard.log_tail_lines must be within 1..=1000",
            ));
        }
        if !(d.volume_watch > 0.0 && d.volume_watch <= 1.0) {
            return Err(ConfigError::Invalid(
                "features.dashboard.volume_watch must be within (0, 1]",
            ));
        }
        d.dormant_after()?;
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

[features.dashboard]
enabled = true
workspace_namespace = "dev-ws-{username}"
che_url = "https://cde.dev.weebo.poc"
dormant_after = "30d"
volume_watch = 0.85
log_tail_lines = 200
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

    #[test]
    fn the_dashboard_is_off_without_its_section() {
        let cut = OK.split("[features.dashboard]").next().unwrap();
        assert!(parse(cut).unwrap().features.dashboard.is_none());
        let on = parse(OK).unwrap().features.dashboard.unwrap();
        assert!(on.enabled);
        assert_eq!(
            on.dormant_after().unwrap(),
            jiff::SignedDuration::from_hours(720)
        );
    }

    /// RFC 0009 §4.3, each refusal.
    #[test]
    fn the_dashboard_refuses_what_section_4_3_lists() {
        for (from, to) in [
            ("dev-ws-{username}", "dev-ws-shared"),
            ("https://cde.dev.weebo.poc", "http://cde.dev.weebo.poc"),
            ("https://cde.dev.weebo.poc", "https://"),
            (
                "https://cde.dev.weebo.poc",
                "https://evil@cde.dev.weebo.poc",
            ),
            ("log_tail_lines = 200", "log_tail_lines = 0"),
            ("log_tail_lines = 200", "log_tail_lines = 1001"),
            ("volume_watch = 0.85", "volume_watch = 1.5"),
            ("dormant_after = \"30d\"", "dormant_after = \"soon\""),
            ("dormant_after = \"30d\"", "dormant_after = \"0d\""),
            ("enabled = true", "enable = true"),
        ] {
            assert!(parse(&OK.replace(from, to)).is_err(), "{to}");
        }
    }
}
