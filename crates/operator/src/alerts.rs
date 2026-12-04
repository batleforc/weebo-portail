//! `[features.alerts]` (RFC 0019 §4.1, §4.3): the sources of firing alerts,
//! checked at start. A form error stops the start (the operator runs alone,
//! `Recreate`: the whole catalog then stops until it is fixed); a secret
//! that cannot be read disables its source only (decision 14).

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::bail;
use catalog_adapters_outbound::alerts::{Auth, HttpAlertSource};
use catalog_application::alerts::OpenAlertSource;
use catalog_application::components::AlertsSettings;
use catalog_application::plugins::PluginChecks;
use catalog_domain::alerts::{AttachRule, MAX_SOURCES, SourceKind, source_id_ok, source_url_ok};
use catalog_domain::interfaces::host;
use serde::Deserialize;

use super::Config;
use super::webhook::{Hook, HookAuth};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AlertsFeature {
    #[serde(default)]
    pub(super) enabled: bool,
    /// Absent: no port opened, the alerts follow the pass.
    #[serde(default)]
    pub(super) webhook_listen: Option<SocketAddr>,
    #[serde(default)]
    sources: Vec<SourceFeature>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SourceFeature {
    pub(super) id: String,
    kind: String,
    url: String,
    #[serde(default)]
    token_file: Option<String>,
    #[serde(default)]
    pub(super) webhook_secret_file: Option<String>,
    /// `hmac` or `bearer`.
    #[serde(default)]
    pub(super) webhook_auth: Option<String>,
    #[serde(default)]
    link_hosts: Vec<String>,
    #[serde(default)]
    namespaces: Option<Vec<String>>,
    #[serde(default)]
    pub(super) webhook_from: Option<String>,
    #[serde(default = "default_namespace_label")]
    namespace_label: String,
    #[serde(default = "default_component_label")]
    component_label: String,
}

fn default_namespace_label() -> String {
    "namespace".into()
}

fn default_component_label() -> String {
    "service".into()
}

/// The kinds of the `alerts` port (RFC 0020 §6.3): the core's and the
/// enabled plugins'; whether each reads with a token is said there only.
fn kinds(config: &Config) -> anyhow::Result<Vec<catalog_plugins::Kind>> {
    Ok(catalog_plugins::kinds(
        catalog_plugins::Port::Alerts,
        &super::enabled_plugins(config)?,
    )?)
}

/// The feature, checked: `None` when off.
pub(super) fn feature(config: &Config) -> anyhow::Result<Option<&AlertsFeature>> {
    let Some(a) = config.features.alerts.as_ref().filter(|a| a.enabled) else {
        return Ok(None);
    };
    if !config
        .features
        .operations
        .as_ref()
        .is_some_and(|o| o.enabled)
    {
        bail!("features.alerts needs features.operations");
    }
    if a.sources.len() > MAX_SOURCES {
        bail!("features.alerts.sources: {MAX_SOURCES} at most");
    }
    let kinds = kinds(config)?;
    let mut ids = BTreeSet::new();
    for (i, s) in a.sources.iter().enumerate() {
        if !source_id_ok(&s.id) || !ids.insert(s.id.as_str()) {
            bail!(
                "features.alerts.sources[{i}].id: must match ^[a-z][a-z0-9-]{{0,30}}$ and be unique"
            );
        }
        let at = format!("features.alerts.sources[{}]", s.id);
        let kind = match (s.kind.as_str(), kinds.iter().find(|k| k.kind == s.kind)) {
            (_, Some(k)) => k,
            // shortcut: RFC 0019 decision 6, no list API confirmed for
            // ClickStack (§6.P); refused until §6.P finds one.
            ("clickstack", None) => {
                bail!("{at}.kind: clickstack has no adapter yet (RFC 0019 decision 6)")
            }
            _ => bail!(
                "{at}.kind: one of {}",
                kinds
                    .iter()
                    .map(|k| k.kind.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        if !source_url_ok(&s.url) {
            bail!("{at}.url: https://<host> or http://<svc>.<ns>.svc only");
        }
        if s.webhook_secret_file.is_some() && (s.webhook_auth.is_none() || s.webhook_from.is_none())
        {
            bail!("{at}: webhook_secret_file needs webhook_auth and webhook_from");
        }
        if s.webhook_auth
            .as_deref()
            .is_some_and(|w| w != "hmac" && w != "bearer")
        {
            bail!("{at}.webhook_auth: hmac or bearer");
        }
        if s.webhook_auth.is_some() && !kind.webhook {
            bail!("{at}.webhook_auth: kind {} takes no webhook", s.kind);
        }
        if s.namespaces.as_ref().is_some_and(Vec::is_empty) {
            bail!("{at}.namespaces: omit it or name one namespace");
        }
        if let Some(h) = s.link_hosts.iter().find(|h| !host(h)) {
            bail!("{at}.link_hosts: {h:?} is not a host name (no scheme, port, path nor @)");
        }
        if kind.token && s.token_file.is_none() {
            bail!("{at}.token_file: required for {}", s.kind);
        }
    }
    Ok(Some(a))
}

/// How the pass attaches each source's alerts.
pub(super) fn settings(feature: &AlertsFeature) -> AlertsSettings {
    AlertsSettings {
        sources: feature
            .sources
            .iter()
            .map(|s| {
                (
                    s.id.clone(),
                    AttachRule {
                        kind: SourceKind::parse(&s.kind).unwrap_or(SourceKind::Plugin),
                        namespace_label: s.namespace_label.clone(),
                        component_label: s.component_label.clone(),
                        namespaces: s.namespaces.as_ref().map(|n| n.iter().cloned().collect()),
                        link_hosts: s.link_hosts.clone(),
                    },
                )
            })
            .collect(),
    }
}

/// Shortest secret accepted: a shorter one is a mistake, not a secret.
pub(super) const MIN_SECRET: usize = 8;

/// A secret file: UTF-8, trimmed, 8 bytes at least; `None` otherwise (the
/// cause is logged, never the content).
pub(super) fn read_secret(id: &str, what: &str, path: &str) -> Option<String> {
    let secret = std::fs::read(path)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| s.len() >= MIN_SECRET);
    if secret.is_none() {
        tracing::error!(source = id, what, "alert source secret unreadable");
    }
    secret
}

/// A source of the core or of a plugin (RFC 0020 §6.3).
pub(super) type Source = OpenAlertSource<HttpAlertSource>;

/// The sources' clients and their webhooks.
pub(super) type Sources = (Vec<(String, Arc<Source>)>, BTreeMap<String, Option<Hook>>);

/// One client per source, and its webhook (`None`: every call refused). A
/// source whose token cannot be read is disabled (`SecretUnreadable`), the
/// others run (decision 14); an unreadable webhook secret only closes that
/// webhook.
pub(super) fn sources(
    feature: &AlertsFeature,
    plugins: &[PluginChecks],
) -> anyhow::Result<Sources> {
    let mut out = Vec::new();
    let mut hooks = BTreeMap::new();
    for s in &feature.sources {
        let kind = SourceKind::parse(&s.kind).unwrap_or(SourceKind::Plugin);
        // An unreadable webhook secret closes the webhook only (every call
        // refused): the source is still read each pass (RFC 0019 §18).
        let hook = s
            .webhook_secret_file
            .as_deref()
            .and_then(|path| read_secret(&s.id, "webhook_secret_file", path))
            .map(|secret| Hook {
                auth: if s.webhook_auth.as_deref() == Some("hmac") {
                    HookAuth::Hmac
                } else {
                    HookAuth::Bearer
                },
                secret: secret.into_bytes(),
            });
        hooks.insert(s.id.clone(), hook);
        let token = match &s.token_file {
            Some(path) => match read_secret(&s.id, "token_file", path) {
                Some(t) => Some(t),
                None => {
                    let off = HttpAlertSource::disabled(kind);
                    out.push((s.id.clone(), Arc::new(OpenAlertSource::Core(off))));
                    continue;
                }
            },
            None => None,
        };
        if kind == SourceKind::Plugin {
            // The kind was checked against the enabled plugins' (`feature`).
            let source = plugins
                .iter()
                .find_map(|p| p.running.alert_source(&s.kind, &s.url, token.clone()))
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "features.alerts.sources[{}]: no plugin builds kind {}",
                        s.id,
                        s.kind
                    )
                })?;
            out.push((s.id.clone(), Arc::new(OpenAlertSource::Plugin(source))));
            continue;
        }
        let auth = match (kind, token) {
            (_, None) => Auth::None,
            (SourceKind::UptimeKuma, Some(t)) => Auth::BasicPassword(t),
            (_, Some(t)) => Auth::Bearer(t),
        };
        let client = HttpAlertSource::new(kind, &s.url, auth)
            .map_err(|e| anyhow::anyhow!("features.alerts.sources[{}]: {e}", s.id))?;
        out.push((s.id.clone(), Arc::new(OpenAlertSource::Core(client))));
    }
    Ok((out, hooks))
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use catalog_application::alerts::OpenAlertSource;

    const BASE: &str = r#"
[catalog]
resync_seconds = 600
public_namespace = "catalog-public"
unclaimed_namespace = "catalog-unclaimed"

[features.argocd]
enabled = true
namespace = "argocd"
url = "https://argo.weebo.poc"

[[forges]]
id = "forgejo"
kind = "forgejo"
base_url = "https://git.weebo.poc"
allowed_owners = ["batleforc-org"]

[features.operations]
enabled = true

[[features.operations.links]]
title = "Supervision"
url = "https://cs.weebo.poc/?s={component}"

[features.alerts]
enabled = true
"#;

    const AM: &str = r#"
[[features.alerts.sources]]
id = "am"
kind = "alertmanager"
url = "http://alertmanager.monitoring.svc:9093"
token_file = "/run/secrets/alerts/am"
link_hosts = ["alertmanager.weebo.poc"]
"#;

    fn error(extra: &str) -> String {
        parse(&format!("{BASE}{extra}")).unwrap_err().to_string()
    }

    #[test]
    fn the_documented_source_parses() {
        let (config, _) = parse(&format!("{BASE}{AM}")).unwrap();
        let f = super::feature(&config).unwrap().unwrap();
        let s = super::settings(f);
        assert_eq!(s.sources[0].0, "am");
        assert_eq!(s.sources[0].1.component_label, "service");
        assert!(s.sources[0].1.namespaces.is_none());
    }

    /// RFC 0019 §4.3: each refusal, with its message.
    #[test]
    fn alerts_are_closed_at_start() {
        assert_eq!(
            error(&AM.replace(
                "http://alertmanager.monitoring.svc:9093",
                "http://alertmanager.weebo.poc"
            )),
            "features.alerts.sources[am].url: https://<host> or http://<svc>.<ns>.svc only"
        );
        assert_eq!(
            error(&AM.replace("id = \"am\"", "id = \"AM\"")),
            "features.alerts.sources[0].id: must match ^[a-z][a-z0-9-]{0,30}$ and be unique"
        );
        assert_eq!(
            error(&format!("{AM}{AM}")),
            "features.alerts.sources[1].id: must match ^[a-z][a-z0-9-]{0,30}$ and be unique"
        );
        let nine: String = (0..9)
            .map(|i| AM.replace("id = \"am\"", &format!("id = \"am{i}\"")))
            .collect();
        assert_eq!(error(&nine), "features.alerts.sources: 8 at most");
        assert_eq!(
            error(&AM.replace("alertmanager\"\nurl", "nagios\"\nurl")),
            "features.alerts.sources[am].kind: one of alertmanager, grafana, gatus, uptime-kuma"
        );
        assert_eq!(
            error(&AM.replace("alertmanager\"\nurl", "clickstack\"\nurl")),
            "features.alerts.sources[am].kind: clickstack has no adapter yet (RFC 0019 decision 6)"
        );
        assert_eq!(
            error(&format!("{AM}webhook_secret_file = \"/x\"\n")),
            "features.alerts.sources[am]: webhook_secret_file needs webhook_auth and webhook_from"
        );
        assert_eq!(
            error(&format!("{AM}namespaces = []\n")),
            "features.alerts.sources[am].namespaces: omit it or name one namespace"
        );
        // An empty entry, or a URL where a host name is due, names `link_hosts`.
        for bad in [
            "",
            "https://alertmanager.weebo.poc",
            "am.weebo.poc:443",
            "x@am.weebo.poc",
        ] {
            assert_eq!(
                error(&AM.replace("\"alertmanager.weebo.poc\"]", &format!("{bad:?}]"))),
                format!(
                    "features.alerts.sources[am].link_hosts: {bad:?} is not a host name (no scheme, port, path nor @)"
                )
            );
        }
        assert_eq!(
            error(&AM.replace("token_file = \"/run/secrets/alerts/am\"\n", "")),
            "features.alerts.sources[am].token_file: required for alertmanager"
        );
        let without_ops = format!("{BASE}{AM}").replace(
            "[features.operations]\nenabled = true",
            "[features.operations]\nenabled = false",
        );
        assert_eq!(
            parse(&without_ops).unwrap_err().to_string(),
            "features.alerts needs features.operations"
        );
        assert!(parse(&format!("{BASE}{AM}typo = 1\n")).is_err());
        // Gatus needs no token.
        let gatus = AM
            .replace("alertmanager\"\nurl", "gatus\"\nurl")
            .replace("token_file = \"/run/secrets/alerts/am\"\n", "");
        assert!(parse(&format!("{BASE}{gatus}")).is_ok());
    }

    const CHART: &[&str] = &[
        "operator.forges[0].id=forgejo",
        "operator.forges[0].baseUrl=https://git.weebo.poc",
        "operator.forges[0].allowedOwners={batleforc-org}",
        "operator.operations.enabled=true",
        "operator.alerts.enabled=true",
        "operator.alerts.sources[0].id=am",
        "operator.alerts.sources[0].kind=alertmanager",
        "operator.alerts.sources[0].url=http://alertmanager.monitoring.svc:9093",
        "operator.alerts.sources[0].linkHosts={alertmanager.weebo.poc}",
        "operator.alerts.sources[1].id=gatus",
        "operator.alerts.sources[1].kind=gatus",
        "operator.alerts.sources[1].url=https://status.weebo.poc:8443",
        "operator.alerts.sources[1].namespaces={team-weebo}",
    ];

    fn named<'a>(
        objects: &'a [kube::api::DynamicObject],
        kind: &str,
        name: &str,
    ) -> &'a serde_json::Value {
        &objects
            .iter()
            .find(|o| {
                o.types.as_ref().is_some_and(|t| t.kind == kind)
                    && o.metadata.name.as_deref() == Some(name)
            })
            .unwrap()
            .data
    }

    /// The chart renders a config that parses, and mounts the secret.
    #[test]
    fn the_chart_renders_the_alert_sources() {
        let objects = testkit::chart::render(CHART).unwrap();
        let toml = named(&objects, "ConfigMap", "catalog-operator-config")
            .pointer("/data/config.toml")
            .and_then(serde_json::Value::as_str)
            .unwrap()
            .to_owned();
        let (config, _) = parse(&toml).unwrap();
        let s = super::settings(super::feature(&config).unwrap().unwrap());
        assert_eq!(s.sources.len(), 2);
        assert_eq!(s.sources[0].1.link_hosts, ["alertmanager.weebo.poc"]);
        assert!(toml.contains("token_file = \"/run/secrets/alerts/am\""));
        assert!(
            !toml.contains("/run/secrets/alerts/gatus"),
            "gatus needs no token"
        );
        let pod = named(&objects, "Deployment", "catalog-operator").to_string();
        assert!(pod.contains("/run/secrets/alerts"), "{pod}");
    }

    /// T9, §6.2: one egress rule per source, `toEndpoints` for `*.svc`,
    /// `toFQDNs` on the host without its port, and the port.
    #[test]
    fn alert_egress_per_source() {
        let objects = testkit::chart::render(CHART).unwrap();
        let egress = named(&objects, "CiliumNetworkPolicy", "catalog-operator")
            .pointer("/spec/egress")
            .unwrap()
            .clone();
        let rules = egress.as_array().unwrap();
        assert!(
            rules.iter().any(|r| {
                r.pointer("/toEndpoints/0/matchLabels/k8s:io.kubernetes.pod.namespace")
                    == Some(&serde_json::json!("monitoring"))
                    && r.pointer("/toPorts/0/ports/0/port") == Some(&serde_json::json!("9093"))
            }),
            "{egress}"
        );
        assert!(
            rules.iter().any(|r| {
                r.pointer("/toFQDNs/0/matchName") == Some(&serde_json::json!("status.weebo.poc"))
                    && r.pointer("/toPorts/0/ports/0/port") == Some(&serde_json::json!("8443"))
            }),
            "{egress}"
        );
        // Off: no rule, no mount.
        let off = testkit::chart::render(&CHART[..4]).unwrap();
        let egress = named(&off, "CiliumNetworkPolicy", "catalog-operator").to_string();
        assert!(!egress.contains("monitoring") && !egress.contains("status.weebo.poc"));
    }

    /// Phase 3, T1: a webhook needs `webhookFrom` (the render fails
    /// without it); with it, the listener, its Service and one ingress
    /// rule from that namespace on that port only.
    #[test]
    fn webhook_ingress_needs_webhook_from() {
        let mut sets = CHART.to_vec();
        sets.push("operator.alerts.sources[0].webhookAuth=bearer");
        let err = testkit::chart::render(&sets).unwrap_err().to_string();
        assert!(
            err.contains("webhookFrom is required with webhookAuth"),
            "{err}"
        );
        sets.push("operator.alerts.sources[0].webhookFrom=monitoring");
        let objects = testkit::chart::render(&sets).unwrap();
        let toml = named(&objects, "ConfigMap", "catalog-operator-config")
            .pointer("/data/config.toml")
            .and_then(serde_json::Value::as_str)
            .unwrap()
            .to_owned();
        let (config, _) = parse(&toml).unwrap();
        let f = super::feature(&config).unwrap().unwrap();
        assert_eq!(f.webhook_listen.map(|a| a.port()), Some(8090));
        assert!(toml.contains("webhook_secret_file = \"/run/secrets/alerts/am-webhook\""));
        let ingress = named(&objects, "CiliumNetworkPolicy", "catalog-operator")
            .pointer("/spec/ingress")
            .unwrap()
            .clone();
        assert!(
            ingress.as_array().unwrap().iter().any(|r| {
                r.pointer("/fromEndpoints/0/matchLabels/k8s:io.kubernetes.pod.namespace")
                    == Some(&serde_json::json!("monitoring"))
                    && r.pointer("/toPorts/0/ports/0/port") == Some(&serde_json::json!("8090"))
            }),
            "{ingress}"
        );
        let svc = named(&objects, "Service", "catalog-operator-hooks");
        assert_eq!(
            svc.pointer("/spec/type"),
            Some(&serde_json::json!("ClusterIP"))
        );
        // No webhook: no listener, no Service, no ingress rule.
        let off = testkit::chart::render(CHART).unwrap();
        assert!(
            !off.iter()
                .any(|o| o.metadata.name.as_deref() == Some("catalog-operator-hooks"))
        );
    }

    /// Decision 14: an unreadable token disables its source only.
    #[test]
    fn an_unreadable_secret_disables_its_source() {
        let (config, _) = parse(&format!("{BASE}{AM}")).unwrap();
        let f = super::feature(&config).unwrap().unwrap();
        let (s, hooks) = super::sources(f, &[]).unwrap();
        assert_eq!(s.len(), 1);
        assert!(
            hooks["am"].is_none(),
            "no webhook secret: every call refused"
        );
        assert_eq!(super::read_secret("am", "token_file", "/nonexistent"), None);
    }

    /// RFC 0019 §18: an unreadable webhook secret closes the webhook only;
    /// the source is still read each pass.
    #[test]
    fn an_unreadable_webhook_secret_closes_the_webhook_only() {
        let token = std::env::temp_dir().join(format!("am-token-{}", std::process::id()));
        std::fs::write(&token, "a-readable-token-of-enough-length-0123456789").unwrap();
        let extra = format!(
            r#"
[[features.alerts.sources]]
id = "am"
kind = "alertmanager"
url = "http://alertmanager.monitoring.svc:9093"
token_file = "{}"
webhook_secret_file = "/nonexistent/am-webhook"
webhook_auth = "bearer"
webhook_from = "monitoring"
"#,
            token.display()
        );
        let (config, _) = parse(&format!("{BASE}{extra}")).unwrap();
        let f = super::feature(&config).unwrap().unwrap();
        let (s, hooks) = super::sources(f, &[]).unwrap();
        assert_eq!(s.len(), 1);
        assert!(
            matches!(&*s[0].1, OpenAlertSource::Core(c) if !c.is_disabled()),
            "the source is still read"
        );
        assert!(hooks["am"].is_none(), "the webhook refuses every call");
        std::fs::remove_file(token).unwrap();
    }
}
