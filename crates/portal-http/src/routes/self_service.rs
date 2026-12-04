//! `/api/v1/self-service` (RFC 0010): the offers a viewer's teams may ask
//! for, and the object of one offer, built and validated by the server
//! (§4.4). Every read uses the viewer's token: the offers through
//! `catalog-selfservice-reader`, the team through a listing of its
//! namespace (threat T2). Each offer read is checked again against §4.3
//! (threat T13). `render` and `pull-requests` sit behind an origin guard
//! (T7), 30 and 6 calls per minute per user.
//!
//! Phase 2 (§4.2, §5.2): `pull-requests` validates, sets the flow cookie
//! and hands the Forgejo authorization URL to the browser; the callback
//! `/auth/forgejo/callback` checks `state`, `sub` and PKCE, exchanges the
//! code, refuses admins and another login, checks the team and the offer
//! again, renders again, and makes the two writes under the person's
//! token, then drops it. It always ends in a redirect.
//!
//! RFC 0012: a path is a list of offers filled by one form. `paths/render`
//! and `paths/pull-requests` pass the same guards, then each step goes
//! through the offer's own `render`, unchanged: all or nothing, one pull
//! request with one commit.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex, Once};
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::PrivateCookieJar;
use catalog_api::self_service::{FieldType, SOURCE_SELF_SERVICE, reason};
use catalog_api::{CatalogIndex, STALE_AFTER_RESYNCS, SelfServiceOffer};
use catalog_domain::paths::{PathSpec, fed_by, step_values};
use catalog_domain::self_service::{
    Compiled, FieldError, behavior_of, build_object, check_offer, compile, dns_label, file_name,
    schema_errors, set_server, to_yaml,
};
use catalog_plugins::{OfferBehavior, ServerValue};
use jiff::{SignedDuration, Timestamp};
use kube::ResourceExt;
use portal_auth::{ForgeAuthError, ForgejoOAuth, Viewer};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::AppState;
use crate::config::SelfServiceConfig;
use crate::error::{ApiError, ErrorBody};
use crate::forge::{ForgeClient, ForgeError, Publication, PublishError, Published, fenced};
use crate::limit::RateLimiter;
use crate::relay::KubeClient;
use crate::routes::api::read_index;
use crate::routes::auth::MAX_PARAM;
use crate::routes::projects::client;
use crate::routes::teams::namespace_of;
use crate::session::{
    MAX_COOKIE_BYTES, forge_cookie, forge_cookie_name, forge_removal, set_cookie_len, viewer_of,
};

/// `render`, per user (RFC 0010 §4.4).
pub const RENDERS_PER_MINUTE: u32 = 30;
/// `pull-requests`, per user (RFC 0010 §4.4).
pub const PULL_REQUESTS_PER_MINUTE: u32 = 6;
/// The callback's own route timeout (§6.2); the global 10 s is not applied
/// to it (`lib.rs`).
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(30);
/// Callbacks at once (§6.2).
const CALLBACKS_AT_ONCE: usize = 8;
pub const CALLBACK_PATH: &str = "/auth/forgejo/callback";
/// Team namespaces probed for one page of offers.
// shortcut: one sequential list per candidate team on every page, no cache
// (two teams today); cache per viewer for a minute if the teams grow.
const MAX_PROBES: usize = 64;
/// Compiled validators kept (one per offer and CRD version).
const MAX_VALIDATORS: usize = 64;

/// RFC 0012 §10.1: the flows that reached the callback, by offer or path
/// id (configuration, never a person or a project name, T7) and outcome.
/// Built at the first callback, once the meter provider is installed.
static PULL_REQUESTS: LazyLock<opentelemetry::metrics::Counter<u64>> = LazyLock::new(|| {
    opentelemetry::global::meter("portal")
        .u64_counter("weebo_portal_selfservice_pull_requests")
        .with_description("Self-service flows back from Forgejo, by offer or path and outcome")
        .build()
});

/// `[features.self_service]` and what it holds in memory: the render
/// limiter and the validators compiled from each offer's schema, by
/// `crdVersion` (RFC 0010 §6.2).
pub struct SelfService {
    pub config: SelfServiceConfig,
    /// `server.public_url`: the only `Origin` `render` accepts.
    pub public_url: String,
    limiter: RateLimiter,
    validators: Mutex<HashMap<String, (String, Arc<Compiled>)>>,
    /// Phase 2, when `open_pull_requests` is on.
    forge: Option<ForgeSide>,
    /// RFC 0020 §6.7: the offer rules of the enabled plugins.
    rules: Vec<OfferRule>,
}

/// An offer rule of an enabled plugin (RFC 0020 §6.7).
pub struct OfferRule {
    /// `<plugin>.<rule>`, as an offer's `behavior` names it.
    pub key: String,
    /// The only kind of offer it applies to.
    pub group: String,
    pub kind: String,
    pub behavior: &'static dyn OfferBehavior,
}

/// The offer rules of the plugins `[plugins.*]` turns on.
pub fn offer_rules(
    config: &BTreeMap<String, crate::routes::panels::PluginOn>,
) -> Result<Vec<OfferRule>, String> {
    let registry = catalog_plugins::PLUGINS;
    let manifests = catalog_plugins::manifests(registry).map_err(|e| e.to_string())?;
    let mut rules = Vec::new();
    for (p, m) in registry.iter().zip(manifests) {
        if !config.get(&m.id).is_some_and(|o| o.enabled) {
            continue;
        }
        for o in &m.provides.offers {
            let behavior = p
                .offer_behavior(&o.id)
                .ok_or_else(|| format!("plugins.{}: offer rule {} has no code", m.id, o.id))?;
            rules.push(OfferRule {
                key: format!("{}.{}", m.id, o.id),
                group: o.group.clone(),
                kind: o.kind.clone(),
                behavior,
            });
        }
    }
    Ok(rules)
}

/// Phase 2: the OAuth2 client, the write client, their limits.
struct ForgeSide {
    oauth: ForgejoOAuth,
    client: ForgeClient,
    limiter: RateLimiter,
    callbacks: tokio::sync::Semaphore,
}

impl SelfService {
    pub fn new(config: SelfServiceConfig, public_url: &str) -> Self {
        Self {
            config,
            public_url: public_url.trim_end_matches('/').to_owned(),
            limiter: RateLimiter::per_minute(RENDERS_PER_MINUTE),
            validators: Mutex::default(),
            forge: None,
            rules: Vec::new(),
        }
    }

    /// The offer rules the portal applies (RFC 0020 §6.7).
    #[must_use]
    pub fn with_rules(mut self, rules: Vec<OfferRule>) -> Self {
        self.rules = rules;
        self
    }

    /// Phase 2 on: the pull request is opened under the person's identity.
    #[must_use]
    pub fn with_forge(mut self, oauth: ForgejoOAuth) -> Self {
        self.forge = Some(ForgeSide {
            client: ForgeClient::new(oauth.http().clone(), &self.config.forge_url),
            oauth,
            limiter: RateLimiter::per_minute(PULL_REQUESTS_PER_MINUTE),
            callbacks: tokio::sync::Semaphore::new(CALLBACKS_AT_ONCE),
        });
        self
    }

    /// The validator of `offer` at `version`, compiled once.
    fn validator(
        &self,
        offer: &str,
        version: &str,
        schema: &serde_json::Value,
    ) -> Result<Arc<Compiled>, String> {
        let mut cache = match self.validators.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some((v, c)) = cache.get(offer)
            && v == version
        {
            return Ok(c.clone());
        }
        let compiled = Arc::new(compile(schema)?);
        if cache.len() >= MAX_VALIDATORS && !cache.contains_key(offer) {
            cache.clear();
        }
        cache.insert(offer.to_owned(), (version.to_owned(), compiled.clone()));
        Ok(compiled)
    }

    fn path(&self, id: &str) -> Option<&PathSpec> {
        self.config.paths.iter().find(|p| p.id == id)
    }

    /// `{team}/platform` for `team`.
    fn team_repo(&self, team: &str) -> String {
        self.config.team_repo.replace("{team}", team)
    }
}

/// The team repository of one of the viewer's teams.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TeamRepoState {
    pub team: String,
    /// `owner/repo` on the forge.
    pub repo: String,
    /// Whether its branch is protected; `null`: no answer. Until it is
    /// `true`, no link to Forgejo is given (RFC 0010 §4.2, decision 14).
    pub protected: Option<bool>,
}

/// One field of an offer's form.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FieldView {
    pub path: String,
    pub label: String,
    /// `dns-label`, `slug`, `enum`, `int`, `text`, `bool`.
    #[serde(rename = "type")]
    pub type_: String,
    pub required: bool,
    pub values: Vec<String>,
    pub default: Option<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    /// `{team}` or `{team}-*`: the name must be the team's or start with it.
    pub names: Vec<String>,
    /// Filled from that other field by the server: not shown.
    pub same_as: Option<String>,
}

/// An offer for one of the viewer's teams.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OfferTeamState {
    pub team: String,
    pub open: bool,
    /// `Open`, `NotInAppProject`, `CrdMissing`, `DeniedByPolicy`,
    /// `Unknown`, `InvalidOffer`.
    pub reason: String,
}

#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OfferView {
    pub id: String,
    pub title: String,
    pub group: String,
    pub kind: String,
    pub fields: Vec<FieldView>,
    /// One row per team of the viewer, in their order.
    pub teams: Vec<OfferTeamState>,
}

/// A path for one of the viewer's teams: open when every step is.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PathTeamState {
    pub team: String,
    pub open: bool,
    /// The first closed step's reason; `UnknownOffer`: no such offer in
    /// the cluster; `InvalidPath`: the id is an offer's too.
    pub reason: String,
    /// The offer of the step that closes the path.
    pub step: Option<String>,
}

/// A path (RFC 0012): offers filled by one form, one pull request.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PathView {
    pub id: String,
    pub title: String,
    /// `path` is the field's id.
    pub fields: Vec<FieldView>,
    /// The offers' ids, in order.
    pub steps: Vec<String>,
    pub teams: Vec<PathTeamState>,
}

#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SelfServicePage {
    /// The teams whose namespace the viewer reads, sorted. Empty: none.
    pub teams: Vec<String>,
    /// More teams than one page probes (64).
    pub truncated: bool,
    /// The offers pass has not run for three resyncs: every offer is
    /// `Unknown`, closed (RFC 0010 §4.3).
    pub stale: bool,
    pub team_repos: Vec<TeamRepoState>,
    pub offers: Vec<OfferView>,
    /// RFC 0012; empty: none configured.
    pub paths: Vec<PathView>,
    /// `forge_url`: the pull request's link is built on it only (T15).
    pub forge_url: String,
    /// Phase 2; `null`: off, no button.
    pub pull_requests: Option<PullRequestsState>,
    /// The session's `preferred_username`: the only Forgejo account phase
    /// 2 accepts (decision 16).
    pub login: Option<String>,
}

/// Whether « Ouvrir la pull request » can be used (RFC 0010 §4.1).
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestsState {
    /// False: the OAuth2 client's files are missing, the button is
    /// disabled with its reason.
    pub ready: bool,
}

fn kind_name(t: FieldType) -> &'static str {
    match t {
        FieldType::DnsLabel => "dns-label",
        FieldType::Slug => "slug",
        FieldType::Enum => "enum",
        FieldType::Int => "int",
        FieldType::Text => "text",
        FieldType::Bool => "bool",
    }
}

/// The offers pass beat less than three resyncs ago.
fn fresh(index: Option<&CatalogIndex>, now: Timestamp) -> bool {
    index.is_some_and(|i| {
        let resync = i64::try_from(i.resync_seconds).unwrap_or(i64::MAX);
        let max = SignedDuration::from_secs(resync.saturating_mul(STALE_AFTER_RESYNCS));
        i.beat_within(SOURCE_SELF_SERVICE, now, max)
    })
}

/// The state of `offer` for `team`, as the portal judges it: the operator's
/// row, unless the offer breaks §4.3 (threat T13), is not `Ready`, asks the
/// server for a field no enabled rule sets (RFC 0020 §6.7), or the pass is
/// stale.
fn state_of(o: &SelfServiceOffer, team: &str, fresh: bool, rules: &[OfferRule]) -> (bool, String) {
    let ready = o
        .status
        .as_ref()
        .and_then(|s| s.conditions.iter().find(|c| c.type_ == catalog_api::READY))
        .is_some_and(|c| c.status == "True");
    if check_offer(&o.spec).is_err()
        || !ready
        || rule_of(&o.spec, rules).is_err()
        || o.name_any() != o.spec.id
    {
        return (false, reason::INVALID_OFFER.to_owned());
    }
    if !fresh {
        return (false, reason::UNKNOWN.to_owned());
    }
    o.status
        .as_ref()
        .and_then(|s| s.teams.iter().find(|t| t.team == team))
        .map_or_else(
            || (false, reason::UNKNOWN.to_owned()),
            |t| (t.open, t.reason.clone()),
        )
}

/// The rule that sets the offer's `server_set`: none when it is empty;
/// `Err` when it names a rule the portal does not enable, of another kind,
/// or paths the rule does not set.
fn rule_of<'a>(
    o: &catalog_api::self_service::SelfServiceOfferSpec,
    rules: &'a [OfferRule],
) -> Result<Option<&'a OfferRule>, ()> {
    let Some(key) = behavior_of(o) else {
        return if o.server_set.is_empty() {
            Ok(None)
        } else {
            Err(())
        };
    };
    let rule = rules
        .iter()
        .find(|r| r.key == key && r.group == o.kind.group && r.kind == o.kind.kind)
        .ok_or(())?;
    let mut want: Vec<&str> = rule.behavior.server_set().iter().map(|(p, _)| *p).collect();
    let mut got: Vec<&str> = o.server_set.iter().map(String::as_str).collect();
    want.sort_unstable();
    got.sort_unstable();
    if want == got { Ok(Some(rule)) } else { Err(()) }
}

fn protected_of(offers: &[SelfServiceOffer], team: &str) -> Option<bool> {
    offers
        .iter()
        .filter_map(|o| o.status.as_ref())
        .flat_map(|s| s.teams.iter())
        .find(|t| t.team == team)
        .and_then(|t| t.team_repo.protected)
}

/// RFC 0012 §4.2: a path is open for a team when every step is; else the
/// first closed step and its reason.
fn path_state(
    p: &PathSpec,
    offers: &[SelfServiceOffer],
    team: &str,
    fresh: bool,
    rules: &[OfferRule],
) -> (bool, String, Option<String>) {
    if offers.iter().any(|o| o.spec.id == p.id) {
        return (false, "InvalidPath".to_owned(), None);
    }
    for step in &p.steps {
        let Some(o) = offers.iter().find(|o| o.spec.id == step.offer) else {
            static WARNED: Once = Once::new();
            WARNED.call_once(|| {
                tracing::warn!(path = p.id, offer = step.offer, "path step names no offer");
            });
            return (false, "UnknownOffer".to_owned(), Some(step.offer.clone()));
        };
        let (open, why) = state_of(o, team, fresh, rules);
        if !open {
            return (false, why, Some(step.offer.clone()));
        }
    }
    (true, reason::OPEN.to_owned(), None)
}

fn self_service(state: &AppState) -> Result<&SelfService, ApiError> {
    state.self_service.as_deref().ok_or(ApiError::NotFound)
}

/// The offers of the viewer's teams, open or closed with their reason
#[utoipa::path(
    get,
    path = "/self-service/offers",
    tag = "self-service",
    responses(
        (status = 200, description = "The offers, per team of the viewer", body = SelfServicePage),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 404, description = "Self-service is off", body = ErrorBody),
        (status = 503, description = "The apiserver does not answer", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub async fn list_offers(
    State(state): State<AppState>,
    viewer: Viewer,
) -> Result<Json<SelfServicePage>, ApiError> {
    let ss = self_service(&state)?;
    let client = client(&state, &viewer)?;
    let offers = match client.list_offers().await {
        Ok(l) => l.items,
        Err(e) => match ApiError::from_kube(&e) {
            ApiError::NotFound => Vec::new(),
            other => return Err(other),
        },
    };
    let candidates: BTreeSet<String> = offers
        .iter()
        .filter_map(|o| o.status.as_ref())
        .flat_map(|s| s.teams.iter().map(|t| t.team.clone()))
        .filter(|t| dns_label(t))
        .collect();
    let truncated = candidates.len() > MAX_PROBES;
    let mut teams = Vec::new();
    for t in candidates.into_iter().take(MAX_PROBES) {
        match client.reads_team(&namespace_of(&t)).await {
            Ok(()) => teams.push(t),
            Err(e) => match ApiError::from_kube(&e) {
                ApiError::NotFound => {}
                other => return Err(other),
            },
        }
    }
    let index = read_index(&client, &state.public_namespace).await;
    let fresh = fresh(index.as_ref(), Timestamp::now());
    let views = offers
        .iter()
        .map(|o| OfferView {
            id: o.spec.id.clone(),
            title: o.spec.title.clone(),
            group: o.spec.kind.group.clone(),
            kind: o.spec.kind.kind.clone(),
            fields: o
                .spec
                .fields
                .iter()
                .map(|f| FieldView {
                    path: f.path.clone(),
                    label: f.label.clone(),
                    type_: kind_name(f.type_).to_owned(),
                    required: f.required,
                    values: f.values.clone(),
                    default: f.default.clone(),
                    min: f.min,
                    max: f.max,
                    names: f.names.clone(),
                    same_as: f.same_as.clone(),
                })
                .collect(),
            teams: teams
                .iter()
                .map(|t| {
                    let (open, reason) = state_of(o, t, fresh, &ss.rules);
                    OfferTeamState {
                        team: t.clone(),
                        open,
                        reason,
                    }
                })
                .collect(),
        })
        .collect();
    let paths = ss
        .config
        .paths
        .iter()
        .map(|p| PathView {
            id: p.id.clone(),
            title: p.title.clone(),
            fields: p
                .fields
                .iter()
                .map(|f| FieldView {
                    path: f.id.clone(),
                    label: f.label.clone(),
                    type_: kind_name(f.type_).to_owned(),
                    required: f.required,
                    values: f.values.clone(),
                    default: f.default.clone(),
                    min: None,
                    max: None,
                    names: f.names.clone(),
                    same_as: None,
                })
                .collect(),
            steps: p.steps.iter().map(|s| s.offer.clone()).collect(),
            teams: teams
                .iter()
                .map(|t| {
                    let (open, reason, step) = path_state(p, &offers, t, fresh, &ss.rules);
                    PathTeamState {
                        team: t.clone(),
                        open,
                        reason,
                        step,
                    }
                })
                .collect(),
        })
        .collect();
    Ok(Json(SelfServicePage {
        paths,
        team_repos: teams
            .iter()
            .map(|t| TeamRepoState {
                team: t.clone(),
                repo: ss.team_repo(t),
                protected: protected_of(&offers, t),
            })
            .collect(),
        teams,
        truncated,
        stale: !fresh,
        offers: views,
        forge_url: ss.config.forge_url.trim_end_matches('/').to_owned(),
        pull_requests: ss.forge.as_ref().map(|f| PullRequestsState {
            ready: f.oauth.ready(),
        }),
        login: viewer.username.clone(),
    }))
}

/// What the form sends to `render`.
#[derive(Deserialize, ToSchema, Debug)]
#[serde(deny_unknown_fields)]
pub struct RenderRequest {
    /// The offer's id.
    pub offer: String,
    /// The team chosen by the viewer; required, never guessed.
    pub team: Option<String>,
    /// Field path → value, as typed.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

/// What a path's form sends (RFC 0012 §4.4).
#[derive(Deserialize, ToSchema, Debug)]
#[serde(deny_unknown_fields)]
pub struct PathRequest {
    /// The path's id.
    pub path: String,
    pub team: Option<String>,
    /// Path field id → value, as typed.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

/// A link shown once the pull request is open (RFC 0012 §4.1).
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LinkView {
    pub label: String,
    /// `https://` on a host fixed by the configuration (T5).
    pub url: String,
}

/// The objects of a path, one per step, each valid against its CRD.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RenderedPath {
    pub path: String,
    pub team: String,
    pub steps: Vec<Rendered>,
    pub links: Vec<LinkView>,
}

/// The object of an offer, valid against its CRD's schema.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Rendered {
    pub offer: String,
    pub team: String,
    /// Written by serde from the typed object.
    pub yaml: String,
    /// At the root of the team repository.
    pub file: String,
    pub team_repo: String,
    /// `{forge_url}/{team_repo}/_new/{branch}/?filename={file}`, only once
    /// the team repository's branch is protected.
    pub new_file_url: Option<String>,
    /// What the cluster checks at apply time and the portal did not: `cel`,
    /// `format`.
    pub not_checked: Vec<String>,
}

/// A refused value: under its field, or at the bottom with its pointer.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FieldProblem {
    pub field: Option<String>,
    pub at: Option<String>,
    /// In French.
    pub message: String,
    /// The validator's words, in English.
    pub raw: Option<String>,
}

/// The body of a refused `render`.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RenderError {
    /// `team_required`, `not_member`, `invalid_field`, `schema`,
    /// `offer_closed`, `no_forgejo_user`, `origin`, `not_found`, `bad_request`,
    /// `too_many_requests`, `unavailable`, `unauthenticated`, `internal`.
    pub error: String,
    /// `offer_closed`: the offer's reason.
    pub reason: Option<String>,
    /// A path's refusal: the offer of the step that refused.
    pub step: Option<String>,
    pub fields: Vec<FieldProblem>,
}

/// A refused request, logged once and sent as its [`RenderError`].
pub(crate) struct Refusal {
    status: StatusCode,
    error: &'static str,
    reason: Option<String>,
    step: Option<String>,
    fields: Vec<FieldError>,
}

impl Refusal {
    fn into_response(self, action: &'static str) -> Response {
        tracing::info!(
            action,
            outcome = "refused",
            error = self.error,
            "self-service"
        );
        let fields = self
            .fields
            .into_iter()
            .map(|f| FieldProblem {
                field: f.field,
                at: f.at,
                message: f.message,
                raw: f.raw,
            })
            .collect();
        (
            self.status,
            Json(RenderError {
                error: self.error.to_owned(),
                reason: self.reason,
                step: self.step,
                fields,
            }),
        )
            .into_response()
    }
}

fn refuse(status: StatusCode, error: &'static str) -> Refusal {
    refuse_with(status, error, None, Vec::new())
}

fn refuse_with(
    status: StatusCode,
    error: &'static str,
    reason: Option<String>,
    fields: Vec<FieldError>,
) -> Refusal {
    Refusal {
        status,
        error,
        reason,
        step: None,
        fields,
    }
}

fn from_api(e: ApiError) -> Refusal {
    let (status, code) = match e {
        ApiError::Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated"),
        ApiError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
        ApiError::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
        ApiError::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
        ApiError::TooManyRequests => (StatusCode::TOO_MANY_REQUESTS, "too_many_requests"),
        ApiError::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
    };
    refuse(status, code)
}

/// T7: `Content-Type: application/json` and `Origin` equal to
/// `server.public_url`; an absent, other or `null` origin is refused.
fn origin_ok(headers: &HeaderMap, public_url: &str) -> bool {
    let json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"));
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == public_url);
    json && origin
}

/// The object of one offer for the chosen team, validated against its CRD; nothing is written
#[utoipa::path(
    post,
    path = "/self-service/render",
    tag = "self-service",
    request_body = RenderRequest,
    responses(
        (status = 200, description = "The object, its file and, once the branch is protected, the Forgejo link", body = Rendered),
        (status = 400, description = "`team_required`, `invalid_field`, `schema` or `bad_request`", body = RenderError),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 403, description = "`not_member` (the team's namespace is not readable), or `origin` (T7)", body = RenderError),
        (status = 404, description = "Self-service off, or no such offer", body = RenderError),
        (status = 409, description = "`offer_closed`, with the offer's reason", body = RenderError),
        (status = 413, description = "Body over 64 KiB"),
        (status = 429, description = "Over 30 renders a minute", body = RenderError),
        (status = 503, description = "The apiserver does not answer", body = RenderError),
    ),
    security(("session" = []))
)]
pub async fn render_offer(
    State(state): State<AppState>,
    viewer: Viewer,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let step = async {
        let ss = state
            .self_service
            .as_deref()
            .ok_or_else(|| refuse(StatusCode::NOT_FOUND, "not_found"))?;
        let ask = checked(&state, ss, &ss.limiter, &viewer, &headers, &body, false).await?;
        render(
            ss,
            &ask.client,
            &state.public_namespace,
            &ask.team,
            &ask.target,
            &ask.values,
            viewer.username.as_deref(),
        )
        .await
    };
    match step.await {
        Ok(r) => {
            tracing::info!(action = "render", outcome = "ok", "self-service");
            Json(r.view).into_response()
        }
        Err(r) => r.into_response("render"),
    }
}

/// The objects of a path for the chosen team, each validated by its offer; nothing is written
#[utoipa::path(
    post,
    path = "/self-service/paths/render",
    tag = "self-service",
    request_body = PathRequest,
    responses(
        (status = 200, description = "One object per step, and the links", body = RenderedPath),
        (status = 400, description = "`team_required`, `invalid_field`, `schema` or `bad_request`; `step` names the offer that refused", body = RenderError),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 403, description = "`not_member`, or `origin`", body = RenderError),
        (status = 404, description = "Self-service off, or no such path", body = RenderError),
        (status = 409, description = "`offer_closed`: a step's offer is closed (`step`, `reason`)", body = RenderError),
        (status = 413, description = "Body over 64 KiB"),
        (status = 429, description = "Over 30 renders a minute, shared with `render`", body = RenderError),
        (status = 503, description = "The apiserver does not answer", body = RenderError),
    ),
    security(("session" = []))
)]
pub async fn render_path(
    State(state): State<AppState>,
    viewer: Viewer,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let step = async {
        let ss = state
            .self_service
            .as_deref()
            .ok_or_else(|| refuse(StatusCode::NOT_FOUND, "not_found"))?;
        let ask = checked(&state, ss, &ss.limiter, &viewer, &headers, &body, true).await?;
        let batch = render_target(ss, &state.public_namespace, &ask, &viewer).await?;
        Ok::<_, Refusal>(RenderedPath {
            path: ask.target,
            team: ask.team,
            steps: batch.fulls.into_iter().map(|f| f.view).collect(),
            links: batch.links,
        })
    };
    match step.await {
        Ok(r) => {
            tracing::info!(
                action = "render",
                outcome = "ok",
                path = r.path,
                "self-service"
            );
            Json(r).into_response()
        }
        Err(r) => r.into_response("render"),
    }
}

/// A request that passed [`checked`].
struct Ask {
    client: KubeClient,
    team: String,
    /// An offer's id, or a path's when `path`.
    target: String,
    path: bool,
    values: BTreeMap<String, String>,
}

/// What one request makes: an offer's object, or one per step of a path.
struct Batch {
    fulls: Vec<Full>,
    /// The pull request's subject: the offer's kind, or the path's title.
    subject: String,
    links: Vec<LinkView>,
}

/// An offer through [`render`]; a path through [`render`] once per step,
/// in order: the first refusal is the answer, with its step, and its
/// field errors moved under the path's field that fed them (RFC 0012 §4.2).
async fn render_target(
    ss: &SelfService,
    public_namespace: &str,
    ask: &Ask,
    viewer: &Viewer,
) -> Result<Batch, Refusal> {
    let login = viewer.username.as_deref();
    let (client, team) = (&ask.client, ask.team.as_str());
    if !ask.path {
        let full = render(
            ss,
            client,
            public_namespace,
            team,
            &ask.target,
            &ask.values,
            login,
        )
        .await?;
        return Ok(Batch {
            subject: full.kind.clone(),
            fulls: vec![full],
            links: Vec::new(),
        });
    }
    let path = ss
        .path(&ask.target)
        .ok_or_else(|| refuse(StatusCode::NOT_FOUND, "not_found"))?;
    if ask
        .values
        .keys()
        .any(|k| !path.fields.iter().any(|f| &f.id == k))
    {
        return Err(refuse(StatusCode::BAD_REQUEST, "bad_request"));
    }
    let filled = step_values(path, team, &ask.values)
        .map_err(|f| refuse_with(StatusCode::BAD_REQUEST, "invalid_field", None, f))?;
    let mut fulls: Vec<Full> = Vec::new();
    for (step, values) in path.steps.iter().zip(&filled.steps) {
        match render(
            ss,
            client,
            public_namespace,
            team,
            &step.offer,
            values,
            login,
        )
        .await
        {
            // Two steps on one file would be one write over the other.
            Ok(f) if fulls.iter().any(|g| g.view.file == f.view.file) => {
                return Err(refuse(StatusCode::BAD_REQUEST, "bad_request"));
            }
            Ok(f) => fulls.push(f),
            Err(mut r) => {
                if r.error == "not_found" {
                    r = refuse_with(
                        StatusCode::CONFLICT,
                        "offer_closed",
                        Some("UnknownOffer".to_owned()),
                        Vec::new(),
                    );
                }
                r.step = Some(step.offer.clone());
                for f in &mut r.fields {
                    f.field = f.field.take().and_then(|p| fed_by(step, &p));
                }
                return Err(r);
            }
        }
    }
    Ok(Batch {
        fulls,
        subject: path.title.clone(),
        links: filled
            .links
            .into_iter()
            .map(|(label, url)| LinkView { label, url })
            .collect(),
    })
}

/// What `render` and `pull-requests` check first, in this order: the
/// origin (T7), the rate, the body, the team (required, never guessed),
/// then membership with the viewer's token before anything else is read
/// for that team (T2).
async fn checked(
    state: &AppState,
    ss: &SelfService,
    limiter: &RateLimiter,
    viewer: &Viewer,
    headers: &HeaderMap,
    body: &Bytes,
    path: bool,
) -> Result<Ask, Refusal> {
    if !origin_ok(headers, &ss.public_url) {
        return Err(refuse(StatusCode::FORBIDDEN, "origin"));
    }
    if !limiter.allow(&viewer.email, Instant::now()) {
        return Err(refuse(StatusCode::TOO_MANY_REQUESTS, "too_many_requests"));
    }
    let (target, team, values) = if path {
        serde_json::from_slice::<PathRequest>(body).map(|r| (r.path, r.team, r.values))
    } else {
        serde_json::from_slice::<RenderRequest>(body).map(|r| (r.offer, r.team, r.values))
    }
    .map_err(|_| refuse(StatusCode::BAD_REQUEST, "bad_request"))?;
    let Some(team) = team.filter(|t| !t.is_empty()) else {
        return Err(refuse(StatusCode::BAD_REQUEST, "team_required"));
    };
    // `team-` plus the name is a DNS label.
    if !dns_label(&team) || team.len() > 58 || !dns_label(&target) {
        return Err(refuse(StatusCode::BAD_REQUEST, "bad_request"));
    }
    let client = client(state, viewer).map_err(from_api)?;
    member(&client, &team).await?;
    Ok(Ask {
        client,
        team,
        target,
        path,
        values,
    })
}

/// T2: the team's namespace is listable with the viewer's token.
async fn member(client: &KubeClient, team: &str) -> Result<(), Refusal> {
    client
        .reads_team(&namespace_of(team))
        .await
        .map_err(|e| match ApiError::from_kube(&e) {
            ApiError::NotFound => refuse(StatusCode::FORBIDDEN, "not_member"),
            other => from_api(other),
        })
}

/// A rendered object and what phase 2 needs besides the view.
struct Full {
    view: Rendered,
    /// `metadata.name`.
    name: String,
    /// The offer's kind, for the pull request's title.
    kind: String,
    /// The team repository's branch is protected (decision 14).
    protected: bool,
}

async fn render(
    ss: &SelfService,
    client: &KubeClient,
    public_namespace: &str,
    team: &str,
    id: &str,
    values: &BTreeMap<String, String>,
    login: Option<&str>,
) -> Result<Full, Refusal> {
    let offer = client
        .get_offer(id)
        .await
        .map_err(|e| from_api(ApiError::from_kube(&e)))?;
    let index = read_index(client, public_namespace).await;
    let (open, why) = state_of(
        &offer,
        team,
        fresh(index.as_ref(), Timestamp::now()),
        &ss.rules,
    );
    if !open {
        return Err(refuse_with(
            StatusCode::CONFLICT,
            "offer_closed",
            Some(why),
            Vec::new(),
        ));
    }
    let spec = &offer.spec;
    let unknown = values
        .keys()
        .any(|k| !spec.fields.iter().any(|f| &f.path == k));
    if unknown || values.len() > spec.fields.len() {
        return Err(refuse(StatusCode::BAD_REQUEST, "bad_request"));
    }
    let (mut object, name) = build_object(spec, team, values)
        .map_err(|f| refuse_with(StatusCode::BAD_REQUEST, "invalid_field", None, f))?;
    // RFC 0020 §6.7: what the offer's rule sets, read with the person's token.
    let rule = rule_of(spec, &ss.rules).ok().flatten();
    for (path, value) in rule.map_or(&[][..], |r| r.behavior.server_set()) {
        let ServerValue::ForgejoUserRef = value;
        // Decision 11: the organization is the developer's, through their
        // ForgejoUser of the team; none readable, no request.
        let owner = match login {
            Some(login) => match client.forgejo_user(&namespace_of(team), login).await {
                Ok(owner) => owner,
                Err(e) => match ApiError::from_kube(&e) {
                    ApiError::NotFound => None,
                    other => return Err(from_api(other)),
                },
            },
            None => None,
        };
        let Some(owner) = owner else {
            return Err(refuse(StatusCode::CONFLICT, "no_forgejo_user"));
        };
        set_server(&mut object, path, serde_json::json!({ "name": owner }));
    }
    let status = offer.status.as_ref();
    let closed = || {
        refuse_with(
            StatusCode::CONFLICT,
            "offer_closed",
            Some(reason::UNKNOWN.to_owned()),
            Vec::new(),
        )
    };
    let (Some(version), Some(schema)) = (
        status.and_then(|s| s.crd_version.as_deref()),
        status.and_then(|s| s.schema.as_ref()),
    ) else {
        return Err(closed());
    };
    let compiled = ss.validator(id, version, schema).map_err(|e| {
        tracing::warn!(offer = id, error = %e, "offer schema does not compile");
        closed()
    })?;
    let errors = schema_errors(&compiled, spec, &object);
    if !errors.is_empty() {
        return Err(refuse_with(StatusCode::BAD_REQUEST, "schema", None, errors));
    }
    let yaml = to_yaml(&object).map_err(|e| {
        tracing::warn!(error = %e, "serialising the object");
        from_api(ApiError::Internal)
    })?;
    let file = file_name(spec, &name);
    let team_repo = ss.team_repo(team);
    let protected = status
        .and_then(|s| s.teams.iter().find(|t| t.team == team))
        .and_then(|t| t.team_repo.protected);
    let new_file_url = (protected == Some(true)).then(|| {
        format!(
            "{}/{team_repo}/_new/{}/?filename={file}",
            ss.config.forge_url.trim_end_matches('/'),
            ss.config.branch
        )
    });
    let mut not_checked = Vec::new();
    if compiled.not_checked.cel {
        not_checked.push("cel".to_owned());
    }
    if compiled.not_checked.format {
        not_checked.push("format".to_owned());
    }
    Ok(Full {
        view: Rendered {
            offer: id.to_owned(),
            team: team.to_owned(),
            yaml,
            file,
            team_repo,
            new_file_url,
            not_checked,
        },
        name,
        kind: spec.kind.kind.clone(),
        protected: protected == Some(true),
    })
}

/// What the flow cookie holds (RFC 0010 §4.2), never the YAML: the object
/// is rendered again at the callback.
#[derive(Serialize, Deserialize)]
struct Flow {
    /// The offer's id, or the path's when `path`.
    offer: String,
    #[serde(default)]
    path: bool,
    team: String,
    values: BTreeMap<String, String>,
    /// The session's `sub`: the callback refuses another session (T11).
    sub: String,
    state: String,
    verifier: String,
    /// 64 random bits, the branch's suffix (T14).
    suffix: String,
}

/// The start of a phase 2 flow.
#[derive(Serialize, ToSchema, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestStart {
    /// Forgejo's authorization page; the browser follows it.
    pub authorize_url: String,
    pub file: String,
    pub team_repo: String,
    /// The pull request's title.
    pub title: String,
}

/// `subject`: the offer's kind, or the path's title.
fn title_of(subject: &str, name: &str, team: &str) -> String {
    format!("Self-service : {subject} {name} (team {team})")
}

/// The files of a batch, `, ` between them.
fn files_of(batch: &Batch) -> String {
    let files: Vec<&str> = batch.fulls.iter().map(|f| f.view.file.as_str()).collect();
    files.join(", ")
}

/// Validate, then hand the browser Forgejo's authorization URL (phase 2)
#[utoipa::path(
    post,
    path = "/self-service/pull-requests",
    tag = "self-service",
    request_body = RenderRequest,
    responses(
        (status = 200, description = "The authorization URL to follow, with the flow cookie", body = PullRequestStart),
        (status = 400, description = "`team_required`, `invalid_field`, `schema`, `bad_request`, or `too_large` (the flow cookie would pass 4000 bytes)", body = RenderError),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 403, description = "`not_member`, or `origin` (T7)", body = RenderError),
        (status = 404, description = "Phase 2 off, or no such offer", body = RenderError),
        (status = 409, description = "`offer_closed`, or `unprotected` (the team repository's branch is not protected)", body = RenderError),
        (status = 413, description = "Body over 64 KiB"),
        (status = 429, description = "Over 6 a minute", body = RenderError),
        (status = 503, description = "`no_client` (the OAuth2 client's files are missing), or the apiserver does not answer", body = RenderError),
    ),
    security(("session" = []))
)]
pub async fn open_pull_request(
    State(state): State<AppState>,
    jar: PrivateCookieJar,
    viewer: Viewer,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    match start_flow(&state, jar, &viewer, &headers, &body, false).await {
        Ok(r) => r,
        Err(r) => r.into_response("pull_request"),
    }
}

/// Validate every step of a path, then hand the browser Forgejo's authorization URL
#[utoipa::path(
    post,
    path = "/self-service/paths/pull-requests",
    tag = "self-service",
    request_body = PathRequest,
    responses(
        (status = 200, description = "The authorization URL to follow, with the flow cookie; `file` lists every file", body = PullRequestStart),
        (status = 400, description = "As `paths/render`, or `too_large`", body = RenderError),
        (status = 401, description = "No valid session", body = ErrorBody),
        (status = 403, description = "`not_member`, or `origin`", body = RenderError),
        (status = 404, description = "Phase 2 off, or no such path", body = RenderError),
        (status = 409, description = "`offer_closed` (a step), or `unprotected`", body = RenderError),
        (status = 413, description = "Body over 64 KiB"),
        (status = 429, description = "Over 6 a minute, shared with `pull-requests`", body = RenderError),
        (status = 503, description = "`no_client`, or the apiserver does not answer", body = RenderError),
    ),
    security(("session" = []))
)]
pub async fn open_path_pull_request(
    State(state): State<AppState>,
    jar: PrivateCookieJar,
    viewer: Viewer,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    match start_flow(&state, jar, &viewer, &headers, &body, true).await {
        Ok(r) => r,
        Err(r) => r.into_response("pull_request"),
    }
}

async fn start_flow(
    state: &AppState,
    jar: PrivateCookieJar,
    viewer: &Viewer,
    headers: &HeaderMap,
    body: &Bytes,
    path: bool,
) -> Result<Response, Refusal> {
    let (ss, forge) = state
        .self_service
        .as_deref()
        .and_then(|ss| ss.forge.as_ref().map(|f| (ss, f)))
        .ok_or_else(|| refuse(StatusCode::NOT_FOUND, "not_found"))?;
    let ask = checked(state, ss, &forge.limiter, viewer, headers, body, path).await?;
    let sub = viewer
        .sub
        .clone()
        .ok_or_else(|| refuse(StatusCode::UNAUTHORIZED, "unauthenticated"))?;
    let batch = render_target(ss, &state.public_namespace, &ask, viewer).await?;
    let Some(first) = batch.fulls.first() else {
        return Err(refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"));
    };
    if batch.fulls.iter().any(|f| !f.protected) {
        return Err(refuse(StatusCode::CONFLICT, "unprotected"));
    }
    let start = PullRequestStart {
        authorize_url: String::new(),
        title: title_of(&batch.subject, &first.name, &ask.team),
        file: files_of(&batch),
        team_repo: first.view.team_repo.clone(),
    };
    let (url, grant) = forge.oauth.begin().map_err(|e| {
        tracing::warn!(reason = %e, "forgejo flow start");
        match e {
            ForgeAuthError::Credentials => refuse(StatusCode::SERVICE_UNAVAILABLE, "no_client"),
            _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    })?;
    let name = forge_cookie_name(&grant.state)
        .ok_or_else(|| refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    let flow = Flow {
        offer: ask.target,
        path,
        team: ask.team,
        values: ask.values,
        sub,
        state: grant.state,
        verifier: grant.verifier,
        suffix: grant.suffix,
    };
    let value = serde_json::to_string(&flow)
        .map_err(|_| refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal"))?;
    let jar = jar.add(forge_cookie(name.clone(), value));
    // Encrypted and base64: refuse what the browser would drop.
    if set_cookie_len(&jar, &name) > MAX_COOKIE_BYTES {
        return Err(refuse(StatusCode::BAD_REQUEST, "too_large"));
    }
    tracing::info!(
        action = "pull_request",
        outcome = "authorize",
        "self-service"
    );
    let start = PullRequestStart {
        authorize_url: url.to_string(),
        ..start
    };
    Ok((jar, Json(start)).into_response())
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ForgeCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    /// `access_denied`: the person cancelled in Forgejo.
    pub error: Option<String>,
}

/// The end of a flow: an outcome, a pull request number (only when its
/// URL is on `forge_url`, T15), and whether the flow cookie is kept (a
/// retry of the same flow resumes it, §4.2 « Reprise »).
struct Outcome {
    word: &'static str,
    pr: Option<u64>,
    keep: bool,
}

const fn outcome(word: &'static str) -> Outcome {
    Outcome {
        word,
        pr: None,
        keep: false,
    }
}

/// Come back from Forgejo: open the pull request under the person's identity
#[utoipa::path(
    get,
    path = "/forgejo/callback",
    tag = "self-service",
    params(ForgeCallbackQuery),
    responses((status = 303, description = "Always: to `/self-service/<offer>?selfservice=<outcome>[&pr=<n>]`; outcomes `ok`, `already`, `exists`, `admin`, `login_mismatch`, `denied`, `expired`, `session`, `state_mismatch`, `not_member`, `offer_closed`, `unprotected`, `invalid`, `forbidden`, `conflict`, `forge_down`, `invalid_client`, `error`"))
)]
pub async fn forgejo_callback(
    State(state): State<AppState>,
    jar: PrivateCookieJar,
    query: Result<Query<ForgeCallbackQuery>, QueryRejection>,
) -> Response {
    // A query serde refuses (a key twice) still ends in a redirect.
    let query = query.map_or(
        ForgeCallbackQuery {
            code: None,
            state: None,
            error: Some("bad_query".to_owned()),
        },
        |q| q.0,
    );
    let name = query
        .state
        .as_deref()
        .filter(|s| s.len() <= MAX_PARAM)
        .and_then(forge_cookie_name);
    let flow: Option<Flow> = name
        .as_ref()
        .and_then(|n| jar.get(n))
        .and_then(|c| serde_json::from_str(c.value()).ok());
    let offer = flow.as_ref().map(|f| f.offer.clone());
    let end = match tokio::time::timeout(CALLBACK_TIMEOUT, finish(&state, &jar, &query, flow)).await
    {
        Ok(o) => o,
        Err(_) => Outcome {
            keep: true,
            ..outcome("forge_down")
        },
    };
    // Never the person's name: the outcome and the number only (§9).
    tracing::info!(
        action = "pull_request",
        outcome = end.word,
        pr = end.pr,
        "self-service"
    );
    // The id comes from the flow cookie, sealed by the portal after a
    // render: an offer's or a path's, never a typed value (T7).
    PULL_REQUESTS.add(
        1,
        &[
            opentelemetry::KeyValue::new(
                "target",
                offer.clone().unwrap_or_else(|| "unknown".into()),
            ),
            opentelemetry::KeyValue::new("outcome", end.word),
        ],
    );
    let jar = match name {
        Some(n) if !end.keep => jar.remove(forge_removal(n)),
        _ => jar,
    };
    // RFC 0015 §4.4: the page's own address, the outcome in its query.
    let mut to = "/self-service".to_owned();
    if let Some(o) = offer.filter(|o| dns_label(o)) {
        to.push('/');
        to.push_str(&o);
    }
    to.push_str(&format!("?selfservice={}", end.word));
    if let Some(n) = end.pr {
        to.push_str(&format!("&pr={n}"));
    }
    (jar, Redirect::to(&to)).into_response()
}

async fn finish(
    state: &AppState,
    jar: &PrivateCookieJar,
    query: &ForgeCallbackQuery,
    flow: Option<Flow>,
) -> Outcome {
    let Some((ss, forge)) = state
        .self_service
        .as_deref()
        .and_then(|ss| ss.forge.as_ref().map(|f| (ss, f)))
    else {
        return outcome("error");
    };
    // No cookie: past its ten minutes, or never ours.
    let Some(flow) = flow else {
        return outcome("expired");
    };
    // T11: the state of this cookie, the session that began it.
    if query.state.as_deref() != Some(flow.state.as_str()) {
        return outcome("state_mismatch");
    }
    let Ok(viewer) = viewer_of(jar, state) else {
        return outcome("session");
    };
    if viewer.sub.as_deref() != Some(flow.sub.as_str()) {
        return outcome("state_mismatch");
    }
    match query.error.as_deref() {
        Some("access_denied") => return outcome("denied"),
        Some(_) => return outcome("error"),
        None => {}
    }
    let Some(code) = query
        .code
        .as_deref()
        .filter(|c| !c.is_empty() && c.len() <= MAX_PARAM)
    else {
        return outcome("error");
    };
    // Eight at once (§6.2); a ninth does not queue: « Réessayer » resumes it.
    let Ok(_permit) = forge.callbacks.try_acquire() else {
        return Outcome {
            keep: true,
            ..outcome("forge_down")
        };
    };
    let token = match forge.oauth.exchange(code, &flow.verifier).await {
        Ok(t) => t,
        Err(e) => {
            tracing::info!(reason = %e, "forgejo code exchange");
            return match e {
                ForgeAuthError::Credentials | ForgeAuthError::InvalidClient => {
                    outcome("invalid_client")
                }
                ForgeAuthError::Unavailable => Outcome {
                    keep: true,
                    ..outcome("forge_down")
                },
                _ => outcome("error"),
            };
        }
    };
    let user = match forge.client.user(&token).await {
        Ok(u) => u,
        Err(ForgeError::Unavailable) => {
            return Outcome {
                keep: true,
                ..outcome("forge_down")
            };
        }
        Err(_) => return outcome("error"),
    };
    // Decision 16, T6: an admin, or a user whose `is_admin` is absent, is
    // refused before any write; and the account must be the session's.
    if user.is_admin != Some(false) {
        return outcome("admin");
    }
    if viewer.username.as_deref() != Some(user.login.as_str()) {
        return outcome("login_mismatch");
    }
    let Ok(client) = client(state, &viewer) else {
        return outcome("error");
    };
    if let Err(r) = member(&client, &flow.team).await {
        return outcome(if r.error == "not_member" {
            "not_member"
        } else {
            "error"
        });
    }
    let ask = Ask {
        client,
        team: flow.team,
        target: flow.offer,
        path: flow.path,
        values: flow.values,
    };
    let batch = match render_target(ss, &state.public_namespace, &ask, &viewer).await {
        Ok(b) => b,
        Err(r) => {
            return outcome(match r.error {
                "offer_closed" | "no_forgejo_user" => "offer_closed",
                "invalid_field" | "schema" | "bad_request" | "not_found" => "invalid",
                _ => "error",
            });
        }
    };
    let Some(first) = batch.fulls.first() else {
        return outcome("error");
    };
    if batch.fulls.iter().any(|f| !f.protected) {
        return outcome("unprotected");
    }
    let branch = format!("selfservice/{}-{}", first.name, flow.suffix);
    let message = format!(
        "self-service: {} (team {}, {})",
        files_of(&batch),
        ask.team,
        flow.suffix
    );
    let title = title_of(&batch.subject, &first.name, &ask.team);
    let yamls: Vec<String> = batch
        .fulls
        .iter()
        .map(|f| fenced("yaml", &f.view.yaml))
        .collect();
    let body = format!(
        "Demandé depuis le portail (self-service), {} `{}`, team `{}`. \
         À relire par la team avant la fusion ; Argo CD l'applique ensuite.\n\n{}\n",
        if ask.path { "parcours" } else { "offre" },
        ask.target,
        ask.team,
        yamls.join("\n\n")
    );
    let files: Vec<(&str, &str)> = batch
        .fulls
        .iter()
        .map(|f| (f.view.file.as_str(), f.view.yaml.as_str()))
        .collect();
    let publication = Publication {
        repo: &first.view.team_repo,
        base: &ss.config.branch,
        files: &files,
        branch: &branch,
        message: &message,
        title: &title,
        body: &body,
    };
    let forge_url = format!("{}/", ss.config.forge_url.trim_end_matches('/'));
    match forge
        .client
        .publish(&token, &user.login, &publication)
        .await
    {
        Ok(Published::Opened(pull)) => Outcome {
            pr: pull.html_url.starts_with(&forge_url).then_some(pull.number),
            ..outcome("ok")
        },
        Ok(Published::Already) => outcome("already"),
        Err(PublishError::Forbidden) => outcome("forbidden"),
        Err(PublishError::Conflict) => outcome("conflict"),
        Err(PublishError::Exists) => outcome("exists"),
        Err(PublishError::Unavailable) => Outcome {
            keep: true,
            ..outcome("forge_down")
        },
        Err(PublishError::Other) => outcome("error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_guard_wants_json_and_our_origin() {
        let h = |ct: Option<&str>, origin: Option<&str>| {
            let mut m = HeaderMap::new();
            if let Some(c) = ct {
                m.insert(header::CONTENT_TYPE, c.parse().unwrap());
            }
            if let Some(o) = origin {
                m.insert(header::ORIGIN, o.parse().unwrap());
            }
            m
        };
        let url = "https://portal.weebo.poc";
        assert!(origin_ok(&h(Some("application/json"), Some(url)), url));
        assert!(origin_ok(
            &h(Some("application/json; charset=utf-8"), Some(url)),
            url
        ));
        for (ct, o) in [
            (None, Some(url)),
            (Some("text/plain"), Some(url)),
            (Some("application/x-www-form-urlencoded"), Some(url)),
            (Some("application/json"), None),
            (Some("application/json"), Some("null")),
            (Some("application/json"), Some("https://evil.example")),
            (
                Some("application/json"),
                Some("https://portal.weebo.poc.evil"),
            ),
        ] {
            assert!(!origin_ok(&h(ct, o), url), "{ct:?} {o:?}");
        }
    }
}
