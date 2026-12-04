//! `catalog-operator` (RFC 0007 §6.2). Phase 1: the `argocd` source writes
//! the platform bricks, and every pass beats in `catalog-index`. Phase 2:
//! with `[[forges]]`, the declared projects, their rights, and the mirrors
//! of `[features.forgejo-cr]`. Phase 3: the `github` (GitHub App) and
//! `gitlab` forges, and the public copies. RFC 0008 phase 2: with
//! `[features.technologies]`, the technologies of the projects and their
//! end of life. RFC 0008 phase 3: with `[features.build]`, the statuses of
//! the head commits in `CatalogBuild`s, and the Build rights of `tabs`.
//! RFC 0009 phase 3: with `[features.workspace_usage]`, one
//! `WorkspaceUsage` per workspace namespace (Longhorn volumes, quotas).
//! RFC 0007 phase 4: with `[features.angos]`, `[features.batlehub]`,
//! `[features.authentik]`, their CRs as facets of the projects they name.
//! RFC 0008 phase 4: with `[features.interfaces]`, the `kind: API` of the
//! descriptors and the hosts of the `IngressRoute`s; phase 5: with
//! `[features.operations]`, one `CatalogOperations` per project (a link).
//! RFC 0010 phase 1: with `[features.self_service]`, one `SelfServiceOffer`
//! per configured offer (open or closed per team, the CRD's schema); with
//! `[features.checks] branch_protection`, the `branch-protection` check.
//! Usage: `catalog-operator [--config <file.toml>]` (default
//! `/etc/catalog-operator/config.toml`), `catalog-operator --version`.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, bail};
use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::eol::EndOfLife;
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_adapters_outbound::github::{AppKey, GithubForge, api_url};
use catalog_adapters_outbound::gitlab::GitlabForge;
use catalog_adapters_outbound::objects::KubeObjects;
use catalog_adapters_outbound::routes::KubeRoutes;
use catalog_adapters_outbound::self_service::KubeOffers;
use catalog_adapters_outbound::usage::KubeUsage;
use catalog_adapters_outbound::{AnyForge, ArgoApplications, FIELD_MANAGER, KubeCatalog};
use catalog_api::{SelfServiceOfferSpec, Source};
use catalog_application::CatalogPass;
use catalog_application::components::{
    BuildSettings, ComponentPass, ForgeEntry, Mirrors, OperationsSettings,
};
use catalog_application::self_service::{OffersPass, TeamRepos};
use catalog_application::technologies::{EolSettings, OpenEolSource, Technologies};
use catalog_application::usage::UsagePass;
use catalog_domain::ArgocdSettings;
use catalog_domain::component::ForgeView;
use catalog_domain::deploy::ForgeKind;
use jiff::SignedDuration;
use kube::Client;
use serde::Deserialize;
use weebo_kit_runtime::{Health, Shutdown, telemetry};

mod alerts;
mod webhook;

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
    /// RFC 0020 §6.8: `[plugins.<id>]`, checked by the registry.
    #[serde(default)]
    plugins: toml::Table,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogConfig {
    #[serde(default = "default_resync")]
    resync_seconds: u64,
    public_namespace: String,
    unclaimed_namespace: String,
    /// RFC 0008 §4.1: where the Build of a global brick is written, and
    /// the `AppProject`s whose global bricks have one (empty: none).
    #[serde(default = "default_platform_namespace")]
    platform_namespace: String,
    #[serde(default)]
    platform_app_projects: Vec<String>,
}

fn default_platform_namespace() -> String {
    "catalog-platform".into()
}

/// `[features.build]` (RFC 0008 §4.1).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildFeature {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "default_lint_contexts")]
    lint_contexts: Vec<String>,
}

fn default_lint_contexts() -> Vec<String> {
    ["lint", "clippy", "eslint", "fmt"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

/// Closed at start (RFC 0008 §4.3): `build` without a forge, or with no
/// lint word (the `lint` check would silently recognise nothing).
fn build_settings(config: &Config) -> anyhow::Result<Option<BuildSettings>> {
    let Some(b) = config.features.build.as_ref().filter(|b| b.enabled) else {
        return Ok(None);
    };
    if config.forges.is_empty() {
        bail!("features.build needs a forge to read");
    }
    if b.lint_contexts.is_empty() || b.lint_contexts.iter().any(|w| w.trim().is_empty()) {
        bail!("features.build.lint_contexts must hold at least one non-empty word");
    }
    Ok(Some(BuildSettings {
        lint_contexts: b.lint_contexts.clone(),
        public_namespace: config.catalog.public_namespace.clone(),
        unclaimed_namespace: config.catalog.unclaimed_namespace.clone(),
        platform_namespace: config.catalog.platform_namespace.clone(),
        platform_projects: config.catalog.platform_app_projects.clone(),
    }))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Features {
    argocd: Option<ArgocdFeature>,
    #[serde(rename = "forgejo-cr")]
    forgejo_cr: Option<ForgejoCrFeature>,
    technologies: Option<TechnologiesFeature>,
    build: Option<BuildFeature>,
    workspace_usage: Option<WorkspaceUsageFeature>,
    angos: Option<SourceFeature>,
    batlehub: Option<SourceFeature>,
    authentik: Option<SourceFeature>,
    interfaces: Option<SourceFeature>,
    operations: Option<OperationsFeature>,
    checks: Option<ChecksFeature>,
    self_service: Option<SelfServiceFeature>,
    alerts: Option<alerts::AlertsFeature>,
}

/// `[features.checks]` (RFC 0010 §4.2, decision 19), deprecated: read as
/// `[plugins.branch-protection]` and `[plugins.runbook]` (RFC 0020 §13).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChecksFeature {
    #[serde(default)]
    branch_protection: bool,
    /// RFC 0018 §4.2: `runbook`, « à surveiller » at most.
    #[serde(default)]
    runbook: bool,
}

/// `[features.self_service]` (RFC 0010 §4.1): the offers, their only source,
/// and where the team repositories are, read with the read client of forge
/// `forge` (one of `[[forges]]`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SelfServiceFeature {
    #[serde(default)]
    enabled: bool,
    forge: String,
    #[serde(default = "default_team_repo")]
    team_repo: String,
    #[serde(default = "default_branch")]
    branch: String,
    #[serde(default)]
    offers: Vec<SelfServiceOfferSpec>,
}

fn default_team_repo() -> String {
    "{team}/platform".into()
}

fn default_branch() -> String {
    "main".into()
}

/// Closed at start: a forge that is not configured, a `team_repo` without
/// `{team}` or that is no `owner/repo`, a branch name with odd characters.
/// An offer that breaks RFC 0010 §4.3 is not fatal: it is published
/// `Ready=False` (`InvalidOffer`) and logged by the pass.
fn self_service(config: &Config) -> anyhow::Result<Option<&SelfServiceFeature>> {
    let Some(s) = config.features.self_service.as_ref().filter(|s| s.enabled) else {
        return Ok(None);
    };
    if !config.forges.iter().any(|f| f.id == s.forge) {
        bail!(
            "features.self_service.forge {:?} is not a configured forge",
            s.forge
        );
    }
    let repo_ok = s.team_repo.contains("{team}")
        && catalog_domain::slug::Slug::parse(&s.team_repo.replace("{team}", "team")).is_ok();
    if !repo_ok {
        bail!("features.self_service.team_repo must be <owner>/<repo> with {{team}}");
    }
    let branch_ok = (1..=255).contains(&s.branch.len())
        && !s.branch.contains("..")
        && s.branch
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    if !branch_ok {
        bail!("features.self_service.branch is not a branch name");
    }
    Ok(Some(s))
}

/// `[features.operations]` (RFC 0008 §4.1, RFC 0018 §4.1): the links of
/// the Exploitation tab, built and never called.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OperationsFeature {
    #[serde(default)]
    enabled: bool,
    /// Deprecated (RFC 0018 decision 5): read in 0.8.x as the first link,
    /// « Supervision ».
    #[serde(default)]
    dashboard_url: Option<String>,
    #[serde(default)]
    links: Vec<LinkFeature>,
    /// RFC 0017 §4.1: what changed, from `CHANGELOG.md` or the release;
    /// on by default.
    #[serde(default = "on")]
    changelog: bool,
}

const fn on() -> bool {
    true
}

/// `[[features.operations.links]]` (RFC 0018 §4.1).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkFeature {
    title: String,
    url: String,
}

/// One template (RFC 0018 §4.3): a fixed `https://` host, known
/// variables only, 1 024 bytes at most. `at` names it in the message.
fn check_template(at: &str, url: &str) -> anyhow::Result<()> {
    use catalog_domain::operations::{MAX_TEMPLATE, VARIABLES, fixed_host, variables};
    if !fixed_host(url) {
        bail!("{at}.url: must be https://<fixed host>…, no @ or {{…}} in the host");
    }
    if url.len() > MAX_TEMPLATE {
        bail!("{at}.url: {MAX_TEMPLATE} bytes at most");
    }
    let known = || {
        VARIABLES
            .iter()
            .map(|v| format!("{{{v}}}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Some(names) = variables(url) else {
        bail!("{at}.url: a {{ is never closed (known: {})", known());
    };
    if let Some(unknown) = names.iter().find(|n| !VARIABLES.contains(n)) {
        bail!(
            "{at}.url: unknown variable {{{unknown}}} (known: {})",
            known()
        );
    }
    Ok(())
}
/// `[features.interfaces]` on: the projects' `kind: API` and the
/// `IngressRoute`s are read. Closed at start without a forge.
fn interfaces_on(config: &Config) -> anyhow::Result<bool> {
    let on = config
        .features
        .interfaces
        .as_ref()
        .is_some_and(|f| f.enabled);
    if on && config.forges.is_empty() {
        bail!("features.interfaces needs a forge to read");
    }
    Ok(on)
}

/// Closed at start (RFC 0018 §4.3): each template checked, 8 at most,
/// titles of 1 to 40 characters and unique, at least one link, and a
/// forge (no project to link without one). `crd_links`: the installed CRD
/// knows `status.links` (§6.2).
fn operations_settings(
    config: &Config,
    crd_links: bool,
) -> anyhow::Result<Option<OperationsSettings>> {
    use catalog_domain::operations::{MAX_LINKS, MAX_TITLE};
    let Some(o) = config.features.operations.as_ref().filter(|o| o.enabled) else {
        return Ok(None);
    };
    if config.forges.is_empty() {
        bail!("features.operations needs a forge to read");
    }
    let mut links: Vec<(String, String)> = Vec::new();
    if let Some(url) = &o.dashboard_url {
        check_template("features.operations.dashboard_url", url)?;
        links.push(("Supervision".into(), url.clone()));
    }
    for (i, l) in o.links.iter().enumerate() {
        let at = format!("features.operations.links[{i}]");
        check_template(&at, &l.url)?;
        let title_ok = (1..=MAX_TITLE).contains(&l.title.chars().count())
            && !l.title.chars().any(char::is_control)
            && !links.iter().any(|(t, _)| *t == l.title);
        if !title_ok {
            bail!("{at}.title: 1 to {MAX_TITLE} characters, unique");
        }
        links.push((l.title.clone(), l.url.clone()));
    }
    if links.is_empty() {
        bail!("features.operations needs links");
    }
    if links.len() > MAX_LINKS {
        bail!(
            "features.operations.links: {} links, {MAX_LINKS} at most",
            links.len()
        );
    }
    Ok(Some(OperationsSettings {
        links,
        public_namespace: config.catalog.public_namespace.clone(),
        crd_links,
        changelog: o.changelog,
    }))
}

/// `[features.angos]`, `[features.batlehub]`, `[features.authentik]` (RFC
/// 0007 §4.1, phase 4): one CR kind each, read cluster-wide. Absent: off.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceFeature {
    #[serde(default)]
    enabled: bool,
}

/// The CR sources that are on (their projects' facets need forges: without
/// a project nothing is read).
fn object_sources(config: &Config) -> Vec<Source> {
    let f = &config.features;
    [
        (Source::Angos, &f.angos),
        (Source::Batlehub, &f.batlehub),
        (Source::Authentik, &f.authentik),
    ]
    .into_iter()
    .filter(|(_, feature)| feature.as_ref().is_some_and(|x| x.enabled))
    .map(|(s, _)| s)
    .collect()
}

/// `[features.workspace_usage]` (RFC 0009 §4.1).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceUsageFeature {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "default_longhorn_namespace")]
    longhorn_namespace: String,
}

fn default_longhorn_namespace() -> String {
    "longhorn".into()
}

/// The Longhorn namespace when the feature is on; `None` off (the pass
/// then sweeps). Closed at start: a namespace that is no DNS label.
fn usage_settings(config: &Config) -> anyhow::Result<Option<String>> {
    let Some(u) = config
        .features
        .workspace_usage
        .as_ref()
        .filter(|u| u.enabled)
    else {
        return Ok(None);
    };
    let ns = &u.longhorn_namespace;
    let label = !ns.is_empty()
        && ns.len() <= 63
        && ns
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !ns.starts_with('-')
        && !ns.ends_with('-');
    if !label {
        bail!("features.workspace_usage.longhorn_namespace must be a namespace name");
    }
    Ok(Some(ns.clone()))
}

/// `[features.technologies]` (RFC 0008 §4.1): `eol_url` is the only
/// external host it adds; durations are friendly (`24h`, `7d`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TechnologiesFeature {
    #[serde(default)]
    enabled: bool,
    eol_url: String,
    #[serde(default = "default_eol_refresh")]
    eol_refresh: String,
    #[serde(default = "default_eol_max_age")]
    eol_max_age: String,
    #[serde(default = "default_eol_grace")]
    eol_grace: String,
    /// RFC 0020 §6.3: the kind of the source, the core's or a plugin's.
    #[serde(default = "default_eol_kind")]
    eol_kind: String,
}

fn default_eol_kind() -> String {
    "endoflife".into()
}

fn default_eol_refresh() -> String {
    "24h".into()
}

fn default_eol_max_age() -> String {
    "7d".into()
}

fn default_eol_grace() -> String {
    "90d".into()
}

/// A positive friendly duration, days of 24 hours.
fn duration(text: &str, what: &str) -> anyhow::Result<SignedDuration> {
    text.parse::<jiff::Span>()
        .ok()
        .and_then(|s| {
            s.to_duration(jiff::SpanRelativeTo::days_are_24_hours())
                .ok()
        })
        .filter(|d| d.is_positive())
        .with_context(|| format!("features.technologies.{what} is not a positive duration"))
}

/// Closed at start (RFC 0008 §4.3): `eol_url` not `https://`, no forge to
/// read, a duration that is not one.
fn eol_settings(config: &Config) -> anyhow::Result<Option<(String, String, EolSettings)>> {
    let Some(t) = config.features.technologies.as_ref().filter(|t| t.enabled) else {
        return Ok(None);
    };
    if !t.eol_url.starts_with("https://") || t.eol_url.len() <= "https://".len() {
        bail!("features.technologies.eol_url must be https://<host>");
    }
    if config.forges.is_empty() {
        bail!("features.technologies needs a forge to read");
    }
    let kinds = catalog_plugins::kinds(catalog_plugins::Port::Eol, &enabled_plugins(config)?)?;
    if !kinds.iter().any(|k| k.kind == t.eol_kind) {
        bail!(
            "features.technologies.eol_kind: one of {}",
            kinds
                .iter()
                .map(|k| k.kind.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let grace = duration(&t.eol_grace, "eol_grace")?;
    let settings = EolSettings {
        refresh: duration(&t.eol_refresh, "eol_refresh")?,
        max_age: duration(&t.eol_max_age, "eol_max_age")?,
        grace_days: i32::try_from(grace.as_hours() / 24)
            .context("features.technologies.eol_grace is too long")?,
    };
    Ok(Some((t.eol_url.clone(), t.eol_kind.clone(), settings)))
}

/// `[[forges]]` (RFC 0007 §4.1, §4.3): `forgejo` and `gitlab` with a read
/// token, `github` with a GitHub App (`app_id`, `app_private_key_file`).
/// No secret here: the token and the key are files.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForgeConfig {
    id: String,
    kind: String,
    base_url: String,
    token_file: Option<String>,
    /// `github` only: the App's id and its private key (PEM).
    app_id: Option<u64>,
    app_private_key_file: Option<String>,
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
/// `https://`, two forges on one host, an unknown kind, a duplicate id, an
/// App without its key or a token where an App is due.
fn check_forges(config: &Config) -> anyhow::Result<()> {
    let mut hosts = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    for f in &config.forges {
        match f.kind.as_str() {
            "github" => {
                if f.app_id.is_none() || f.app_private_key_file.is_none() {
                    bail!(
                        "forge {}: a github forge needs app_id and app_private_key_file",
                        f.id
                    );
                }
                if f.token_file.is_some() {
                    bail!(
                        "forge {}: a github forge reads as its App, not with a token",
                        f.id
                    );
                }
            }
            "forgejo" | "gitlab" => {
                if f.app_id.is_some() || f.app_private_key_file.is_some() {
                    bail!("forge {}: app_id is for a github forge only", f.id);
                }
            }
            other => bail!(
                "forge {}: kind {other:?} is not supported (forgejo, github, gitlab)",
                f.id
            ),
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
    eol_settings(&config)?;
    build_settings(&config)?;
    usage_settings(&config)?;
    interfaces_on(&config)?;
    operations_settings(&config, true)?;
    self_service(&config)?;
    alerts::feature(&config)?;
    catalog_plugins::configure(catalog_plugins::PLUGINS, &plugins_table(&config))?;
    Ok((config, settings))
}

/// kube links rustls's `ring` provider and reqwest `aws-lc-rs`; with both,
/// rustls refuses to choose and the first TLS client panics. Called first.
fn install_tls_provider() {
    // Err means a provider is already installed: nothing to do.
    drop(rustls::crypto::aws_lc_rs::default_provider().install_default());
}

fn main() -> anyhow::Result<()> {
    install_tls_provider();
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
    if let Some(c) = &config.features.checks
        && (c.branch_protection || c.runbook)
    {
        tracing::warn!(
            "[features.checks] is deprecated and refused from 0.10.0: read as [plugins.branch-protection] and [plugins.runbook] (RFC 0020 §13, docs/plugins.md)"
        );
    }
    // RFC 0020 §6.8 step 3: a plugin that cannot start stops the operator.
    let plugins = catalog_plugins::configure(catalog_plugins::PLUGINS, &plugins_table(&config))?
        .iter()
        .map(catalog_plugins::Enabled::start)
        .collect::<Result<Vec<_>, _>>()?;
    tracing::info!(
        plugins = ?plugins.iter().map(|p| &p.id).collect::<Vec<_>>(),
        "plugins started"
    );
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

    let crd = if config.forges.is_empty() {
        CrdFields::default()
    } else {
        crd_fields(&config, &client).await
    };
    // RFC 0019: the sources, read before each projects pass, and the
    // webhook that only wakes the next one.
    let wake = Arc::new(tokio::sync::Notify::new());
    let alert_sources = match alerts::feature(&config)?.filter(|_| crd.alerts) {
        Some(f) => {
            let (sources, hooks) = alerts::sources(f, &plugins)?;
            if let Some(addr) = f.webhook_listen {
                let hooks = Arc::new(webhook::Webhook::new(hooks, wake.clone())?);
                // A port that cannot be bound stops the start, like the probes'.
                let listener = tokio::net::TcpListener::bind(addr).await?;
                let stop = shutdown.wait();
                tokio::spawn(webhook::serve(
                    listener,
                    webhook::router(hooks),
                    webhook::HEADER_WITHIN,
                    stop,
                ));
                tracing::info!(%addr, "alerts webhook listening");
            }
            sources
        }
        None => Vec::new(),
    };
    let components = components(&config, &client, crd, plugins)?;
    let objects: Vec<KubeObjects> = object_sources(&config)
        .into_iter()
        .filter_map(|s| KubeObjects::new(client.clone(), s))
        .collect();
    let routes = interfaces_on(&config)?.then(|| KubeRoutes::new(client.clone()));
    let longhorn = usage_settings(&config)?;
    let usage = UsagePass::new(
        KubeUsage::new(client.clone(), longhorn.clone().unwrap_or_default()),
        longhorn.is_some(),
    );
    let offers = offers_pass(&config, &client, &settings.namespace)?;
    // The beats this configuration writes; the others leave the index. Off,
    // `longhorn` is not one: the portal then shows no filling at all, rather
    // than « inconnu » (RFC 0009 §4.1).
    let mut beats: BTreeSet<String> = config.forges.iter().map(|f| f.id.clone()).collect();
    beats.insert(Source::Argocd.as_str().to_owned());
    beats.extend(
        object_sources(&config)
            .iter()
            .map(|s| s.as_str().to_owned()),
    );
    if config
        .features
        .forgejo_cr
        .as_ref()
        .is_some_and(|c| c.enabled)
    {
        beats.insert(catalog_api::SOURCE_FORGEJO_CR.to_owned());
    }
    if longhorn.is_some() {
        beats.insert(catalog_application::usage::BEAT.to_owned());
    }
    if self_service(&config)?.is_some() {
        beats.insert(catalog_application::self_service::BEAT.to_owned());
    }
    // Decision 10: each configured source's beat, and only theirs.
    beats.extend(
        alert_sources
            .iter()
            .map(|(id, _)| format!("{}{id}", catalog_api::BEAT_ALERTS_PREFIX)),
    );
    let bricks_deploy = bricks_know_deployments(&config, &client).await;
    let pass = CatalogPass::new(
        ArgoApplications::new(client.clone(), &settings.namespace),
        KubeCatalog::new(
            client.clone(),
            config.catalog.public_namespace,
            config.catalog.unclaimed_namespace,
        ),
        settings,
        config.catalog.resync_seconds,
    );
    let pass = pass.with_beats(beats).with_deployments(bricks_deploy);
    // One writer at a time (RFC 0007 §10.3): a second replica, or an old
    // pod still stopping, waits here on the Lease `catalog-operator` of
    // its namespace before any pass.
    let holder = std::env::var("POD_NAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| FIELD_MANAGER.to_owned());
    weebo_kit_runtime::leader::register_leader_gauge("catalog-operator", "weebo_catalog");
    let leadership =
        weebo_kit_runtime::leader::acquire_leadership(&client, holder, "catalog-operator").await;
    tracing::info!(
        resync = config.catalog.resync_seconds,
        "catalog operator started"
    );
    catalog_adapters_inbound::run(
        pass,
        components,
        alert_sources,
        wake,
        objects,
        routes,
        usage,
        offers,
        Duration::from_secs(config.catalog.resync_seconds),
        health,
        shutdown,
    )
    .await;
    leadership.release().await;
    Ok(())
}

type Components = ComponentPass<KubeComponents, AnyForge, ForgejoMirrors, OpenEolSource<EndOfLife>>;

/// The offers pass: on, the offers and the team repositories' forge; off,
/// it sweeps every `SelfServiceOffer` (RFC 0010 §13, rollback).
fn offers_pass(
    config: &Config,
    client: &Client,
    argocd_namespace: &str,
) -> anyhow::Result<OffersPass<KubeOffers, AnyForge>> {
    let store = KubeOffers::new(client.clone(), argocd_namespace.to_owned());
    let Some(s) = self_service(config)? else {
        return Ok(OffersPass::new(store, Vec::new(), false, None));
    };
    let forge = config
        .forges
        .iter()
        .find(|f| f.id == s.forge)
        .context("features.self_service.forge")?;
    tracing::info!(
        offers = s.offers.len(),
        "self_service enabled, {} offres",
        s.offers.len()
    );
    for o in s
        .offers
        .iter()
        .filter(|o| !o.server_set.is_empty() && o.behavior.is_none())
    {
        tracing::warn!(
            offer = %o.id,
            "an offer with server_set and no behavior is deprecated and refused from 0.10.0: name its rule, behavior = \"forgejo-org.owner\" (RFC 0020 §6.7, docs/plugins.md)"
        );
    }
    Ok(OffersPass::new(
        store,
        s.offers.clone(),
        true,
        Some(TeamRepos {
            client: forge_client(forge, false)?,
            template: s.team_repo.clone(),
            branch: s.branch.clone(),
        }),
    ))
}

/// The lower-case host of an `https://` base URL (checked by `check_forges`).
fn host_of(base_url: &str) -> String {
    base_url
        .strip_prefix("https://")
        .and_then(|r| r.split('/').next())
        .unwrap_or_default()
        .to_lowercase()
}

/// The client of one forge. A token, key or CA file that cannot be read,
/// or a key that is not RSA, stops the start (RFC 0007 §4.3).
fn forge_client(f: &ForgeConfig, build: bool) -> anyhow::Result<AnyForge> {
    let read = |path: &Option<String>, what: &str| -> anyhow::Result<Option<Vec<u8>>> {
        path.as_ref()
            .map(|p| std::fs::read(p).with_context(|| format!("forge {}: {what}", f.id)))
            .transpose()
    };
    let token = read(&f.token_file, "token_file")?
        .map(|b| String::from_utf8(b).map(ForgeToken::new))
        .transpose()
        .with_context(|| format!("forge {}: token_file is not UTF-8", f.id))?;
    let ca = read(&f.ca_file, "ca_file")?;
    Ok(match f.kind.as_str() {
        "github" => {
            let pem = read(&f.app_private_key_file, "app_private_key_file")?
                .with_context(|| format!("forge {}: app_private_key_file", f.id))?;
            let key = AppKey::from_pem(&pem).with_context(|| format!("forge {}", f.id))?;
            let app_id = f
                .app_id
                .with_context(|| format!("forge {}: app_id", f.id))?;
            AnyForge::Github(
                GithubForge::new(&api_url(&f.base_url), app_id, key, ca.as_deref())?
                    .with_statuses(build),
            )
        }
        "gitlab" => AnyForge::Gitlab(GitlabForge::new(&f.base_url, token, ca.as_deref())?),
        _ => AnyForge::Forgejo(ForgejoForge::new(&f.base_url, token, ca.as_deref())?),
    })
}

/// The projects pass, when forges are configured. A token or CA file that
/// cannot be read stops the start: never fall back to anonymous silently.
/// What the installed CRDs know (RFC 0014 §6.3, RFC 0018 §6.2): Helm
/// never upgrades `crds/`, and the apiserver prunes an unknown field
/// without an error.
#[derive(Clone, Copy, Debug)]
struct CrdFields {
    /// `CatalogOperations.status.links`.
    links: bool,
    /// `Component.status.contact`.
    contact: bool,
    /// `CatalogOperations.status.alerts` (RFC 0019 §6.2, `crd_knows_alerts`).
    alerts: bool,
    /// `Component.status.facetsOmitted` (RFC 0017 §4.3): versions and
    /// states of the facets.
    deployments: bool,
    /// `CatalogOperations.status.changes` (RFC 0017 §4.3): the changelog.
    changes: bool,
}

impl Default for CrdFields {
    fn default() -> Self {
        Self {
            links: true,
            contact: true,
            alerts: true,
            deployments: true,
            changes: true,
        }
    }
}

/// RFC 0017 §4.3: the installed `Resource` CRD knows `spec.deployedFrom`;
/// without it the bricks carry no deployment (an `error`, no rewrite loop).
async fn bricks_know_deployments(config: &Config, client: &Client) -> bool {
    let crd = KubeComponents::new(
        client.clone(),
        config.catalog.public_namespace.clone(),
        config.catalog.unclaimed_namespace.clone(),
    );
    match crd
        .crd_knows_in(CRD_RESOURCES, "spec", "deployedFrom")
        .await
    {
        Ok(true) => true,
        Ok(false) => {
            tracing::error!(
                "the installed Resource CRD has no spec.deployedFrom: bricks carry no deployment; apply deploy/crd (task crdgen) and restart"
            );
            false
        }
        Err(err) => {
            tracing::error!(error = %err, "could not read the Resource CRD");
            false
        }
    }
}

/// Read once at start. `relations` is only logged (the pass runs either
/// way); `links` missing turns that part off with an `error`, so that no
/// pass rewrites every object (RFC 0018 §10.2).
async fn crd_fields(config: &Config, client: &Client) -> CrdFields {
    let crd = KubeComponents::new(
        client.clone(),
        config.catalog.public_namespace.clone(),
        config.catalog.unclaimed_namespace.clone(),
    );
    let mut fields = CrdFields::default();
    // RFC 0019 §6.2: without the alert fields the feature is off, so that
    // a pruned field does not rewrite every object at every pass.
    if config.features.alerts.as_ref().is_some_and(|a| a.enabled) {
        fields.alerts = crd
            .crd_knows(CRD_OPERATIONS, "alerts")
            .await
            .unwrap_or(false);
        if !fields.alerts {
            tracing::error!(
                "the installed CatalogOperations CRD has no status.alerts: alerts are off; apply deploy/crd (task crdgen) and restart"
            );
        }
    }
    match crd.crd_knows(CRD_COMPONENTS, "relations").await {
        Ok(true) => {}
        Ok(false) => tracing::warn!(
            "the installed Component CRD has no status.relations: relations are dropped by the apiserver; apply deploy/crd (task crdgen)"
        ),
        Err(err) => tracing::warn!(error = %err, "could not read the Component CRD"),
    }
    fields.contact = match crd.crd_knows(CRD_COMPONENTS, "contact").await {
        Ok(known) => known,
        Err(err) => {
            tracing::error!(error = %err, "could not read the Component CRD");
            false
        }
    };
    if !fields.contact {
        tracing::error!(
            "the installed Component CRD has no status.contact: team contacts are off; apply deploy/crd (task crdgen) and restart"
        );
    }
    fields.deployments = match crd.crd_knows(CRD_COMPONENTS, "facetsOmitted").await {
        Ok(known) => known,
        Err(err) => {
            tracing::error!(error = %err, "could not read the Component CRD");
            false
        }
    };
    if !fields.deployments {
        tracing::error!(
            "the installed Component CRD has no status.facetsOmitted: deployment versions are off; apply deploy/crd (task crdgen) and restart"
        );
    }
    if config
        .features
        .operations
        .as_ref()
        .is_some_and(|o| o.enabled)
    {
        if config
            .features
            .operations
            .as_ref()
            .is_some_and(|o| o.dashboard_url.is_some())
        {
            tracing::warn!(
                "features.operations.dashboard_url is deprecated and refused from 0.9.0: move it to [[features.operations.links]]"
            );
        }
        fields.links = match crd.crd_knows(CRD_OPERATIONS, "links").await {
            Ok(known) => known,
            Err(err) => {
                tracing::error!(error = %err, "could not read the CatalogOperations CRD");
                false
            }
        };
        if !fields.links {
            tracing::error!(
                "the installed CatalogOperations CRD has no status.links: links are off; apply deploy/crd (task crdgen) and restart"
            );
        }
        // RFC 0017 §4.3: without `status.changes` the changelog is off.
        if config
            .features
            .operations
            .as_ref()
            .is_some_and(|o| o.changelog)
        {
            fields.changes = match crd.crd_knows(CRD_OPERATIONS, "changes").await {
                Ok(known) => known,
                Err(err) => {
                    tracing::error!(error = %err, "could not read the CatalogOperations CRD");
                    false
                }
            };
            if !fields.changes {
                tracing::error!(
                    "the installed CatalogOperations CRD has no status.changes: the changelog is off; apply deploy/crd (task crdgen) and restart"
                );
            }
        }
    }
    fields
}

const CRD_COMPONENTS: &str = "components.catalog.weebo.io";
const CRD_OPERATIONS: &str = "catalogoperations.catalog.weebo.io";
const CRD_RESOURCES: &str = "resources.catalog.weebo.io";

fn components(
    config: &Config,
    client: &Client,
    crd: CrdFields,
    plugins: Vec<catalog_application::plugins::PluginChecks>,
) -> anyhow::Result<Option<Components>> {
    if config.forges.is_empty() {
        return Ok(None);
    }
    let build = build_settings(config)?.is_some();
    let mut entries = Vec::new();
    for f in &config.forges {
        let client = forge_client(f, build)?;
        let poll = SignedDuration::from_secs(i64::try_from(f.poll_seconds)?);
        let view = ForgeView {
            id: f.id.clone(),
            host: host_of(&f.base_url),
            allowed_owners: f.allowed_owners.clone(),
        };
        // RFC 0017 §4.2: compare links from the configured base only.
        let kind = match f.kind.as_str() {
            "github" => ForgeKind::Github,
            "gitlab" => ForgeKind::Gitlab,
            _ => ForgeKind::Forgejo,
        };
        entries.push(ForgeEntry::new(view, client, poll).with_web(kind, f.base_url.clone()));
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
    let technologies = eol_settings(config)?
        .map(|(url, kind, settings)| -> anyhow::Result<_> {
            // RFC 0020 §6.3: the core's kind, or the plugin's that brings it.
            let source = if kind == "endoflife" {
                OpenEolSource::Core(EndOfLife::new(&url, None)?)
            } else {
                OpenEolSource::Plugin(
                    plugins
                        .iter()
                        .find_map(|p| p.running.eol_source(&kind, &url))
                        .with_context(|| format!("no plugin builds eol kind {kind}"))?,
                )
            };
            Ok(Technologies::new(source, settings))
        })
        .transpose()?;
    Ok(Some(
        ComponentPass::new(
            KubeComponents::new(
                client.clone(),
                config.catalog.public_namespace.clone(),
                config.catalog.unclaimed_namespace.clone(),
            ),
            entries,
            mirrors,
        )
        .with_technologies(technologies)
        .with_build(build_settings(config)?)
        .with_interfaces(interfaces_on(config)?)
        .with_operations(operations_settings(config, crd.links)?.map(|mut o| {
            o.changelog &= crd.changes;
            o
        }))
        .with_contact(crd.contact)
        .with_deployments(crd.deployments)
        .with_alerts(
            alerts::feature(config)?
                .filter(|_| crd.alerts)
                .map(alerts::settings),
        )
        .with_plugins(plugins),
    ))
}

/// The plugins the configuration turns on, checked, not started.
fn enabled_plugins(config: &Config) -> anyhow::Result<Vec<catalog_plugins::Enabled>> {
    Ok(catalog_plugins::configure(
        catalog_plugins::PLUGINS,
        &plugins_table(config),
    )?)
}

/// `[plugins]`, with the deprecated `[features.checks]` read as the
/// plugins it became (RFC 0020 §13): `[plugins.<id>]` wins when both say.
fn plugins_table(config: &Config) -> toml::Table {
    let mut table = config.plugins.clone();
    if let Some(c) = &config.features.checks {
        for (on, id) in [
            (c.branch_protection, "branch-protection"),
            (c.runbook, "runbook"),
        ] {
            if on && !table.contains_key(id) {
                let mut on = toml::Table::new();
                on.insert("enabled".into(), toml::Value::Boolean(true));
                table.insert(id.into(), toml::Value::Table(on));
            }
        }
    }
    table
}

#[cfg(test)]
mod tests {

    // Without the provider this panics (two rustls providers are linked).
    #[test]
    fn a_tls_kube_client_builds_once_the_provider_is_installed() {
        super::install_tls_provider();
        let config = kube::Config::new("https://127.0.0.1:6443".parse().unwrap());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async { kube::Client::try_from(config).unwrap() });
    }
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
        // RFC 0020: an id no plugin of the registry has.
        let unknown = parse(&format!("{OK}\n[plugins.nope]\nenabled = true\n")).unwrap_err();
        assert!(unknown.to_string().contains("plugins.nope"), "{unknown}");
    }

    /// RFC 0007 §4.1: a `[features.<name>]` absent is off; a typo refused.
    #[test]
    fn the_brick_sources_are_off_unless_enabled() {
        let (config, _) = parse(OK).unwrap();
        assert!(object_sources(&config).is_empty());
        let on = format!(
            "{OK}\n[features.angos]\nenabled = true\n[features.batlehub]\nenabled = false\n[features.authentik]\nenabled = true\n"
        );
        let (config, _) = parse(&on).unwrap();
        assert_eq!(object_sources(&config), [Source::Angos, Source::Authentik]);
        assert!(parse(&format!("{OK}\n[features.angos]\nenable = true\n")).is_err());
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
            (r#"kind = "forgejo""#, r#"kind = "gitea""#),
            ("poll_seconds = 900", "poll_seconds = 900\napp_id = 1"),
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

    const TECHNOLOGIES: &str = r#"
[features.technologies]
enabled = true
eol_url = "https://endoflife.date"
eol_refresh = "24h"
eol_max_age = "7d"
eol_grace = "90d"
"#;

    /// RFC 0008 §4.1, §4.3: the documented section parses; `eol_url` not
    /// https, no forge, a broken duration or a typo is refused at start.
    #[test]
    fn technologies_are_closed_at_start() {
        let ok = format!("{OK}{FORGE}{TECHNOLOGIES}");
        let (config, _) = parse(&ok).unwrap();
        let (url, kind, s) = eol_settings(&config).unwrap().unwrap();
        assert_eq!(kind, "endoflife");
        assert_eq!(url, "https://endoflife.date");
        assert_eq!(s.grace_days, 90);
        assert_eq!(s.max_age, SignedDuration::from_hours(168));
        for (from, to) in [
            ("https://endoflife.date", "http://endoflife.date"),
            ("https://endoflife.date", "https://"),
            ("eol_grace = \"90d\"", "eol_grace = \"soon\""),
            ("eol_max_age = \"7d\"", "eol_max_age = \"-7d\""),
            ("eol_refresh", "eol_refres"),
            // RFC 0020 §6.3: a kind neither the core nor a plugin brings.
            (
                "eol_grace = \"90d\"",
                "eol_grace = \"90d\"\neol_kind = \"nope\"",
            ),
        ] {
            assert!(parse(&ok.replace(from, to)).is_err(), "{to}");
        }
        assert!(parse(&format!("{OK}{TECHNOLOGIES}")).is_err(), "no forge");
        // Off: nothing checked, nothing built.
        let off = ok.replace("enabled = true\neol_url", "enabled = false\neol_url");
        assert!(eol_settings(&parse(&off).unwrap().0).unwrap().is_none());
    }

    const BUILD: &str = r#"
[features.build]
enabled = true
lint_contexts = ["lint", "clippy"]
"#;

    /// RFC 0008 §4.1, §4.3: the documented section parses; without a
    /// forge, or with no lint word, it is refused at start.
    /// RFC 0008 §4.1, §7.3: interfaces and operations off unless enabled;
    /// closed on no forge, a non-https link or one without `{component}`.
    #[test]
    fn interfaces_and_operations_are_closed_at_start() {
        let (config, _) = parse(&format!("{OK}{FORGE}")).unwrap();
        assert!(!interfaces_on(&config).unwrap());
        assert!(operations_settings(&config, true).unwrap().is_none());
        let on = format!(
            "{OK}{FORGE}\n[features.interfaces]\nenabled = true\n[features.operations]\nenabled = true\ndashboard_url = \"https://clickstack.weebo.poc/search?service={{component}}\"\n"
        );
        let (config, _) = parse(&on).unwrap();
        assert!(interfaces_on(&config).unwrap());
        // RFC 0018 §4.3: the deprecated key is the first link, « Supervision ».
        assert_eq!(
            operations_settings(&config, true).unwrap().unwrap().links,
            [(
                "Supervision".to_owned(),
                "https://clickstack.weebo.poc/search?service={component}".to_owned()
            )]
        );
        assert!(parse(&format!("{OK}\n[features.interfaces]\nenabled = true\n")).is_err());
        for bad in [
            "http://clickstack.weebo.poc/?s={component}",
            "https://{component}.evil",
            "https://user@clickstack.weebo.poc/{component}",
            "javascript:{component}",
        ] {
            let text = on.replace(
                "https://clickstack.weebo.poc/search?service={component}",
                bad,
            );
            assert!(parse(&text).is_err(), "{bad}");
        }
        // A link without any variable is fine now (RFC 0018 §4.1).
        let fixed = on.replace(
            "https://clickstack.weebo.poc/search?service={component}",
            "https://clickstack.weebo.poc/search",
        );
        assert!(parse(&fixed).is_ok());
        assert!(parse(&on.replace("dashboard_url", "dashboard")).is_err());
    }

    const OPS: &str = "\n[features.operations]\nenabled = true\n";

    fn ops_error(links: &str) -> String {
        parse(&format!("{OK}{FORGE}{OPS}{links}"))
            .unwrap_err()
            .to_string()
    }

    fn link_toml(title: &str, url: &str) -> String {
        format!("\n[[features.operations.links]]\ntitle = {title:?}\nurl = {url:?}\n")
    }

    /// RFC 0018 §4.3: each refusal, with its message.
    #[test]
    fn operations_links_are_closed_at_start() {
        let good = link_toml(
            "Grafana",
            "https://g.weebo.poc/d?ns={namespace}&app={component}",
        );
        let (config, _) = parse(&format!("{OK}{FORGE}{OPS}{good}")).unwrap();
        let s = operations_settings(&config, true).unwrap().unwrap();
        assert_eq!(s.links.len(), 1);
        assert!(s.crd_links);
        assert!(s.changelog, "RFC 0017 §4.1: on by default");
        let off = format!("{OK}{FORGE}{OPS}changelog = false\n{good}");
        let (config, _) = parse(&off).unwrap();
        assert!(
            !operations_settings(&config, true)
                .unwrap()
                .unwrap()
                .changelog
        );

        let bad = good.clone() + &link_toml("Argo", "https://{component}.weebo.poc/");
        assert_eq!(
            ops_error(&bad),
            "features.operations.links[1].url: must be https://<fixed host>…, no @ or {…} in the host"
        );
        let bad = good.clone() + &link_toml("X", "https://g.weebo.poc/{repository}");
        assert_eq!(
            ops_error(&bad),
            "features.operations.links[1].url: unknown variable {repository} (known: {component}, {namespace}, {team}, {system}, {argocdApp}, {repo})"
        );
        let nine: String = (0..9)
            .map(|i| link_toml(&format!("L{i}"), "https://g.weebo.poc/"))
            .collect();
        assert_eq!(
            ops_error(&nine),
            "features.operations.links: 9 links, 8 at most"
        );
        for title in ["", &"t".repeat(41), "Grafana"] {
            let bad = good.clone() + &link_toml(title, "https://g.weebo.poc/");
            assert_eq!(
                ops_error(&bad),
                "features.operations.links[1].title: 1 to 40 characters, unique",
                "{title:?}"
            );
        }
        let long = format!("https://g.weebo.poc/{}", "a".repeat(1100));
        assert_eq!(
            ops_error(&link_toml("Long", &long)),
            "features.operations.links[0].url: 1024 bytes at most"
        );
        assert_eq!(ops_error(""), "features.operations needs links");
        // `dashboard_url` and `links`: the first is « Supervision ».
        let both = format!(
            "{OK}{FORGE}{OPS}dashboard_url = \"https://cs.weebo.poc/?s={{component}}\"\n{good}"
        );
        let (config, _) = parse(&both).unwrap();
        let titles: Vec<String> = operations_settings(&config, false)
            .unwrap()
            .unwrap()
            .links
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        assert_eq!(titles, ["Supervision", "Grafana"]);
    }

    #[test]
    fn build_is_closed_at_start() {
        let ok = format!("{OK}{FORGE}{BUILD}");
        let (config, _) = parse(&ok).unwrap();
        let b = build_settings(&config).unwrap().unwrap();
        assert_eq!(b.lint_contexts, ["lint", "clippy"]);
        assert_eq!(b.platform_namespace, "catalog-platform");
        assert!(b.platform_projects.is_empty());
        assert!(parse(&format!("{OK}{BUILD}")).is_err(), "no forge");
        assert!(parse(&ok.replace(r#"["lint", "clippy"]"#, "[]")).is_err());
        assert!(parse(&ok.replace(r#"["lint", "clippy"]"#, r#"[" "]"#)).is_err());
        assert!(parse(&ok.replace("lint_contexts", "lint_context")).is_err());
        let off = ok.replace(
            "enabled = true
lint",
            "enabled = false
lint",
        );
        assert!(build_settings(&parse(&off).unwrap().0).unwrap().is_none());
    }

    /// RFC 0009 §4.1: the documented section parses, the namespace
    /// defaults to `longhorn`; a namespace that is no DNS label is refused.
    #[test]
    fn workspace_usage_is_closed_at_start() {
        let on = format!("{OK}\n[features.workspace_usage]\nenabled = true\n");
        assert_eq!(
            usage_settings(&parse(&on).unwrap().0).unwrap().as_deref(),
            Some("longhorn")
        );
        let named = format!("{on}longhorn_namespace = \"longhorn-system\"\n");
        assert_eq!(
            usage_settings(&parse(&named).unwrap().0)
                .unwrap()
                .as_deref(),
            Some("longhorn-system")
        );
        for bad in ["", "Longhorn", "a/b", "-x"] {
            let t = format!("{on}longhorn_namespace = \"{bad}\"\n");
            assert!(parse(&t).is_err(), "{bad:?}");
        }
        assert!(parse(&format!("{on}longhorn = \"x\"\n")).is_err());
        let off = on.replace("usage]\nenabled = true", "usage]\nenabled = false");
        assert!(usage_settings(&parse(&off).unwrap().0).unwrap().is_none());
        assert!(usage_settings(&parse(OK).unwrap().0).unwrap().is_none());
    }

    const GITHUB: &str = r#"
[[forges]]
id = "github"
kind = "github"
base_url = "https://github.com"
app_id = 123456
app_private_key_file = "/run/secrets/forges/github"
allowed_owners = ["batleforc"]

[[forges]]
id = "gitlab"
kind = "gitlab"
base_url = "https://gitlab.com"
allowed_owners = ["batleforc"]
"#;

    /// Phase 3: a GitHub App and a GitLab forge parse; an App without its
    /// key, with a token, or a key that is not RSA, is refused.
    #[test]
    fn github_and_gitlab_forges_are_closed_at_start() {
        let (config, _) = parse(&format!("{OK}{GITHUB}")).unwrap();
        assert_eq!(config.forges[0].app_id, Some(123_456));
        assert_eq!(host_of(&config.forges[1].base_url), "gitlab.com");
        for (from, to) in [
            ("app_id = 123456\n", ""),
            (
                "app_private_key_file",
                "token_file = \"/t\"\napp_private_key_fil",
            ),
            (
                "app_private_key_file = \"/run/secrets/forges/github\"",
                "app_private_key_file = \"/k\"\ntoken_file = \"/t\"",
            ),
        ] {
            assert!(
                parse(&format!("{OK}{}", GITHUB.replace(from, to))).is_err(),
                "{to}"
            );
        }
        let dir = std::env::temp_dir().join(format!("catalog-op-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("github.pem");
        std::fs::write(
            &key,
            "-----BEGIN RSA PRIVATE KEY-----\nAAAA\n-----END RSA PRIVATE KEY-----\n",
        )
        .unwrap();
        let text =
            format!("{OK}{GITHUB}").replace("/run/secrets/forges/github", key.to_str().unwrap());
        let (config, _) = parse(&text).unwrap();
        let err = forge_client(&config.forges[0], false).err().unwrap();
        assert!(
            format!("{err:#}").contains("not a readable RSA key"),
            "{err:#}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The TOML the chart renders for the three forges parses, and gives a
    /// github forge its App, not a token.
    #[test]
    fn the_chart_renders_a_config_that_parses() {
        let objects = testkit::chart::render(&[
            "operator.forges[0].id=forgejo",
            "operator.forges[0].baseUrl=https://git.weebo.poc",
            "operator.forges[0].allowedOwners={batleforc-org}",
            "operator.forges[1].id=github",
            "operator.forges[1].kind=github",
            "operator.forges[1].baseUrl=https://github.com",
            "operator.forges[1].appId=123456",
            "operator.forges[1].allowedOwners={batleforc}",
            "operator.forges[2].id=gitlab",
            "operator.forges[2].kind=gitlab",
            "operator.forges[2].baseUrl=https://gitlab.com",
            "operator.forges[2].allowedOwners={batleforc}",
            "operator.forgeCaConfigMap=weebo.poc",
            "operator.technologies.enabled=true",
            "operator.build.enabled=true",
            "operator.workspaceUsage.enabled=true",
            "operator.interfaces.enabled=true",
            "operator.operations.enabled=true",
            "catalog.platformAppProjects={infra,monitoring}",
        ])
        .unwrap();
        let toml = objects
            .iter()
            .find(|o| o.metadata.name.as_deref() == Some("catalog-operator-config"))
            .and_then(|o| o.data.pointer("/data/config.toml"))
            .and_then(serde_json::Value::as_str)
            .unwrap()
            .to_owned();
        let (config, _) = parse(&toml).unwrap();
        let kinds: Vec<&str> = config.forges.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(kinds, ["forgejo", "github", "gitlab"]);
        assert_eq!(config.forges[1].app_id, Some(123_456));
        assert!(config.forges[1].token_file.is_none() && config.forges[1].ca_file.is_none());
        assert!(config.forges[0].ca_file.is_some());
        let (url, kind, s) = eol_settings(&config).unwrap().unwrap();
        assert_eq!(kind, "endoflife");
        assert_eq!((url.as_str(), s.grace_days), ("https://endoflife.date", 90));
        let b = build_settings(&config).unwrap().unwrap();
        assert_eq!(b.platform_projects, ["infra", "monitoring"]);
        assert_eq!(b.lint_contexts, ["lint", "clippy", "eslint", "fmt"]);
        assert_eq!(
            usage_settings(&config).unwrap().as_deref(),
            Some("longhorn")
        );
        assert!(interfaces_on(&config).unwrap());
        let ops = operations_settings(&config, true).unwrap().unwrap();
        // RFC 0018 §4.1: the chart's default, the same link as before.
        assert_eq!(ops.links.len(), 1);
        assert_eq!(ops.links[0].0, "Supervision");
    }

    const SELF_SERVICE: &str = r#"
[features.checks]
branch_protection = true

[features.self_service]
enabled = true
forge = "forgejo"
team_repo = "{team}/platform"
branch = "main"

[[features.self_service.offers]]
id = "component"
title = "Déclarer un projet"
file = "selfservice-component-{name}.yaml"
kind = { group = "catalog.weebo.io", version = "v1alpha1", kind = "Component" }
fields = [
  { path = "metadata.name", label = "Nom", type = "dns-label", required = true },
  { path = "spec.locations[0].slug", label = "Dépôt", type = "slug", required = true },
]
"#;

    /// RFC 0010 §4.1, §4.3: the documented section parses; an unknown
    /// forge, a team repository without `{team}` or that is no slug, a
    /// branch with odd characters, a typo, are refused at start. Off:
    /// nothing checked.
    #[test]
    fn self_service_is_closed_at_start() {
        let ok = format!("{OK}{FORGE}{SELF_SERVICE}");
        let (config, _) = parse(&ok).unwrap();
        let s = self_service(&config).unwrap().unwrap();
        assert_eq!(s.offers.len(), 1);
        assert!(config.features.checks.as_ref().unwrap().branch_protection);
        for (from, to) in [
            (
                r#"forge = "forgejo"
team_repo"#,
                r#"forge = "ghost"
team_repo"#,
            ),
            (
                r#"team_repo = "{team}/platform""#,
                r#"team_repo = "weebo/platform""#,
            ),
            (
                r#"team_repo = "{team}/platform""#,
                r#"team_repo = "{team}/../x""#,
            ),
            (r#"branch = "main""#, r#"branch = "ma in""#),
            (r#"branch = "main""#, r#"branch = "../x""#),
            ("branch_protection", "branch_protect"),
            ("team_repo", "team_rep"),
        ] {
            assert!(parse(&ok.replace(from, to)).is_err(), "{to}");
        }
        assert!(parse(&format!("{OK}{SELF_SERVICE}")).is_err(), "no forge");
        let off = ok.replace("enabled = true\nforge", "enabled = false\nforge");
        assert!(self_service(&parse(&off).unwrap().0).unwrap().is_none());
        // An offer that breaks §4.3 does not stop the start: the pass
        // publishes it `InvalidOffer`.
        let bad = ok.replace("spec.locations[0].slug", "spec.ownerRef.name");
        assert!(parse(&bad).is_ok());
    }

    /// The TOML the chart renders with self-service on (its test values)
    /// parses, and its offers pass RFC 0010 §4.3.
    #[test]
    fn the_chart_renders_a_self_service_config_that_parses() {
        let objects = testkit::chart::render_with(&["tests/values-forges.yaml"], &[]).unwrap();
        let toml = objects
            .iter()
            .find(|o| o.metadata.name.as_deref() == Some("catalog-operator-config"))
            .and_then(|o| o.data.pointer("/data/config.toml"))
            .and_then(serde_json::Value::as_str)
            .unwrap()
            .to_owned();
        let (config, _) = parse(&toml).unwrap();
        let s = self_service(&config).unwrap().unwrap();
        assert_eq!((s.forge.as_str(), s.branch.as_str()), ("forgejo", "main"));
        assert!(catalog_domain::self_service::check_offers(&s.offers).is_empty());
        assert_eq!(s.offers[0].fields.len(), 4);
        assert_eq!(on(&config), ["branch-protection"]);
    }

    /// The plugins a configuration turns on (RFC 0020), aliases included.
    fn on(config: &Config) -> Vec<String> {
        catalog_plugins::configure(catalog_plugins::PLUGINS, &plugins_table(config))
            .unwrap()
            .into_iter()
            .map(|e| e.manifest.id)
            .collect()
    }

    /// RFC 0020 §13: `[features.checks]` is read as the plugins it became;
    /// `[plugins.<id>]` wins when both say.
    #[test]
    fn features_checks_is_an_alias_of_the_plugins() {
        let alias = format!("{OK}\n[features.checks]\nrunbook = true\nbranch_protection = true\n");
        assert_eq!(
            on(&parse(&alias).unwrap().0),
            ["runbook", "branch-protection"]
        );
        let both = format!("{alias}\n[plugins.runbook]\nenabled = false\n");
        assert_eq!(on(&parse(&both).unwrap().0), ["branch-protection"]);
        let plugins = format!("{OK}\n[plugins.runbook]\nenabled = true\n");
        assert_eq!(on(&parse(&plugins).unwrap().0), ["runbook"]);
        assert!(on(&parse(OK).unwrap().0).is_empty());
    }

    /// RFC 0018 §4.1: `runbook` is off by default, and the chart renders it.
    #[test]
    fn the_runbook_check_is_off_by_default_and_rendered() {
        let (config, _) = parse(&format!("{OK}{FORGE}")).unwrap();
        assert!(config.features.checks.is_none());
        let objects = testkit::chart::render(&[
            "operator.forges[0].id=forgejo",
            "operator.forges[0].baseUrl=https://git.weebo.poc",
            "operator.forges[0].allowedOwners={batleforc-org}",
            "operator.checks.runbook=true",
        ])
        .unwrap();
        let toml = objects
            .iter()
            .find(|o| o.metadata.name.as_deref() == Some("catalog-operator-config"))
            .and_then(|o| o.data.pointer("/data/config.toml"))
            .and_then(serde_json::Value::as_str)
            .unwrap()
            .to_owned();
        let (config, _) = parse(&toml).unwrap();
        assert_eq!(on(&config), ["runbook"]);
    }
}
