//! `portal` (RFC 0007 §6.3).
//! - `portal [--config <file.toml>]` (default `/etc/portal/config.toml`)
//! - `portal dump-spec`: the OpenAPI spec on stdout (`task recu`).

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum_extra::extract::cookie::Key;
use portal_auth::{ForgejoOAuth, ForgejoOAuthConfig, Oidc, OidcConfig, Secret};
use portal_http::config::{self, Config};
use portal_http::relay::TokenClients;
use portal_http::{AppState, CLONE_CHECKS_PER_MINUTE, PER_MINUTE, RateLimiter};

const DEFAULT_CONFIG: &str = "/etc/portal/config.toml";
const KEYS_REFRESH: Duration = Duration::from_secs(600);
const DISCOVERY_RETRY: Duration = Duration::from_secs(5);

/// kube links rustls's `ring` provider and reqwest `aws-lc-rs`; with both,
/// rustls refuses to choose and the first TLS client panics. Called first.
fn install_tls_provider() {
    // Err means a provider is already installed: nothing to do.
    drop(rustls::crypto::aws_lc_rs::default_provider().install_default());
}

fn main() -> ExitCode {
    install_tls_provider();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config_path = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["dump-spec"] => {
            return match portal_http::openapi_spec().to_pretty_json() {
                Ok(json) => {
                    println!("{json}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("serializing the OpenAPI spec: {e}");
                    ExitCode::FAILURE
                }
            };
        }
        ["--config", path] => (*path).to_owned(),
        [] => DEFAULT_CONFIG.to_owned(),
        _ => {
            eprintln!("usage: portal [--config <file.toml>] | portal dump-spec");
            return ExitCode::from(2);
        }
    };
    // Logs (JSON with LOG_FORMAT=json), OTLP and the Prometheus registry.
    let telemetry = match weebo_kit_runtime::telemetry::init("portal") {
        Ok(t) => t,
        Err(e) => {
            eprintln!("telemetry: {e}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            tracing::error!(error = %e, "tokio runtime");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(async {
        // On WEEBO_METRICS_ADDR, a port of its own: never behind the ingress.
        telemetry
            .serve_metrics()
            .await
            .map_err(|e| format!("metrics: {e}"))?;
        run(&config_path).await
    });
    let code = match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "portal failed");
            ExitCode::FAILURE
        }
    };
    telemetry.shutdown();
    code
}

fn read(path: &std::path::Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("reading {}: {e}", path.display()))
}

async fn run(config_path: &str) -> Result<(), String> {
    let text =
        std::fs::read_to_string(config_path).map_err(|e| format!("reading {config_path}: {e}"))?;
    let mut config: Config = config::parse(&text).map_err(|e| e.to_string())?;
    // At least 64 bytes (RFC 0007 §4.3): no forgeable session.
    let key = Key::try_from(read(&config.auth.session_key_file)?.as_slice())
        .map_err(|_| "the session key must hold at least 64 bytes".to_owned())?;
    let secret = String::from_utf8(read(&config.auth.client_secret_file)?)
        .map_err(|_| "the client secret is not UTF-8".to_owned())?;
    let secret = secret.trim().to_owned();
    if secret.is_empty() {
        return Err("the client secret is empty".into());
    }
    let ca_pem = config.auth.ca_file.as_deref().map(read).transpose()?;
    if let Some(d) = &config.features.daily {
        for file in portal_http::routes::daily::heavy_or_missing(d) {
            tracing::warn!(file, "meme of the day missing or over 300 KiB");
        }
    }
    let dashboard =
        portal_http::dashboard::Dashboard::from_config(config.features.dashboard.as_ref())
            .map_err(|e| e.to_string())?
            .map(Arc::new);
    let public_url = config.server.public_url.trim_end_matches('/').to_owned();
    let self_service = match config.features.self_service.take().filter(|s| s.enabled) {
        None => None,
        Some(s) => {
            // RFC 0010 §4.1: phase 2's client reads its files at each use;
            // they may be missing (the button is then disabled).
            let oauth = match (
                s.open_pull_requests,
                &s.oauth_client_id_file,
                &s.oauth_client_secret_file,
            ) {
                (true, Some(id), Some(secret)) => Some(
                    ForgejoOAuth::new(ForgejoOAuthConfig {
                        forge_url: s.forge_url.clone(),
                        redirect_uri: format!("{public_url}/auth/forgejo/callback"),
                        client_id_file: id.clone(),
                        client_secret_file: secret.clone(),
                        ca_pem: ca_pem.clone(),
                    })
                    .map_err(|e| e.to_string())?,
                ),
                _ => None,
            };
            tracing::info!(
                open_pull_requests = oauth.is_some(),
                "self_service enabled, offers read from the SelfServiceOffers"
            );
            let rules = portal_http::routes::self_service::offer_rules(&config.plugins)?;
            let ss = portal_http::routes::self_service::SelfService::new(s, &public_url)
                .with_rules(rules);
            Some(Arc::new(match oauth {
                Some(o) => ss.with_forge(o),
                None => ss,
            }))
        }
    };
    let api_url = config
        .kube
        .api_url
        .parse()
        .map_err(|_| "kube.api_url is not a URL".to_owned())?;

    // Probes first: red until the issuer is known (RFC 0007 §10.2).
    let ready = Arc::new(AtomicBool::new(false));
    let health = axum::Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route(
            "/readyz",
            get(|State(ready): State<Arc<AtomicBool>>| async move {
                if ready.load(Ordering::Relaxed) {
                    (StatusCode::OK, "ok")
                } else {
                    (StatusCode::SERVICE_UNAVAILABLE, "issuer not reached")
                }
            }),
        )
        .with_state(ready.clone());
    let health_listener = tokio::net::TcpListener::bind(config.server.health_listen)
        .await
        .map_err(|e| format!("binding {}: {e}", config.server.health_listen))?;
    tokio::spawn(async move {
        if let Err(e) = axum::serve(health_listener, health).await {
            tracing::error!(error = %e, "health server stopped");
        }
    });

    let redirect_uri = format!(
        "{}/auth/callback",
        config.server.public_url.trim_end_matches('/')
    );
    let oidc = loop {
        let attempt = Oidc::discover(OidcConfig {
            issuer: config.auth.issuer.clone(),
            client_id: config.auth.client_id.clone(),
            client_secret: Secret::new(secret.clone()),
            redirect_uri: redirect_uri.clone(),
            audience: config.auth.kube_audience.clone(),
            ca_pem: ca_pem.clone(),
        })
        .await;
        match attempt {
            Ok(oidc) => break Arc::new(oidc),
            Err(e) => {
                tracing::warn!(reason = %e, "issuer not reached, retrying");
                tokio::time::sleep(DISCOVERY_RETRY).await;
            }
        }
    };
    ready.store(true, Ordering::Relaxed);
    let refresher = oidc.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(KEYS_REFRESH).await;
            if let Err(e) = refresher.refresh_keys().await {
                tracing::warn!(reason = %e, "refreshing the issuer keys");
            }
        }
    });

    let plugins = portal_http::routes::panels::enabled_plugins(&config.plugins)?;
    for p in plugins.iter() {
        tracing::info!(plugin = %p.id, "plugin enabled");
    }
    let state = AppState {
        oidc,
        clients: Arc::new(TokenClients {
            api_url,
            ca_file: config.kube.ca_file.clone(),
        }),
        key,
        public_namespace: config.catalog.public_namespace.clone(),
        limiter: Arc::new(RateLimiter::per_minute(PER_MINUTE)),
        clone_limiter: Arc::new(RateLimiter::per_minute(CLONE_CHECKS_PER_MINUTE)),
        dashboard,
        show_eol: config.catalog.show_eol,
        platform_namespace: config.catalog.platform_namespace.clone(),
        daily: config.features.daily.map(Arc::new),
        self_service,
        plugins: Arc::new(plugins),
    };
    let app = portal_http::app(state, config.server.static_dir.as_deref());
    let listener = tokio::net::TcpListener::bind(config.server.listen)
        .await
        .map_err(|e| format!("binding {}: {e}", config.server.listen))?;
    tracing::info!(listen = %config.server.listen, "portal listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(terminated())
    .await
    .map_err(|e| e.to_string())
}

/// SIGTERM (a rollout) or SIGINT: PID 1 in its container ignores them
/// without a handler.
async fn terminated() {
    use tokio::signal::unix::{SignalKind, signal};
    match (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) {
        (Ok(mut term), Ok(mut int)) => {
            tokio::select! {
                _ = term.recv() => {}
                _ = int.recv() => {}
            }
        }
        _ => {
            tracing::warn!("no signal handler: the portal stops only when killed");
            std::future::pending::<()>().await;
        }
    }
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
}
