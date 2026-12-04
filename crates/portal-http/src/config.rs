//! The portal's TOML (RFC 0007 §4.1, §4.3). Secrets are files. Refused at
//! start: an incomplete `[auth]`, a session key under 64 bytes, a non-https
//! public URL or issuer, an unknown key.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use catalog_domain::paths::{PathSpec, check_paths};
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
    /// RFC 0020: `[plugins.<id>] enabled`, checked against the registry
    /// by `routes::panels::enabled_plugins` at start.
    #[serde(default)]
    pub plugins: BTreeMap<String, crate::routes::panels::PluginOn>,
}

/// RFC 0009 §4.1: every feature is off by default.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Features {
    pub dashboard: Option<DashboardConfig>,
    pub daily: Option<DailyConfig>,
    pub self_service: Option<SelfServiceConfig>,
}

/// `[features.self_service]` (RFC 0010 §4.1): where the file is created
/// and, phase 2, whether the portal opens the pull request under the
/// person's Forgejo identity. The offers are the operator's
/// `SelfServiceOffer`s, read with the viewer's token. The OAuth2 client's
/// credentials are files, which may be missing (§4.1): only the button is
/// then disabled.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelfServiceConfig {
    #[serde(default)]
    pub enabled: bool,
    /// `https://<host>`, no path: the link leads there only.
    pub forge_url: String,
    /// `{team}/platform`, like `declarationRepo` of weebo-si's catalog-teams.
    #[serde(default = "default_team_repo")]
    pub team_repo: String,
    #[serde(default = "default_branch")]
    pub branch: String,
    /// Phase 2; false: no Forgejo OAuth2 flow at all.
    #[serde(default)]
    pub open_pull_requests: bool,
    /// Required with `open_pull_requests`; the file itself may be missing.
    pub oauth_client_id_file: Option<PathBuf>,
    pub oauth_client_secret_file: Option<PathBuf>,
    /// RFC 0012 §4.1: lists of offers filled by one form. Empty: none.
    #[serde(default)]
    pub paths: Vec<PathSpec>,
}

fn default_team_repo() -> String {
    "{team}/platform".into()
}

fn default_branch() -> String {
    "main".into()
}

/// `[A-Za-z0-9][A-Za-z0-9_.-]*` up to 100, no `..`: an owner or a repository.
fn repo_part(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// RFC 0010 §4.3, refused at start: a forge URL that is not
/// `https://<host>` alone, a team repository that is not `<owner>/<repo>`
/// with `{team}`, a branch with odd characters.
fn check_self_service(s: &SelfServiceConfig) -> Result<(), ConfigError> {
    let host = s.forge_url.strip_prefix("https://").unwrap_or_default();
    if host.is_empty() || host.contains(['/', '?', '#', '@', '{', ' ']) {
        return Err(ConfigError::Invalid(
            "features.self_service.forge_url must be https://<host>, nothing after",
        ));
    }
    let repo = s.team_repo.replace("{team}", "team");
    let repo_ok = s.team_repo.contains("{team}")
        && repo
            .split_once('/')
            .is_some_and(|(o, r)| repo_part(o) && repo_part(r));
    if !repo_ok {
        return Err(ConfigError::Invalid(
            "features.self_service.team_repo must be <owner>/<repo> with {team}",
        ));
    }
    let branch_ok = (1..=255).contains(&s.branch.len())
        && !s.branch.contains("..")
        && s.branch
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    if !branch_ok {
        return Err(ConfigError::Invalid(
            "features.self_service.branch is not a branch name",
        ));
    }
    // §4.3: the two paths configured (forge_url is https:// already).
    if s.open_pull_requests
        && (s.oauth_client_id_file.is_none() || s.oauth_client_secret_file.is_none())
    {
        return Err(ConfigError::Invalid(
            "features.self_service.open_pull_requests needs oauth_client_id_file and oauth_client_secret_file",
        ));
    }
    // RFC 0012 §4.3.
    check_paths(&s.paths).map_err(ConfigError::Paths)
}

/// `[features.daily]`: the message and memes of the day, checked by [`parse`].
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyConfig {
    /// 280 characters at most.
    pub message: Option<String>,
    /// Who wrote the message, 64 characters at most.
    pub message_by: Option<String>,
    /// Where the images are read; required once `memes` is not empty.
    pub memes_dir: Option<PathBuf>,
    #[serde(default)]
    pub memes: Vec<MemeConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemeConfig {
    /// A bare file name in `memes_dir`, served at `/daily/memes/<file>`.
    pub file: String,
    /// The image's text alternative, required (200 characters at most).
    pub alt: String,
    /// Who posted it.
    pub by: Option<String>,
}

/// `^[A-Za-z0-9._-]{1,64}\.(png|jpg|jpeg|webp)$`, not starting with `.`.
fn meme_file_ok(file: &str) -> bool {
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return false;
    };
    !file.starts_with('.')
        && matches!(ext, "png" | "jpg" | "jpeg" | "webp")
        && (1..=64).contains(&stem.len())
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn check_daily(d: &DailyConfig) -> Result<(), ConfigError> {
    if d.message.as_ref().is_some_and(|m| m.chars().count() > 280) {
        return Err(ConfigError::Invalid(
            "features.daily.message is longer than 280 characters",
        ));
    }
    if d.message_by
        .as_ref()
        .is_some_and(|m| m.chars().count() > 64)
    {
        return Err(ConfigError::Invalid(
            "features.daily.message_by is longer than 64 characters",
        ));
    }
    if !d.memes.is_empty() && d.memes_dir.is_none() {
        return Err(ConfigError::Invalid(
            "features.daily.memes needs features.daily.memes_dir",
        ));
    }
    for m in &d.memes {
        if !meme_file_ok(&m.file) {
            return Err(ConfigError::Invalid(
                "features.daily.memes.file must match ^[A-Za-z0-9._-]{1,64}\\.(png|jpg|jpeg|webp)$ and not start with a dot",
            ));
        }
        if m.alt.trim().is_empty() || m.alt.chars().count() > 200 {
            return Err(ConfigError::Invalid(
                "features.daily.memes.alt must hold 1 to 200 characters",
            ));
        }
    }
    Ok(())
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
    /// RFC 0016 §4.1: the brick that hosts the workspaces (its `Resource`'s
    /// name); absent, no « hébergé par » link.
    #[serde(default)]
    pub host_brick: Option<String>,
    /// The brick of the package mirror, linked when the hardening mounted
    /// its configuration in the workspace namespace; absent, no link.
    #[serde(default)]
    pub mirror_brick: Option<String>,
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
    #[error("portal config: features.self_service.paths: {0}")]
    Paths(String),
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
        // RFC 0016 §4.3: a brick's name, or nothing.
        for (key, v) in [
            ("host_brick", &d.host_brick),
            ("mirror_brick", &d.mirror_brick),
        ] {
            if v.as_deref()
                .is_some_and(|b| !catalog_domain::self_service::dns_label(b))
            {
                return Err(ConfigError::Invalid(if key == "host_brick" {
                    "features.dashboard.host_brick must be a brick's name"
                } else {
                    "features.dashboard.mirror_brick must be a brick's name"
                }));
            }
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
    if let Some(d) = &config.features.daily {
        check_daily(d)?;
    }
    if let Some(s) = &config.features.self_service {
        check_self_service(s)?;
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
            // RFC 0016 §4.3: a brick's name, or nothing.
            (
                "log_tail_lines = 200",
                "log_tail_lines = 200\nhost_brick = \"Che!\"",
            ),
            (
                "log_tail_lines = 200",
                "log_tail_lines = 200\nmirror_brick = \"../batlehub\"",
            ),
        ] {
            assert!(parse(&OK.replace(from, to)).is_err(), "{to}");
        }
        let ok = OK.replace(
            "log_tail_lines = 200",
            "log_tail_lines = 200\nhost_brick = \"che\"\nmirror_brick = \"batlehub\"",
        );
        let d = parse(&ok).unwrap().features.dashboard.unwrap();
        assert_eq!(
            (d.host_brick.as_deref(), d.mirror_brick.as_deref()),
            (Some("che"), Some("batlehub"))
        );
    }

    const DAILY: &str = r#"
[features.daily]
message = "Bonjour"
message_by = "Max"
memes_dir = "/run/daily-memes"

[[features.daily.memes]]
file = "chat-1.png"
alt = "Un chat"
by = "team weebo"
"#;

    #[test]
    fn daily_is_off_without_its_section_and_parses_when_on() {
        assert!(parse(OK).unwrap().features.daily.is_none());
        let on = parse(&format!("{OK}{DAILY}"))
            .unwrap()
            .features
            .daily
            .unwrap();
        assert_eq!(on.memes.len(), 1);
        for ok in ["a.jpeg", "x.y_z-1.webp", &format!("{}.png", "a".repeat(64))] {
            assert!(meme_file_ok(ok), "{ok}");
        }
    }

    #[test]
    fn daily_refuses_bad_files_alts_and_long_messages() {
        let long = "é".repeat(281);
        for (from, to) in [
            ("chat-1.png", "../chat.png"),
            ("chat-1.png", "a/b.png"),
            ("chat-1.png", "..png"),
            ("chat-1.png", ".chat.png"),
            ("chat-1.png", "chat.svg"),
            // No animation: no pause control (RGAA 13.8).
            ("chat-1.png", "chat.gif"),
            ("chat-1.png", "chat.PNG"),
            ("chat-1.png", "chat"),
            ("chat-1.png", ".png"),
            ("chat-1.png", "a b.png"),
            ("alt = \"Un chat\"", "alt = \" \""),
            ("alt = \"Un chat\"", "alt = \"\""),
            ("Bonjour", long.as_str()),
            ("\"Max\"", &format!("\"{}\"", "m".repeat(65))),
            ("memes_dir = \"/run/daily-memes\"", ""),
        ] {
            let text = format!("{OK}{}", DAILY.replace(from, to));
            assert!(parse(&text).is_err(), "{to}");
        }
        let long_stem = format!("{}.png", "a".repeat(65));
        assert!(!meme_file_ok(&long_stem));
        let long_alt = DAILY.replace("Un chat", &"a".repeat(201));
        assert!(parse(&format!("{OK}{long_alt}")).is_err());
    }

    const SELF_SERVICE: &str = r#"
[features.self_service]
enabled = true
forge_url = "https://git.weebo.poc"
team_repo = "{team}/platform"
branch = "main"
"#;

    /// RFC 0010 §4.1, §4.3: off without its section; each refusal.
    #[test]
    fn self_service_parses_and_refuses_what_section_4_3_lists() {
        assert!(parse(OK).unwrap().features.self_service.is_none());
        let on = parse(&format!("{OK}{SELF_SERVICE}")).unwrap();
        assert_eq!(
            on.features.self_service.unwrap().team_repo,
            "{team}/platform"
        );
        for (from, to) in [
            ("https://git.weebo.poc", "http://git.weebo.poc"),
            ("https://git.weebo.poc", "https://git.weebo.poc/x"),
            ("https://git.weebo.poc", "https://u@git.weebo.poc"),
            ("https://git.weebo.poc", "https://"),
            ("{team}/platform", "weebo/platform"),
            ("{team}/platform", "{team}/../x"),
            ("{team}/platform", "{team}"),
            ("branch = \"main\"", "branch = \"a b\""),
            // Phase 2 without the two file paths.
            ("branch = \"main\"", "open_pull_requests = true"),
            (
                "branch = \"main\"",
                "open_pull_requests = true\noauth_client_id_file = \"/run/a\"",
            ),
            ("enabled = true", "enable = true"),
        ] {
            let text = format!("{OK}{}", SELF_SERVICE.replace(from, to));
            assert!(parse(&text).is_err(), "{to}");
        }
        assert!(
            !parse(&format!("{OK}{SELF_SERVICE}"))
                .unwrap()
                .features
                .self_service
                .unwrap()
                .open_pull_requests
        );
        let phase2 = format!(
            "{OK}{SELF_SERVICE}open_pull_requests = true\n\
             oauth_client_id_file = \"/run/secrets/forgejo-oauth/FORGEJO_CLIENT_ID\"\n\
             oauth_client_secret_file = \"/run/secrets/forgejo-oauth/FORGEJO_CLIENT_SECRET\"\n"
        );
        assert!(
            parse(&phase2)
                .unwrap()
                .features
                .self_service
                .unwrap()
                .open_pull_requests
        );
    }

    /// RFC 0012 §4.1, §4.3: none by default; a path parses; T2 and T5 are
    /// refused at start.
    #[test]
    fn paths_parse_and_a_broken_one_stops_the_start() {
        let path = r#"
[[features.self_service.paths]]
id = "nouveau-projet"
title = "Nouveau projet"
fields = [{ id = "name", label = "Nom", type = "dns-label", required = true }]
links = [{ label = "Ouvrir dans Che", url = "https://cde.dev.weebo.poc/#https://git.weebo.poc/{team}/{name}" }]
[[features.self_service.paths.steps]]
offer = "component"
values = { "metadata.name" = "{name}" }
"#;
        let off = parse(&format!("{OK}{SELF_SERVICE}")).unwrap();
        assert!(off.features.self_service.unwrap().paths.is_empty());
        let on = parse(&format!("{OK}{SELF_SERVICE}{path}")).unwrap();
        assert_eq!(on.features.self_service.unwrap().paths[0].steps.len(), 1);
        for (from, to) in [
            ("type = \"dns-label\"", "type = \"text\""),
            ("https://cde.dev.weebo.poc/", "http://cde.dev.weebo.poc/"),
            ("https://cde.dev.weebo.poc/", "https://{name}.weebo.poc/"),
            ("\"{name}\" }", "\"{nope}\" }"),
            ("offer = \"component\"", "ofer = \"component\""),
        ] {
            let text = format!("{OK}{SELF_SERVICE}{}", path.replace(from, to));
            assert!(parse(&text).is_err(), "{to}");
        }
    }
}
