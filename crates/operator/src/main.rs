//! `catalog-operator` (RFC 0007 §6.2). Phase 1: the `argocd` source writes
//! the platform bricks, and every pass beats in `catalog-index`.
//! Usage: `catalog-operator [--config <file.toml>]` (default
//! `/etc/catalog-operator/config.toml`), `catalog-operator --version`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, bail};
use catalog_adapters_outbound::{ArgoApplications, FIELD_MANAGER, KubeCatalog};
use catalog_application::CatalogPass;
use catalog_domain::ArgocdSettings;
use kube::Client;
use serde::Deserialize;
use weebo_kit_runtime::{Health, Shutdown, telemetry};

const DEFAULT_CONFIG: &str = "/etc/catalog-operator/config.toml";

/// The operator's TOML (RFC 0007 §4.1), without secret. Unknown keys are
/// refused: a typo must not silently fall back to a default. `[[forges]]`
/// arrives with phase 2.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    catalog: CatalogConfig,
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
        Duration::from_secs(config.catalog.resync_seconds),
        health,
        shutdown,
    )
    .await;
    Ok(())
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
}
