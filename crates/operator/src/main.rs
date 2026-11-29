//! `catalog-operator` (RFC 0007 §6.2). Phase 1: the `argocd` source writes
//! the platform bricks, and every pass beats in `catalog-index`. Phase 2:
//! with `[[forges]]`, the declared projects, their rights, and the mirrors
//! of `[features.forgejo-cr]`.
//! Usage: `catalog-operator [--config <file.toml>]` (default
//! `/etc/catalog-operator/config.toml`), `catalog-operator --version`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, bail};
use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_adapters_outbound::{ArgoApplications, FIELD_MANAGER, KubeCatalog};
use catalog_application::CatalogPass;
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_domain::ArgocdSettings;
use catalog_domain::component::ForgeView;
use jiff::SignedDuration;
use kube::Client;
use serde::Deserialize;
use weebo_kit_runtime::{Health, Shutdown, telemetry};

const DEFAULT_CONFIG: &str = "/etc/catalog-operator/config.toml";

/// The operator's TOML (RFC 0007 §4.1), without secret. Unknown keys are
/// refused: a typo must not silently fall back to a default.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    catalog: CatalogConfig,
    #[serde(default)]
    forges: Vec<ForgeConfig>,
    #[serde(default)]
    features: Features,
    #[serde(default = "default_health")]
    health_listen: SocketAddr,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogConfig {
    #[serde(default = "default_resync")]
    resync_seconds: u64,
    public_namespace: String,
    unclaimed_namespace: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Features {
    argocd: Option<ArgocdFeature>,
    #[serde(rename = "forgejo-cr")]
    forgejo_cr: Option<ForgejoCrFeature>,
}

/// `[[forges]]` (RFC 0007 §4.1, §4.3). Phase 2 knows `kind = "forgejo"`
/// only; `github` and `gitlab` arrive with phase 3 and are refused until
/// then. No secret here: the token is a file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForgeConfig {
    id: String,
    kind: String,
    base_url: String,
    token_file: Option<String>,
    /// PEM roots for a forge behind the internal CA (git.weebo.poc).
    ca_file: Option<String>,
    allowed_owners: Vec<String>,
    #[serde(default = "default_poll")]
    poll_seconds: u64,
}

/// `[features.forgejo-cr]`: the `ForgejoRepository` mirrors, on forge `forge`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForgejoCrFeature {
    #[serde(default)]
    enabled: bool,
    forge: String,
}

fn default_poll() -> u64 {
    900
}

/// Closed at start (RFC 0007 §4.3): `allowed_owners` empty, `base_url` not
/// `https://`, two forges on one host, an unknown kind, a duplicate id.
fn check_forges(config: &Config) -> anyhow::Result<()> {
    let mut hosts = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    for f in &config.forges {
        if f.kind != "forgejo" {
            bail!(
                "forge {}: kind {:?} is not supported (phase 2: forgejo)",
                f.id,
                f.kind
            );
        }
        if f.allowed_owners.is_empty() || f.allowed_owners.iter().any(|o| o.trim().is_empty()) {
            bail!("forge {}: allowed_owners must be non-empty", f.id);
        }
        let host = f
            .base_url
            .strip_prefix("https://")
            .map(|r| r.split('/').next().unwrap_or_default().to_lowercase())
            .filter(|h| !h.is_empty())
            .with_context(|| format!("forge {}: base_url must be https://<host>", f.id))?;
        if !hosts.insert(host) {
            bail!("forge {}: another forge has the same host", f.id);
        }
        if !ids.insert(f.id.as_str()) {
            bail!("forge {}: duplicate id", f.id);
        }
        if !(60..=86_400).contains(&f.poll_seconds) {
            bail!("forge {}: poll_seconds must be within 60..=86400", f.id);
        }
    }
    if let Some(cr) = config.features.forgejo_cr.as_ref().filter(|c| c.enabled)
        && !ids.contains(cr.forge.as_str())
    {
        bail!(
            "features.forgejo-cr.forge {:?} is not a configured forge",
            cr.forge
        );
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ArgocdFeature {
    #[serde(default)]
    enabled: bool,
    namespace: String,
    url: String,
}

fn default_resync() -> u64 {
    600
}

fn default_health() -> SocketAddr {
    SocketAddr::from(([0, 0, 0, 0], 8081))
}

fn parse(text: &str) -> anyhow::Result<(Config, ArgocdSettings)> {
    let config: Config = toml::from_str(text).context("operator config")?;
    if !(30..=86_400).contains(&config.catalog.resync_seconds) {
        bail!("catalog.resync_seconds must be within 30..=86400");
    }
    // Phase 1 has a single source: without it there is nothing to do.
    let Some(argocd) = config.features.argocd.as_ref().filter(|a| a.enabled) else {
        bail!("[features.argocd] must be enabled (the only source of phase 1)");
    };
    if !argocd.url.starts_with("https://") {
        bail!("features.argocd.url must be https://");
    }
    let settings = ArgocdSettings {
        namespace: argocd.namespace.clone(),
        url: argocd.url.clone(),
    };
    check_forges(&config)?;
    Ok((config, settings))
}

fn main() -> anyhow::Result<()> {
    weebo_kit_runtime::runtime::build()?.block_on(operator())
}

async fn operator() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config_path = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--version"] => {
            println!("{FIELD_MANAGER} {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        ["--config", path] => (*path).to_owned(),
        [] => DEFAULT_CONFIG.to_owned(),
        _ => bail!("usage: catalog-operator [--config <file.toml>] | --version"),
    };
    let telemetry = telemetry::init(FIELD_MANAGER)?;
    let result = run(&config_path, &telemetry).await;
    if let Err(err) = &result {
        tracing::error!(error = %err, "operator failed");
    }
    telemetry.shutdown();
    result
}

async fn run(config_path: &str, telemetry: &telemetry::Telemetry) -> anyhow::Result<()> {
    let text =
        std::fs::read_to_string(config_path).with_context(|| format!("reading {config_path}"))?;
    let (config, settings) = parse(&text)?;
    telemetry.serve_metrics().await?;

    // The operator's own account (in-cluster), never a user's.
    let client = Client::try_default().await?;
    let shutdown = Shutdown::on_termination()?;
    let health = Arc::new(Health::default());

    let listener = tokio::net::TcpListener::bind(config.health_listen).await?;
    let probes = axum::Router::new().merge(weebo_kit_runtime::health::routes(health.clone()));
    let stop = shutdown.wait();
    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, probes)
            .with_graceful_shutdown(stop)
            .await
        {
            tracing::error!(error = %err, "health server stopped");
        }
    });

    let components = components(&config, &client)?;
    let pass = CatalogPass::new(
        ArgoApplications::new(client.clone(), &settings.namespace),
        KubeCatalog::new(
            client,
            config.catalog.public_namespace,
            config.catalog.unclaimed_namespace,
        ),
        settings,
        config.catalog.resync_seconds,
    );
    tracing::info!(
        resync = config.catalog.resync_seconds,
        "catalog operator started"
    );
    catalog_adapters_inbound::run(
        pass,
        components,
        Duration::from_secs(config.catalog.resync_seconds),
        health,
        shutdown,
    )
    .await;
    Ok(())
}

type Components = ComponentPass<KubeComponents, ForgejoForge, ForgejoMirrors>;

/// The projects pass, when forges are configured. A token or CA file that
/// cannot be read stops the start: never fall back to anonymous silently.
fn components(config: &Config, client: &Client) -> anyhow::Result<Option<Components>> {
    if config.forges.is_empty() {
        return Ok(None);
    }
    let mut entries = Vec::new();
    for f in &config.forges {
        let token = match &f.token_file {
            Some(path) => Some(ForgeToken::new(
                std::fs::read_to_string(path)
                    .with_context(|| format!("forge {}: token_file", f.id))?,
            )),
            None => None,
        };
        let ca = match &f.ca_file {
            Some(path) => {
                Some(std::fs::read(path).with_context(|| format!("forge {}: ca_file", f.id))?)
            }
            None => None,
        };
        let client = ForgejoForge::new(&f.base_url, token, ca.as_deref())?;
        let poll = SignedDuration::from_secs(i64::try_from(f.poll_seconds)?);
        let view = ForgeView {
            id: f.id.clone(),
            allowed_owners: f.allowed_owners.clone(),
        };
        entries.push(ForgeEntry::new(view, client, poll));
    }
    let mirrors = config
        .features
        .forgejo_cr
        .as_ref()
        .filter(|c| c.enabled)
        .map(|c| Mirrors {
            source: ForgejoMirrors::new(client.clone()),
            forge: c.forge.clone(),
        });
    Ok(Some(ComponentPass::new(
        KubeComponents::new(client.clone(), config.catalog.unclaimed_namespace.clone()),
        entries,
        mirrors,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"
[catalog]
resync_seconds = 600
public_namespace = "catalog-public"
unclaimed_namespace = "catalog-unclaimed"

[features.argocd]
enabled = true
namespace = "argocd"
url = "https://argo.weebo.poc"
"#;

    #[test]
    fn the_documented_config_parses() {
        let (config, settings) = parse(OK).unwrap();
        assert_eq!(config.catalog.resync_seconds, 600);
        assert_eq!(settings.namespace, "argocd");
    }

    #[test]
    fn closed_on_typos_missing_source_and_non_https() {
        assert!(parse(&OK.replace("resync_seconds", "resync_secs")).is_err());
        assert!(parse(&OK.replace("enabled = true", "enabled = false")).is_err());
        assert!(parse(&OK.replace("https://argo", "http://argo")).is_err());
        assert!(parse(&OK.replace("= 600", "= 1")).is_err());
    }

    const FORGE: &str = r#"
[[forges]]
id = "forgejo"
kind = "forgejo"
base_url = "https://git.weebo.poc"
token_file = "/run/secrets/forges/forgejo"
allowed_owners = ["batleforc-org"]
poll_seconds = 900

[features.forgejo-cr]
enabled = true
forge = "forgejo"
"#;

    #[test]
    fn a_forge_config_parses() {
        let (config, _) = parse(&format!("{OK}{FORGE}")).unwrap();
        assert_eq!(config.forges[0].allowed_owners, ["batleforc-org"]);
    }

    /// RFC 0007 §4.3: refused at start.
    #[test]
    fn forges_are_closed_at_start() {
        let both = format!("{OK}{FORGE}");
        for (from, to) in [
            (
                r#"allowed_owners = ["batleforc-org"]"#,
                "allowed_owners = []",
            ),
            ("https://git.weebo.poc", "http://git.weebo.poc"),
            (r#"kind = "forgejo""#, r#"kind = "github""#),
            (r#"forge = "forgejo""#, r#"forge = "ghost""#),
            ("poll_seconds = 900", "poll_seconds = 1"),
            ("token_file", "token_fil"),
        ] {
            assert!(parse(&both.replace(from, to)).is_err(), "{to}");
        }
        let twice = FORGE.replace(
            "[features.forgejo-cr]\nenabled = true\nforge = \"forgejo\"\n",
            "",
        );
        let second = twice.replace(r#"id = "forgejo""#, r#"id = "other""#);
        assert!(
            parse(&format!("{OK}{twice}{second}")).is_err(),
            "same host twice"
        );
    }
}
