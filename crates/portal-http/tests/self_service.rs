//! RFC 0010 phase 1, the portal through its real router, against an
//! apiserver that answers as RBAC would for each user (recorded answers):
//! the offers of the viewer's teams, the team chosen and never guessed,
//! `render` 200/400/403/409/429, the forged offer refused, the origin guard.
//! §6.P.1, 2, 4, 5, 6 and the threats T1, T2, T3, T4, T7, T8, T13.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "integration test: a panic is a failed test, with its message"
)]

mod common;

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, Response, header};
use common::{Portal, Seen, TestClients, json, portal_edit, self_service};
use serde_json::{Value, json};
use testkit::oidc::FakeIssuer;
use tower::ServiceExt;

const MAX: &str = "max@weebo.internal";
const MOBILE: &str = "mobile-test@weebo.internal";
const ORIGIN: &str = "https://portal.weebo.poc";

fn component_schema() -> Value {
    let crd: Value =
        serde_json::from_str(include_str!("../../../deploy/crd/component.yaml")).unwrap();
    crd.pointer("/spec/versions/0/schema/openAPIV3Schema")
        .unwrap()
        .clone()
}

fn field(path: &str, label: &str, ty: &str, required: bool) -> Value {
    json!({ "path": path, "label": label, "type": ty, "required": required })
}

fn row(team: &str, open: bool, reason: &str, protected: Option<bool>) -> Value {
    json!({ "team": team, "open": open, "reason": reason, "teamRepo": { "protected": protected } })
}

fn offer(
    id: &str,
    kind: (&str, &str),
    fields: Vec<Value>,
    teams: Vec<Value>,
    schema: Value,
) -> Value {
    json!({
        "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "SelfServiceOffer",
        "metadata": { "name": id },
        "spec": { "id": id, "title": id, "kind": { "group": kind.0, "version": "v1alpha1", "kind": kind.1 },
                  "file": format!("selfservice-{id}-{{name}}.yaml"), "fields": fields },
        "status": { "conditions": [{ "type": "Ready", "status": "True", "reason": "Ready", "message": "" }],
                    "crdVersion": "v1alpha1/1", "schema": schema, "open": 2, "closed": 0, "teams": teams }
    })
}

/// The offers of the cluster: `component` (RFC 0010 §4.1, open for weebo
/// and mobile; weebo's repository protected, mobile's not), `org` (closed
/// for both: not in the AppProject, §6.P.6), and `owner`, forged by
/// someone who could write the CR: open, but its field is `spec.ownerRef`
/// (T13).
fn offers() -> Vec<Value> {
    let teams = || {
        vec![
            row("mobile", true, "Open", Some(false)),
            row("weebo", true, "Open", Some(true)),
        ]
    };
    let mut component_fields = vec![
        field("metadata.name", "Nom", "dns-label", true),
        field("spec.locations[0].forge", "Forge", "enum", false),
        field("spec.locations[0].slug", "Dépôt", "slug", true),
        field("spec.visibility", "Visibilité", "enum", false),
    ];
    component_fields[1]["values"] = json!(["forgejo", "github", "gitlab"]);
    component_fields[1]["default"] = json!("forgejo");
    component_fields[3]["values"] = json!(["Team", "Public"]);
    component_fields[3]["default"] = json!("Team");
    vec![
        offer(
            "component",
            ("catalog.weebo.io", "Component"),
            component_fields,
            teams(),
            component_schema(),
        ),
        offer(
            "org",
            ("forgejo.weebo.io", "ForgejoOrganization"),
            vec![field("metadata.name", "Nom", "dns-label", true)],
            vec![
                row("mobile", false, "NotInAppProject", Some(false)),
                row("weebo", false, "NotInAppProject", Some(true)),
            ],
            json!({ "type": "object" }),
        ),
        offer(
            "owner",
            ("catalog.weebo.io", "Component"),
            vec![
                field("metadata.name", "Nom", "dns-label", true),
                field("spec.ownerRef.name", "Propriétaire", "text", true),
            ],
            teams(),
            json!({ "type": "object", "x-kubernetes-preserve-unknown-fields": true }),
        ),
        // Phase 3: the server sets `spec.ownerRef`.
        {
            let mut name = field("metadata.name", "Nom", "dns-label", true);
            name["names"] = json!(["{team}-*"]);
            let mut forgejo_name = field("spec.name", "Nom dans Forgejo", "dns-label", true);
            forgejo_name["names"] = json!(["{team}-*"]);
            forgejo_name["same_as"] = json!("metadata.name");
            let crd: Value = serde_saphyr::from_str(include_str!(
                "../../domain/tests/fixtures/crds/forgejoorganizations.forgejo.weebo.io.yaml"
            ))
            .unwrap();
            let mut o = offer(
                "organization",
                ("forgejo.weebo.io", "ForgejoOrganization"),
                vec![name, forgejo_name],
                teams(),
                crd.pointer("/spec/versions/0/schema/openAPIV3Schema")
                    .unwrap()
                    .clone(),
            );
            o["spec"]["server_set"] = json!(["spec.ownerRef"]);
            o
        },
        // RFC 0011: a repository from a template, in an organization of the team.
        {
            let mut repo_name = field("spec.name", "Nom du dépôt", "dns-label", false);
            repo_name["same_as"] = json!("metadata.name");
            let mut org = field(
                "spec.organizationRef.remoteName",
                "Organisation",
                "dns-label",
                true,
            );
            org["names"] = json!(["{team}", "{team}-*"]);
            let mut template = field("spec.fromTemplate.repository", "Modèle", "enum", false);
            template["values"] = json!(["weebo-templates/project"]);
            template["default"] = json!("weebo-templates/project");
            let mut private = field("spec.private", "Privé", "bool", false);
            private["default"] = json!("true");
            let crd: Value = serde_saphyr::from_str(include_str!(
                "../../domain/tests/fixtures/crds/forgejorepositories.forgejo.weebo.io.yaml"
            ))
            .unwrap();
            offer(
                "repository",
                ("forgejo.weebo.io", "ForgejoRepository"),
                vec![
                    field("metadata.name", "Nom", "dns-label", true),
                    repo_name,
                    org,
                    template,
                    private,
                ],
                teams(),
                crd.pointer("/spec/versions/0/schema/openAPIV3Schema")
                    .unwrap()
                    .clone(),
            )
        },
        // Phase 2: fourteen free texts, to push a flow cookie over 4000 bytes.
        offer(
            "notes",
            ("catalog.weebo.io", "Component"),
            std::iter::once(field("metadata.name", "Nom", "dns-label", true))
                .chain((0..14).map(|i| field(&format!("spec.note{i}"), "Note", "text", false)))
                .collect(),
            teams(),
            json!({ "type": "object", "x-kubernetes-preserve-unknown-fields": true }),
        ),
    ]
}

fn reply(status: u16, body: Value) -> Response<Body> {
    let mut res = Response::new(Body::from(body.to_string()));
    *res.status_mut() = axum::http::StatusCode::from_u16(status).unwrap();
    res
}

fn status(code: u16, reason: &str) -> Value {
    json!({ "kind": "Status", "apiVersion": "v1", "metadata": {}, "status": "Failure",
            "message": reason, "reason": reason, "code": code })
}

/// An apiserver as `teams`' member sees it (the offers are every signed-in
/// user's, T8); `beat` is the `self-service` beat's age in minutes.
/// The teams whose `Component`s a user may list (membership, RFC 0010 §5).
type Teams = Arc<Mutex<Vec<&'static str>>>;

fn apiserver(teams: &'static [&'static str], beat: i64, seen: Seen) -> kube::Client {
    apiserver_with(Arc::new(Mutex::new(teams.to_vec())), beat, seen)
}

/// [`apiserver`] whose teams the test changes while the portal runs.
fn apiserver_with(teams: Teams, beat: i64, seen: Seen) -> kube::Client {
    let service = tower::service_fn(move |req: Request<kube::client::Body>| {
        let seen = seen.clone();
        let teams = teams.clone();
        async move {
            let path = req.uri().path().to_owned();
            seen.lock()
                .unwrap()
                .push((req.method().to_string(), req.uri().to_string()));
            let offers_path = "/apis/catalog.weebo.io/v1alpha1/selfserviceoffers";
            let res = if path == offers_path {
                reply(
                    200,
                    json!({ "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "SelfServiceOfferList",
                                   "metadata": {}, "items": offers() }),
                )
            } else if let Some(name) = path.strip_prefix(&format!("{offers_path}/")) {
                match offers().into_iter().find(|o| o["metadata"]["name"] == name) {
                    Some(o) => reply(200, o),
                    None => reply(404, status(404, "NotFound")),
                }
            } else if let Some(team) = path
                .strip_prefix("/apis/catalog.weebo.io/v1alpha1/namespaces/team-")
                .and_then(|r| r.strip_suffix("/components"))
            {
                if teams.lock().unwrap().contains(&team) {
                    reply(
                        200,
                        json!({ "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "ComponentList",
                                       "metadata": {}, "items": [] }),
                    )
                } else {
                    reply(403, status(403, "Forbidden"))
                }
            } else if path == "/apis/forgejo.weebo.io/v1alpha1/namespaces/team-weebo/forgejousers" {
                // Only `Max` (Forgejo's case) is declared, in team-weebo.
                reply(
                    200,
                    json!({ "apiVersion": "forgejo.weebo.io/v1alpha1", "kind": "ForgejoUserList",
                            "metadata": {}, "items": [
                        { "apiVersion": "forgejo.weebo.io/v1alpha1", "kind": "ForgejoUser",
                          "metadata": { "name": "someone", "namespace": "team-weebo" },
                          "spec": { "username": "someone" } },
                        { "apiVersion": "forgejo.weebo.io/v1alpha1", "kind": "ForgejoUser",
                          "metadata": { "name": "max-user", "namespace": "team-weebo" },
                          "spec": { "username": "Max" } } ] }),
                )
            } else if path == "/api/v1/namespaces/catalog-public/configmaps/catalog-index" {
                let at = jiff::Timestamp::now()
                    .checked_sub(jiff::SignedDuration::from_mins(beat))
                    .unwrap();
                let beats = json!({ "argocd": at.to_string(), "self-service": at.to_string() });
                reply(
                    200,
                    json!({ "apiVersion": "v1", "kind": "ConfigMap",
                    "metadata": { "name": "catalog-index", "namespace": "catalog-public" },
                    "data": { "teamNamespaces": "[\"team-weebo\",\"team-mobile\"]",
                              "heartbeat": beats.to_string(), "resyncSeconds": "600" } }),
                )
            } else {
                reply(404, status(404, "NotFound"))
            };
            Ok::<_, std::convert::Infallible>(res)
        }
    });
    kube::Client::new(service, "default")
}

struct World {
    portal: Portal,
    max: String,
    mobile: String,
    seen_mobile: Seen,
}

async fn world(beat: i64, on: bool) -> World {
    world_with(beat, on.then(self_service)).await
}

async fn world_with(
    beat: i64,
    ss: Option<portal_http::routes::self_service::SelfService>,
) -> World {
    let seen_max: Seen = Arc::new(Mutex::new(Vec::new()));
    let seen_mobile: Seen = Arc::new(Mutex::new(Vec::new()));
    let mut clients = TestClients::default();
    clients
        .0
        .insert(MAX.into(), apiserver(&["weebo", "mobile"], beat, seen_max));
    clients.0.insert(
        MOBILE.into(),
        apiserver(&["mobile"], beat, seen_mobile.clone()),
    );
    let portal = portal_edit(FakeIssuer::start().await, clients, |s| {
        s.self_service = ss.map(Arc::new);
    })
    .await;
    let max = portal.login(MAX, &["labsso:weebo_user"]).await;
    let mobile = portal.login(MOBILE, &["labsso:weebo_user"]).await;
    World {
        portal,
        max,
        mobile,
        seen_mobile,
    }
}

impl World {
    async fn render_raw(
        &self,
        cookie: &str,
        body: &str,
        ct: Option<&str>,
        origin: Option<&str>,
    ) -> Response<Body> {
        let mut req = Request::post("/api/v1/self-service/render").header(header::COOKIE, cookie);
        if let Some(c) = ct {
            req = req.header(header::CONTENT_TYPE, c);
        }
        if let Some(o) = origin {
            req = req.header(header::ORIGIN, o);
        }
        self.portal
            .app
            .clone()
            .oneshot(req.body(Body::from(body.to_owned())).unwrap())
            .await
            .unwrap()
    }

    async fn render(&self, cookie: &str, body: Value) -> (u16, Value) {
        let res = self
            .render_raw(
                cookie,
                &body.to_string(),
                Some("application/json"),
                Some(ORIGIN),
            )
            .await;
        let code = res.status().as_u16();
        (code, json(res).await)
    }

    /// `paths/render` (RFC 0012), with or without the origin.
    async fn render_path(&self, cookie: &str, body: Value, origin: Option<&str>) -> (u16, Value) {
        let mut req = Request::post("/api/v1/self-service/paths/render")
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(o) = origin {
            req = req.header(header::ORIGIN, o);
        }
        let res = self
            .portal
            .app
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let code = res.status().as_u16();
        (code, json(res).await)
    }
}

fn essai(path: &str, team: &str) -> Value {
    json!({ "path": path, "team": team, "values": { "name": "essai" } })
}

/// RFC 0012 §6.P.1, §6.P.4: the paths with their steps, open when every
/// step is; `render` gives one object per step, the second fed by the same
/// name, and the links; nothing is written.
#[tokio::test]
async fn a_path_renders_every_step_through_its_offer() {
    let w = world(1, true).await;
    let page = json(
        w.portal
            .get("/api/v1/self-service/offers", Some(&w.max))
            .await,
    )
    .await;
    let path = &page["paths"][0];
    assert_eq!(path["id"], "nouveau-projet");
    assert_eq!(path["steps"], json!(["repository", "component"]));
    assert_eq!(path["fields"][0]["path"], "name");
    assert_eq!(
        path["teams"][1],
        json!({ "team": "weebo", "open": true, "reason": "Open", "step": null })
    );
    assert_eq!(
        page["paths"][1]["teams"][1],
        json!({ "team": "weebo", "open": false, "reason": "NotInAppProject", "step": "org" })
    );
    assert_eq!(page["paths"][3]["teams"][1]["reason"], "UnknownOffer");

    let (code, body) = w
        .render_path(&w.max, essai("nouveau-projet", "weebo"), Some(ORIGIN))
        .await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(
        body["steps"][0]["file"],
        "selfservice-repository-essai.yaml"
    );
    assert_eq!(body["steps"][1]["file"], "selfservice-component-essai.yaml");
    let repo: Value = serde_saphyr::from_str(body["steps"][0]["yaml"].as_str().unwrap()).unwrap();
    assert_eq!(repo["spec"]["organizationRef"]["remoteName"], "weebo");
    assert_eq!(repo["spec"]["private"], true, "the offer's default");
    let component: Value =
        serde_saphyr::from_str(body["steps"][1]["yaml"].as_str().unwrap()).unwrap();
    assert_eq!(component["metadata"]["namespace"], "team-weebo");
    assert_eq!(
        component["spec"]["locations"][0],
        json!({ "forge": "forgejo", "slug": "weebo/essai" })
    );
    assert_eq!(
        body["links"],
        json!([{ "label": "Ouvrir dans Che",
                 "url": "https://cde.dev.weebo.poc/#https://git.weebo.poc/weebo/essai" }])
    );
}

/// RFC 0012 T1, T2, T4, T8 and §4.2 « tout ou rien »: a path gives nothing
/// an offer refuses, and passes the guards of `render`.
#[tokio::test]
async fn a_path_is_refused_where_its_offers_or_the_guards_refuse() {
    let w = world(1, true).await;
    // T2: typed before any substitution, under the path's own field.
    for bad in ["a/b", "Essai", "x y"] {
        let body = json!({ "path": "nouveau-projet", "team": "weebo", "values": { "name": bad } });
        let (code, out) = w.render_path(&w.max, body, Some(ORIGIN)).await;
        assert_eq!((code, out["error"].as_str()), (400, Some("invalid_field")));
        assert_eq!(out["fields"][0]["field"], "name", "{bad}");
    }
    // Another team of the viewer: its own organization and namespace.
    let (code, out) = w
        .render_path(&w.max, essai("nouveau-projet", "mobile"), Some(ORIGIN))
        .await;
    assert_eq!(code, 200, "{out}");
    // A closed step closes the path, and names itself.
    let (code, out) = w
        .render_path(&w.max, essai("ferme", "weebo"), Some(ORIGIN))
        .await;
    assert_eq!((code, out["error"].as_str()), (409, Some("offer_closed")));
    assert_eq!(
        (out["step"].as_str(), out["reason"].as_str()),
        (Some("org"), Some("NotInAppProject"))
    );
    let (code, out) = w
        .render_path(&w.max, essai("absent", "weebo"), Some(ORIGIN))
        .await;
    assert_eq!((code, out["reason"].as_str()), (409, Some("UnknownOffer")));
    // T1: a step sets a path the offer does not hold.
    let (code, out) = w
        .render_path(&w.max, essai("force", "weebo"), Some(ORIGIN))
        .await;
    assert_eq!((code, out["error"].as_str()), (400, Some("bad_request")));
    assert_eq!(out["step"], "component");
    // An unknown path, an unknown field.
    let (code, _) = w
        .render_path(&w.max, essai("nope", "weebo"), Some(ORIGIN))
        .await;
    assert_eq!(code, 404);
    let extra = json!({ "path": "nouveau-projet", "team": "weebo",
                        "values": { "name": "essai", "spec.ownerRef": "x" } });
    assert_eq!(w.render_path(&w.max, extra, Some(ORIGIN)).await.0, 400);
    // T8: the origin guard.
    for origin in [None, Some("https://evil.example")] {
        let (code, out) = w
            .render_path(&w.max, essai("nouveau-projet", "weebo"), origin)
            .await;
        assert_eq!((code, out["error"].as_str()), (403, Some("origin")));
    }
    // T4: not a member, refused before any offer is read.
    w.seen_mobile.lock().unwrap().clear();
    let (code, out) = w
        .render_path(&w.mobile, essai("nouveau-projet", "weebo"), Some(ORIGIN))
        .await;
    assert_eq!((code, out["error"].as_str()), (403, Some("not_member")));
    assert!(
        w.seen_mobile
            .lock()
            .unwrap()
            .iter()
            .all(|(_, uri)| !uri.contains("selfserviceoffers")),
        "no offer read for a team that is not theirs"
    );
}

fn weebo_image(team: Option<&str>) -> Value {
    json!({ "offer": "component", "team": team,
            "values": { "metadata.name": "weebo-image", "spec.locations[0].slug": "batleforc-org/WeeboDevImage" } })
}

/// §6.P.1: max, of weebo and mobile, sees both teams, none chosen; the
/// offers per team with their reason; `render` without a team → 400
/// `team_required`. T8: the teams of others are not shown.
#[tokio::test]
async fn the_offers_list_the_viewer_teams_and_a_team_is_required() {
    let w = world(1, true).await;
    let me = json(w.portal.get("/api/v1/me", Some(&w.max)).await).await;
    assert_eq!(me["selfService"], true);
    let page = json(
        w.portal
            .get("/api/v1/self-service/offers", Some(&w.max))
            .await,
    )
    .await;
    assert_eq!(page["teams"], json!(["mobile", "weebo"]));
    assert_eq!(page["stale"], false);
    assert_eq!(
        page["teamRepos"][1],
        json!({ "team": "weebo", "repo": "weebo/platform", "protected": true })
    );
    let component = &page["offers"][0];
    assert_eq!(
        component["teams"][1],
        json!({ "team": "weebo", "open": true, "reason": "Open" })
    );
    assert_eq!(component["fields"][0]["type"], "dns-label");
    assert_eq!(page["offers"][1]["teams"][0]["reason"], "NotInAppProject");
    let page = json(
        w.portal
            .get("/api/v1/self-service/offers", Some(&w.mobile))
            .await,
    )
    .await;
    assert_eq!(
        page["teams"],
        json!(["mobile"]),
        "T8: weebo is not mobile-test's"
    );
    assert_eq!(page["offers"][0]["teams"].as_array().unwrap().len(), 1);

    for team in [None, Some("")] {
        let (code, body) = w.render(&w.max, weebo_image(team)).await;
        assert_eq!((code, body["error"].as_str()), (400, Some("team_required")));
    }
}

/// §6.P.2: team weebo, `weebo-image` → 200, the YAML in the team's
/// namespace, the file at the root, the `_new` link since `main` is
/// protected; mobile's is not: no link (decision 14). Nothing is written.
#[tokio::test]
async fn render_gives_the_yaml_the_file_and_the_link_once_protected() {
    let w = world(1, true).await;
    let (code, body) = w.render(&w.max, weebo_image(Some("weebo"))).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(body["file"], "selfservice-component-weebo-image.yaml");
    assert_eq!(
        body["newFileUrl"],
        "https://git.weebo.poc/weebo/platform/_new/main/?filename=selfservice-component-weebo-image.yaml"
    );
    assert_eq!(body["notChecked"], json!(["cel", "format"]));
    let object: Value = serde_saphyr::from_str(body["yaml"].as_str().unwrap()).unwrap();
    assert_eq!(
        object["metadata"],
        json!({ "name": "weebo-image", "namespace": "team-weebo" })
    );
    assert_eq!(
        object["spec"]["locations"][0],
        json!({ "forge": "forgejo", "slug": "batleforc-org/WeeboDevImage" })
    );
    let (code, body) = w.render(&w.max, weebo_image(Some("mobile"))).await;
    assert_eq!(code, 200);
    assert_eq!(
        body["newFileUrl"],
        Value::Null,
        "mobile/platform is not protected"
    );
    assert_eq!(body["teamRepo"], "mobile/platform");
}

/// §6.P.4: `pas-un-slug` passes the form's type, the CRD refuses it →
/// 400 `schema` under « Dépôt », no YAML. A missing name → `invalid_field`.
#[tokio::test]
async fn the_schema_refuses_under_the_field_and_types_come_first() {
    let w = world(1, true).await;
    let mut body = weebo_image(Some("weebo"));
    body["values"]["spec.locations[0].slug"] = json!("pas-un-slug");
    let (code, out) = w.render(&w.max, body).await;
    assert_eq!((code, out["error"].as_str()), (400, Some("schema")));
    assert_eq!(out["fields"][0]["field"], "spec.locations[0].slug");
    assert_eq!(
        out["fields"][0]["message"],
        "Dépôt doit s'écrire propriétaire/nom."
    );
    assert!(out.get("yaml").is_none());
    let mut body = weebo_image(Some("weebo"));
    body["values"]["metadata.name"] = json!("");
    let (code, out) = w.render(&w.max, body).await;
    assert_eq!((code, out["error"].as_str()), (400, Some("invalid_field")));
    assert_eq!(out["fields"][0]["field"], "metadata.name");
}

/// §6.P.5, T2: mobile-test renders for team-weebo → 403 `not_member`, and
/// nothing about the offer is read for it.
#[tokio::test]
async fn a_team_that_is_not_yours_is_refused_before_any_read() {
    let w = world(1, true).await;
    w.seen_mobile.lock().unwrap().clear();
    let (code, out) = w.render(&w.mobile, weebo_image(Some("weebo"))).await;
    assert_eq!((code, out["error"].as_str()), (403, Some("not_member")));
    let seen = w.seen_mobile.lock().unwrap().clone();
    assert!(
        seen.iter()
            .all(|(_, uri)| !uri.contains("selfserviceoffers")),
        "{seen:?}"
    );
    let (code, _) = w.render(&w.mobile, weebo_image(Some("mobile"))).await;
    assert_eq!(code, 200);
}

/// §6.P.6, T1: a closed offer → 409 `offer_closed` with its reason.
/// T13, T3: a forged offer whose field writes `spec.ownerRef` is closed
/// `InvalidOffer` by the portal, though its status says open.
#[tokio::test]
async fn closed_and_forged_offers_are_refused() {
    let w = world(1, true).await;
    let org = json!({ "offer": "org", "team": "weebo", "values": { "metadata.name": "weebo-x" } });
    let (code, out) = w.render(&w.max, org).await;
    assert_eq!(
        (code, out["error"].as_str(), out["reason"].as_str()),
        (409, Some("offer_closed"), Some("NotInAppProject"))
    );
    let page = json(
        w.portal
            .get("/api/v1/self-service/offers", Some(&w.max))
            .await,
    )
    .await;
    let owner = page["offers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == "owner")
        .unwrap();
    assert!(
        owner["teams"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["reason"] == "InvalidOffer" && t["open"] == false)
    );
    let forged = json!({ "offer": "owner", "team": "weebo",
                         "values": { "metadata.name": "x", "spec.ownerRef.name": "admin" } });
    let (code, out) = w.render(&w.max, forged).await;
    assert_eq!((code, out["reason"].as_str()), (409, Some("InvalidOffer")));
    let (code, out) = w
        .render(&w.max, json!({ "offer": "ghost", "team": "weebo" }))
        .await;
    assert_eq!((code, out["error"].as_str()), (404, Some("not_found")));
}

/// RFC 0010 §4.2, decision 11, §6.P.11: the organization is the developer's
/// (`spec.ownerRef`, set by the server from their `ForgejoUser` of the team),
/// its name starts with the team's; no `ForgejoUser`, no request; an offer
/// asking the server for another field is forged.
#[tokio::test]
async fn an_organization_is_owned_by_the_developers_forgejo_user() {
    let w = world(1, true).await;
    let ask = |team: &str, name: &str| json!({ "offer": "organization", "team": team, "values": { "metadata.name": name } });
    let (code, out) = w.render(&w.max, ask("weebo", "weebo-sdk")).await;
    assert_eq!(code, 200, "{out}");
    let yaml = out["yaml"].as_str().unwrap();
    assert!(yaml.contains("ownerRef:\n    name: max-user"), "{yaml}");
    assert!(yaml.contains("name: weebo-sdk"), "{yaml}");
    assert!(yaml.contains("namespace: team-weebo"), "{yaml}");

    let (code, out) = w.render(&w.max, ask("weebo", "devhub")).await;
    assert_eq!((code, out["error"].as_str()), (400, Some("invalid_field")));
    // A sent owner is an unknown value, never the server's.
    let mut sent = ask("weebo", "weebo-sdk");
    sent["values"]["spec.ownerRef.name"] = json!("admin");
    let (code, _) = w.render(&w.max, sent).await;
    assert_eq!(code, 400);

    // mobile declares no ForgejoUser: the apiserver answers 404 there.
    let (code, out) = w.render(&w.max, ask("mobile", "mobile-sdk")).await;
    assert_eq!(
        (code, out["error"].as_str()),
        (409, Some("no_forgejo_user"))
    );
    let (code, out) = w.render(&w.mobile, ask("mobile", "mobile-sdk")).await;
    assert_eq!(
        (code, out["error"].as_str()),
        (409, Some("no_forgejo_user"))
    );

    // RFC 0020 §6.7: `forgejo-org` off, no rule sets the owner: closed,
    // and nothing is read for it.
    let off = world_with(1, Some(self_service().with_rules(Vec::new()))).await;
    let (code, out) = off.render(&off.max, ask("weebo", "weebo-sdk")).await;
    assert_eq!((code, out["reason"].as_str()), (409, Some("InvalidOffer")));
}

/// RFC 0011 §6.P.1, §6.P.2 and T1, T3: a repository is rendered private,
/// from the template, in an organization of the chosen team; another
/// team's organization is refused under the field, and nothing is rendered.
#[tokio::test]
async fn a_repository_goes_in_an_organization_of_the_chosen_team() {
    let w = world(1, true).await;
    let ask = |org: &str| {
        json!({ "offer": "repository", "team": "weebo",
                "values": { "metadata.name": "essai", "spec.organizationRef.remoteName": org } })
    };
    for org in ["weebo", "weebo-sdk"] {
        let (code, out) = w.render(&w.max, ask(org)).await;
        assert_eq!(code, 200, "{out}");
        let yaml = out["yaml"].as_str().unwrap();
        assert!(yaml.contains("kind: ForgejoRepository"), "{yaml}");
        assert!(yaml.contains(&format!("remoteName: {org}")), "{yaml}");
        assert!(
            yaml.contains("repository: weebo-templates/project"),
            "{yaml}"
        );
        assert!(yaml.contains("private: true"), "{yaml}");
        assert!(yaml.contains("namespace: team-weebo"), "{yaml}");
        assert_eq!(out["file"], "selfservice-repository-essai.yaml");
    }
    for org in ["mobile", "mobile-sdk", "weebosdk"] {
        let (code, out) = w.render(&w.max, ask(org)).await;
        assert_eq!(
            (code, out["error"].as_str()),
            (400, Some("invalid_field")),
            "{org}"
        );
        assert_eq!(out["fields"][0]["field"], "spec.organizationRef.remoteName");
        assert!(out.get("yaml").is_none(), "{out}");
    }
    // A template outside the list, a boolean that is not one.
    for (path, value) in [
        ("spec.fromTemplate.repository", "ops/secrets"),
        ("spec.private", "oui"),
    ] {
        let mut sent = ask("weebo");
        sent["values"][path] = json!(value);
        let (code, _) = w.render(&w.max, sent).await;
        assert_eq!(code, 400, "{path}");
    }
}

/// RFC 0010 §4.3: the offers pass silent for three resyncs → every offer
/// `Unknown`, closed.
#[tokio::test]
async fn a_stale_pass_closes_every_offer() {
    let w = world(31, true).await;
    let page = json(
        w.portal
            .get("/api/v1/self-service/offers", Some(&w.max))
            .await,
    )
    .await;
    assert_eq!(page["stale"], true);
    assert_eq!(page["offers"][0]["teams"][1]["reason"], "Unknown");
    let (code, out) = w.render(&w.max, weebo_image(Some("weebo"))).await;
    assert_eq!((code, out["reason"].as_str()), (409, Some("Unknown")));
}

/// T7: no JSON content type, no `Origin`, `null`, another origin → 403
/// `origin`, before any work.
#[tokio::test]
async fn the_origin_guard_refuses_cross_site_posts() {
    let w = world(1, true).await;
    let body = weebo_image(Some("weebo")).to_string();
    for (ct, origin) in [
        (Some("text/plain"), Some(ORIGIN)),
        (None, Some(ORIGIN)),
        (Some("application/json"), None),
        (Some("application/json"), Some("null")),
        (Some("application/json"), Some("https://evil.example")),
    ] {
        let res = w.render_raw(&w.max, &body, ct, origin).await;
        assert_eq!(res.status(), 403, "{ct:?} {origin:?}");
        assert_eq!(json(res).await["error"], "origin");
    }
    let res = w
        .render_raw(&w.max, &body, Some("application/json"), Some(ORIGIN))
        .await;
    assert_eq!(res.status(), 200);
    let anonymous = w
        .portal
        .app
        .clone()
        .oneshot(
            Request::post("/api/v1/self-service/render")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ORIGIN, ORIGIN)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
}

/// T4: a value is typed text (a newline refused), the namespace is the
/// team's whatever is sent, an unknown key and a body over 64 KiB are
/// refused.
#[tokio::test]
async fn hostile_values_never_shape_the_yaml() {
    let w = world(1, true).await;
    let mut body = weebo_image(Some("weebo"));
    body["values"]["metadata.name"] = json!("x\nnamespace: kube-system");
    assert_eq!(w.render(&w.max, body).await.1["error"], "invalid_field");
    let mut body = weebo_image(Some("weebo"));
    body["values"]["metadata.namespace"] = json!("kube-system");
    assert_eq!(w.render(&w.max, body).await.0, 400);
    let mut body = weebo_image(Some("weebo"));
    body["team"] = json!("../weebo");
    assert_eq!(w.render(&w.max, body).await.1["error"], "bad_request");
    let big = format!(
        "{{\"offer\":\"component\",\"team\":\"weebo\",\"pad\":\"{}\"}}",
        "a".repeat(70 * 1024)
    );
    let res = w
        .render_raw(&w.max, &big, Some("application/json"), Some(ORIGIN))
        .await;
    assert_eq!(res.status(), 413);
}

/// RFC 0010 §4.4: 30 renders a minute per user, then 429; another user
/// is not affected (T9).
#[tokio::test]
async fn thirty_renders_a_minute_per_user() {
    let w = world(1, true).await;
    for _ in 0..30 {
        assert_eq!(
            w.render(&w.max, json!({ "offer": "component" })).await.0,
            400
        );
    }
    let (code, out) = w.render(&w.max, weebo_image(Some("weebo"))).await;
    assert_eq!(
        (code, out["error"].as_str()),
        (429, Some("too_many_requests"))
    );
    // RFC 0012 T6: a path shares the limit.
    let (code, _) = w
        .render_path(&w.max, essai("nouveau-projet", "weebo"), Some(ORIGIN))
        .await;
    assert_eq!(code, 429);
    assert_eq!(
        w.render(&w.mobile, weebo_image(Some("mobile"))).await.0,
        200
    );
}

/// Off: no tab, the routes answer 404.
#[tokio::test]
async fn off_there_is_no_self_service() {
    let w = world(1, false).await;
    let me = json(w.portal.get("/api/v1/me", Some(&w.max)).await).await;
    assert_eq!(me["selfService"], false);
    assert_eq!(
        w.portal
            .get("/api/v1/self-service/offers", Some(&w.max))
            .await
            .status(),
        404
    );
    assert_eq!(w.render(&w.max, weebo_image(Some("weebo"))).await.0, 404);
}

/// RFC 0010 phase 2: `pull-requests`, the Forgejo authorization (the fake
/// forge of testkit, answers written from the Forgejo v16.0.7 API),
/// `/auth/forgejo/callback`, and the two writes under the person's token.
/// §6.P.7, 8, 10 and the threats T5, T6, T7, T11, T14, T15; resume,
/// existing pull request, already declared, Forgejo down, missing
/// credentials, oversized cookie, double click.
mod phase2 {
    use std::sync::{Arc, Mutex};

    use crate::common::{
        self, Logs, Portal, TestClients, header_of, json, portal_edit, self_service_phase2,
        set_cookies,
    };
    use axum::body::Body;
    use axum::http::{HeaderMap, Request, Response, header};
    use axum_extra::extract::PrivateCookieJar;
    use serde_json::{Value, json};
    use testkit::forgejo_oauth::{Account, FakeForgejo};
    use testkit::oidc::FakeIssuer;
    use tower::ServiceExt;

    use super::{MAX, MOBILE, ORIGIN};
    const PREFIX: &str = "__Host-portal-forge-";
    const FILE: &str = "selfservice-component-weebo-image.yaml";

    struct World {
        portal: Portal,
        forge: FakeForgejo,
        max: String,
        mobile: String,
        dir: std::path::PathBuf,
        /// max's teams, changed by a test between the click and the return.
        max_teams: super::Teams,
    }

    fn dir(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("portal-ss-pr-{name}-{}", std::process::id()))
    }

    /// The portal with phase 2 on; `forge_url` is the fake Forgejo's unless
    /// `down` (a port nobody listens on).
    async fn world(name: &str, credentials: bool, down: bool) -> World {
        let forge = FakeForgejo::start().await;
        let forge_url = if down {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", l.local_addr().unwrap());
            drop(l);
            url
        } else {
            forge.url().to_owned()
        };
        let seen = || Arc::new(Mutex::new(Vec::new()));
        let mut clients = TestClients::default();
        let max_teams: super::Teams = Arc::new(Mutex::new(vec!["weebo", "mobile"]));
        clients.0.insert(
            MAX.into(),
            super::apiserver_with(max_teams.clone(), 1, seen()),
        );
        clients
            .0
            .insert(MOBILE.into(), super::apiserver(&["mobile"], 1, seen()));
        let d = dir(name);
        drop(std::fs::remove_dir_all(&d));
        let ss = self_service_phase2(&forge_url, &d, credentials);
        let portal = portal_edit(FakeIssuer::start().await, clients, |s| {
            s.self_service = Some(Arc::new(ss));
        })
        .await;
        let max = portal.login(MAX, &["labsso:weebo_user"]).await;
        let mobile = portal.login(MOBILE, &["labsso:weebo_user"]).await;
        World {
            portal,
            forge,
            max,
            mobile,
            dir: d,
            max_teams,
        }
    }

    fn weebo_image() -> Value {
        json!({ "offer": "component", "team": "weebo",
                "values": { "metadata.name": "weebo-image", "spec.locations[0].slug": "batleforc-org/WeeboDevImage" } })
    }

    /// A started flow: the answer, and the flow cookie as `name=value`.
    struct Started {
        code: u16,
        body: Value,
        cookie: Option<String>,
        set_cookie: Vec<String>,
    }

    impl World {
        async fn post(
            &self,
            path: &str,
            cookie: &str,
            body: &Value,
            origin: Option<&str>,
        ) -> Response<Body> {
            let mut req = Request::post(path)
                .header(header::COOKIE, cookie)
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(o) = origin {
                req = req.header(header::ORIGIN, o);
            }
            self.portal
                .app
                .clone()
                .oneshot(req.body(Body::from(body.to_string())).unwrap())
                .await
                .unwrap()
        }

        async fn start(&self, cookie: &str, body: &Value) -> Started {
            // RFC 0012: a body with `path` is a path's.
            let route = if body.get("path").is_some() {
                "/api/v1/self-service/paths/pull-requests"
            } else {
                "/api/v1/self-service/pull-requests"
            };
            let res = self.post(route, cookie, body, Some(ORIGIN)).await;
            let set_cookie = set_cookies(&res);
            let cookie = set_cookie
                .iter()
                .map(|l| l.split(';').next().unwrap().to_owned())
                .find(|p| p.starts_with(PREFIX));
            let code = res.status().as_u16();
            Started {
                code,
                body: json(res).await,
                cookie,
                set_cookie,
            }
        }

        /// The person authorizes as `account`, Forgejo sends the browser back.
        async fn back(&self, session: &str, s: &Started, account: Account) -> String {
            let url = s.body["authorizeUrl"].as_str().unwrap();
            let (code, state) = self.forge.authorize(url, account);
            self.callback(
                session,
                s.cookie.as_deref(),
                &format!("code={code}&state={state}"),
            )
            .await
            .0
        }

        async fn callback(
            &self,
            session: &str,
            flow: Option<&str>,
            query: &str,
        ) -> (String, Vec<String>, Response<Body>) {
            let cookie = match flow {
                Some(f) => format!("{session}; {f}"),
                None => session.to_owned(),
            };
            let res = self
                .portal
                .get(&format!("/auth/forgejo/callback?{query}"), Some(&cookie))
                .await;
            assert_eq!(res.status(), 303, "always a redirect");
            (header_of(&res, header::LOCATION), set_cookies(&res), res)
        }

        /// The flow cookie opened with the portal's key (what the test forge
        /// needs to prepare a branch with the flow's suffix).
        fn flow(&self, cookie: &str) -> Value {
            let mut h = HeaderMap::new();
            h.insert(header::COOKIE, cookie.parse().unwrap());
            let name = cookie.split('=').next().unwrap();
            let jar = PrivateCookieJar::from_headers(&h, self.portal.key.clone());
            serde_json::from_str(jar.get(name).unwrap().value()).unwrap()
        }

        fn writes(&self) -> Vec<String> {
            self.forge
                .seen()
                .into_iter()
                .filter(|l| l.starts_with("POST /api/"))
                .collect()
        }

        fn exchanged(&self) -> bool {
            self.forge
                .seen()
                .iter()
                .any(|l| l.starts_with("POST /login/oauth/access_token"))
        }

        /// The YAML the portal renders for `body` (phase 1's route).
        async fn yaml(&self, body: &Value) -> String {
            let res = self
                .post("/api/v1/self-service/render", &self.max, body, Some(ORIGIN))
                .await;
            json(res).await["yaml"].as_str().unwrap().to_owned()
        }
    }

    fn max() -> Account {
        Account::new("max", Some(false))
    }

    /// §6.P.7, T5: max (not admin, login max) authorizes → the file on its own
    /// branch, then the pull request, both under his token; the redirect names
    /// the number; the token is nowhere: not in the logs, the responses, the
    /// cookies; only in the `Authorization` header sent to Forgejo.
    #[tokio::test]
    async fn the_pull_request_is_opened_under_the_person_and_the_token_never_leaks() {
        let logs = Logs::default();
        logs.capture_global();
        let w = world("ok", true, false).await;
        let page = json(
            w.portal
                .get("/api/v1/self-service/offers", Some(&w.max))
                .await,
        )
        .await;
        assert_eq!(page["pullRequests"], json!({ "ready": true }));
        assert_eq!(page["forgeUrl"], w.forge.url());
        assert_eq!(page["login"], "max", "the only Forgejo login accepted");

        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!(s.code, 200, "{}", s.body);
        assert_eq!(s.body["file"], FILE);
        assert_eq!(
            s.body["title"],
            "Self-service : Component weebo-image (team weebo)"
        );
        let line = s.set_cookie.iter().find(|l| l.starts_with(PREFIX)).unwrap();
        for attr in [
            "Secure",
            "HttpOnly",
            "SameSite=Lax",
            "Path=/",
            "Max-Age=600",
        ] {
            assert!(line.contains(attr), "{attr} in {line}");
        }
        assert!(!line.contains("Domain"), "__Host- cookies have no Domain");
        assert!(!line.contains("weebo-image"), "the cookie is encrypted");
        let flow = w.flow(s.cookie.as_deref().unwrap());
        assert!(flow.get("yaml").is_none(), "never the YAML in the cookie");
        assert_eq!(flow["sub"], MAX);

        let (code, state) = w
            .forge
            .authorize(s.body["authorizeUrl"].as_str().unwrap(), max());
        let (to, cookies, res) = w
            .callback(
                &w.max,
                s.cookie.as_deref(),
                &format!("code={code}&state={state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=ok&pr=12");
        let name = s.cookie.as_deref().unwrap().split('=').next().unwrap();
        assert!(
            cookies.iter().any(|c| c.starts_with(&format!("{name}=;"))),
            "the flow cookie is dropped: {cookies:?}"
        );

        let suffix = flow["suffix"].as_str().unwrap();
        let branch = format!("selfservice/weebo-image-{suffix}");
        let token = w.forge.issued().pop().unwrap();
        let writes = w.writes();
        assert_eq!(writes.len(), 2, "two writes: {writes:?}");
        assert!(writes[0].starts_with("POST /api/v1/repos/weebo/platform/contents?"));
        assert!(writes[1].starts_with("POST /api/v1/repos/weebo/platform/pulls?"));
        assert!(
            writes
                .iter()
                .all(|l| l.ends_with(&format!("[Bearer {token}]")))
        );
        assert_eq!(w.forge.repos().pulls[0].0, branch);
        assert!(
            w.forge
                .repos()
                .files
                .contains_key(&(branch, FILE.to_owned()))
        );

        let bytes = http_body_util::BodyExt::collect(res.into_body())
            .await
            .unwrap()
            .to_bytes();
        let all = format!(
            "{}{}{cookies:?}{:?}",
            logs.text(),
            String::from_utf8_lossy(&bytes),
            s.set_cookie
        );
        assert!(!all.contains(&token), "T5: the access token leaked");
        assert!(!all.contains("fjr_"), "T5: the refresh token leaked");
        assert!(!logs.text().contains("max@"), "§9: no name in the logs");
        assert!(logs.text().contains("outcome=\"ok\""), "{}", logs.text());
    }

    /// §6.P.8, T6: an admin account, and an account whose `is_admin` is
    /// absent, are refused before any write; another login than the session's
    /// too (decision 16).
    #[tokio::test]
    async fn admins_unknown_admins_and_other_logins_are_refused_before_any_write() {
        let w = world("admin", true, false).await;
        for (account, want) in [
            (Account::new("max", Some(true)), "admin"),
            (Account::new("max", None), "admin"),
            (Account::new("max2", Some(false)), "login_mismatch"),
        ] {
            let s = w.start(&w.max, &weebo_image()).await;
            let to = w.back(&w.max, &s, account).await;
            assert_eq!(to, format!("/self-service/component?selfservice={want}"));
        }
        assert!(w.writes().is_empty(), "{:?}", w.writes());
    }

    /// T2: membership is checked again when Forgejo sends the person back;
    /// max left team-weebo between the click and the return → `not_member`,
    /// and nothing is written under his token.
    #[tokio::test]
    async fn a_team_left_between_the_click_and_the_return_writes_nothing() {
        let w = world("left", true, false).await;
        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!(s.code, 200, "{}", s.body);
        w.max_teams.lock().unwrap().retain(|t| *t != "weebo");
        let to = w.back(&w.max, &s, max()).await;
        assert_eq!(to, "/self-service/component?selfservice=not_member");
        assert!(w.writes().is_empty(), "{:?}", w.writes());
    }

    /// T7, §4.4: the origin guard and 6 a minute per user; phase 2 needs a
    /// protected branch; phase 2 off answers 404.
    #[tokio::test]
    async fn the_origin_guard_the_rate_and_the_protected_branch_hold() {
        let w = world("origin", true, false).await;
        for origin in [None, Some("null"), Some("https://evil.example")] {
            let res = w
                .post(
                    "/api/v1/self-service/pull-requests",
                    &w.max,
                    &weebo_image(),
                    origin,
                )
                .await;
            assert_eq!(res.status(), 403, "{origin:?}");
            assert!(set_cookies(&res).iter().all(|c| !c.starts_with(PREFIX)));
        }
        let mut mobile = weebo_image();
        mobile["team"] = json!("mobile");
        let s = w.start(&w.max, &mobile).await;
        assert_eq!(
            (s.code, s.body["error"].as_str()),
            (409, Some("unprotected"))
        );
        // The 409 above counted: five more, then the seventh is refused.
        for _ in 0..5 {
            assert_eq!(w.start(&w.max, &weebo_image()).await.code, 200);
        }
        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!(
            (s.code, s.body["error"].as_str()),
            (429, Some("too_many_requests"))
        );
        let s = w.start(&w.mobile, &weebo_image()).await;
        assert_eq!(
            (s.code, s.body["error"].as_str()),
            (403, Some("not_member"))
        );

        let off = phase1_world_off().await;
        let res = off
            .app
            .clone()
            .oneshot(
                Request::post("/api/v1/self-service/pull-requests")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ORIGIN, ORIGIN)
                    .header(header::COOKIE, off.login(MAX, &[]).await)
                    .body(Body::from(weebo_image().to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), 404, "phase 1 only: no flow");
    }

    async fn phase1_world_off() -> Portal {
        let mut clients = TestClients::default();
        clients.0.insert(
            MAX.into(),
            super::apiserver(&["weebo"], 1, Arc::new(Mutex::new(Vec::new()))),
        );
        portal_edit(FakeIssuer::start().await, clients, |s| {
            s.self_service = Some(Arc::new(common::self_service()));
        })
        .await
    }

    /// T11, §6.P.10: a tampered `state`, another session's `sub`, no code
    /// exchanged; a code minted for another flow (wrong PKCE verifier) is
    /// refused by Forgejo; nothing is written.
    #[tokio::test]
    async fn a_tampered_state_another_session_or_a_wrong_verifier_write_nothing() {
        let w = world("state", true, false).await;
        let s = w.start(&w.max, &weebo_image()).await;
        let (code, state) = w
            .forge
            .authorize(s.body["authorizeUrl"].as_str().unwrap(), max());
        // One character changed for sure: the state is random, and one in
        // sixty-four already holds an `x` there.
        let other = if &state[8..9] == "x" { "y" } else { "x" };
        let tampered = format!("{}{other}{}", &state[..8], &state[9..]);
        let (to, _, _) = w
            .callback(
                &w.max,
                s.cookie.as_deref(),
                &format!("code={code}&state={tampered}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=state_mismatch");
        let (to, _, _) = w
            .callback(
                &w.mobile,
                s.cookie.as_deref(),
                &format!("code={code}&state={state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=state_mismatch");
        assert!(!w.exchanged(), "no code exchange: {:?}", w.forge.seen());

        // A code authorized for flow A, brought back with flow B's state.
        let b = w.start(&w.max, &weebo_image()).await;
        let b_state = w.flow(b.cookie.as_deref().unwrap())["state"]
            .as_str()
            .unwrap()
            .to_owned();
        let (to, _, _) = w
            .callback(
                &w.max,
                b.cookie.as_deref(),
                &format!("code={code}&state={b_state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=error");
        let long = "a".repeat(600);
        let (to, _, _) = w
            .callback(
                &w.max,
                s.cookie.as_deref(),
                &format!("code={long}&state={state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=error");
        assert!(w.writes().is_empty());
    }

    /// Cancelled in Forgejo, past ten minutes (no flow cookie), signed out
    /// meanwhile: each says so, nothing written.
    #[tokio::test]
    async fn cancelled_expired_and_signed_out_flows_say_so() {
        let w = world("cancel", true, false).await;
        let s = w.start(&w.max, &weebo_image()).await;
        let state = w.flow(s.cookie.as_deref().unwrap())["state"]
            .as_str()
            .unwrap()
            .to_owned();
        let (to, _, _) = w
            .callback(
                &w.max,
                s.cookie.as_deref(),
                &format!("error=access_denied&state={state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=denied");
        let (to, _, _) = w
            .callback(&w.max, None, &format!("code=x&state={state}"))
            .await;
        assert_eq!(to, "/self-service?selfservice=expired");
        let (to, _, _) = w
            .callback("", s.cookie.as_deref(), &format!("code=x&state={state}"))
            .await;
        assert_eq!(to, "/self-service/component?selfservice=session");
        assert!(!w.exchanged() && w.writes().is_empty());
    }

    /// T14: the flow's branch already exists, prepared by someone else (same
    /// content, another author): refused, nothing written.
    #[tokio::test]
    async fn a_branch_prepared_by_someone_else_is_refused() {
        let w = world("t14", true, false).await;
        let yaml = w.yaml(&weebo_image()).await;
        let s = w.start(&w.max, &weebo_image()).await;
        let suffix = w.flow(s.cookie.as_deref().unwrap())["suffix"]
            .as_str()
            .unwrap()
            .to_owned();
        let message = format!("self-service: {FILE} (team weebo, {suffix})");
        w.forge.seed_branch(
            &format!("selfservice/weebo-image-{suffix}"),
            FILE,
            &yaml,
            &message,
            "intruder",
        );
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/component?selfservice=conflict"
        );
        assert!(w.writes().is_empty(), "{:?}", w.writes());
    }

    /// T15: Forgejo answers a pull request URL outside `forge_url`: success,
    /// but no number, so the page shows no link.
    #[tokio::test]
    async fn a_pull_request_url_outside_the_forge_is_not_shown() {
        let w = world("t15", true, false).await;
        w.forge.repos().pull_url_base = Some("https://evil.example".into());
        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/component?selfservice=ok"
        );
    }

    /// §10.2 « coupure entre fichier et PR »: the pull request write is cut;
    /// the flow cookie is kept, the retry of the same flow resumes on the
    /// flow's branch (its head is the commit this flow wrote) and opens the
    /// pull request; the file is written once.
    #[tokio::test]
    async fn a_cut_between_the_two_writes_resumes_on_retry() {
        let w = world("resume", true, false).await;
        w.forge.repos().pulls_fail = 1;
        let s = w.start(&w.max, &weebo_image()).await;
        let url = s.body["authorizeUrl"].as_str().unwrap();
        let (code, state) = w.forge.authorize(url, max());
        let (to, cookies, _) = w
            .callback(
                &w.max,
                s.cookie.as_deref(),
                &format!("code={code}&state={state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=forge_down");
        assert!(
            cookies.iter().all(|c| !c.starts_with(PREFIX)),
            "the flow cookie is kept"
        );
        let (code, state) = w.forge.authorize(url, max());
        let (to, _, _) = w
            .callback(
                &w.max,
                s.cookie.as_deref(),
                &format!("code={code}&state={state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=ok&pr=12");
        let contents = w
            .writes()
            .iter()
            .filter(|l| l.contains("/contents?"))
            .count();
        assert_eq!(contents, 1, "{:?}", w.writes());
    }

    /// The flow's branch is this flow's and its pull request exists: returned
    /// as a success, nothing written again.
    #[tokio::test]
    async fn an_existing_pull_request_is_returned_as_success() {
        let w = world("existing", true, false).await;
        let yaml = w.yaml(&weebo_image()).await;
        let s = w.start(&w.max, &weebo_image()).await;
        let suffix = w.flow(s.cookie.as_deref().unwrap())["suffix"]
            .as_str()
            .unwrap()
            .to_owned();
        let branch = format!("selfservice/weebo-image-{suffix}");
        let message = format!("self-service: {FILE} (team weebo, {suffix})");
        w.forge.seed_branch(&branch, FILE, &yaml, &message, "max");
        let html = format!("{}/weebo/platform/pulls/30", w.forge.url());
        w.forge.repos().pulls.push((branch, 30, html));
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/component?selfservice=ok&pr=30"
        );
        assert!(w.writes().is_empty(), "{:?}", w.writes());
    }

    /// The file is on `main` already: « déjà déclaré », nothing written.
    #[tokio::test]
    async fn a_file_already_on_main_is_already_declared() {
        let w = world("already", true, false).await;
        w.forge
            .seed_branch("main", FILE, "x: 1\n", "earlier", "someone");
        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/component?selfservice=already"
        );
        assert!(w.writes().is_empty());
    }

    /// RFC 0012 §6.P.1, §5.2: a path opens one pull request, one commit, two
    /// files, under the person's token; the title is the path's.
    #[tokio::test]
    async fn a_path_opens_one_pull_request_with_every_file() {
        let w = world("path", true, false).await;
        let s = w
            .start(&w.max, &super::essai("nouveau-projet", "weebo"))
            .await;
        assert_eq!(s.code, 200, "{}", s.body);
        assert_eq!(
            s.body["title"],
            "Self-service : Nouveau projet essai (team weebo)"
        );
        assert_eq!(
            s.body["file"],
            "selfservice-repository-essai.yaml, selfservice-component-essai.yaml"
        );
        let flow = w.flow(s.cookie.as_deref().unwrap());
        assert_eq!(
            flow["values"],
            json!({ "name": "essai" }),
            "the path's fields only"
        );
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/nouveau-projet?selfservice=ok&pr=12"
        );
        let writes = w.writes();
        assert_eq!(writes.len(), 2, "one commit, one pull request: {writes:?}");
        assert!(writes[0].starts_with("POST /api/v1/repos/weebo/platform/contents?"));
        let branch = format!("selfservice/essai-{}", flow["suffix"].as_str().unwrap());
        let repos = w.forge.repos();
        let commits: Vec<&String> = [
            "selfservice-repository-essai.yaml",
            "selfservice-component-essai.yaml",
        ]
        .iter()
        .map(|f| &repos.files[&(branch.clone(), (*f).to_owned())].1)
        .collect();
        assert_eq!(commits[0], commits[1], "one commit");
    }

    /// RFC 0012 §4.2, T3: a part of the files on `main` → `exists`, nothing
    /// written, not even the other file; all of them → « déjà fait ». A
    /// path with a refused step starts no flow at all.
    #[tokio::test]
    async fn a_path_is_all_or_nothing() {
        let w = world("path-exists", true, false).await;
        w.forge.seed_branch(
            "main",
            "selfservice-component-essai.yaml",
            "x: 1\n",
            "earlier",
            "someone",
        );
        let body = super::essai("nouveau-projet", "weebo");
        let s = w.start(&w.max, &body).await;
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/nouveau-projet?selfservice=exists"
        );
        w.forge.seed_branch(
            "main",
            "selfservice-repository-essai.yaml",
            "x: 1\n",
            "earlier",
            "someone",
        );
        let s = w.start(&w.max, &body).await;
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/nouveau-projet?selfservice=already"
        );
        let s = w.start(&w.max, &super::essai("ferme", "weebo")).await;
        assert_eq!((s.code, s.body["step"].as_str()), (409, Some("org")));
        assert!(s.cookie.is_none(), "no flow for a refused path");
        assert!(w.writes().is_empty(), "{:?}", w.writes());
    }

    /// RFC 0012 §10.2: cut between the commit and the pull request, the
    /// retry finds the branch its own (both files, one commit) and resumes.
    #[tokio::test]
    async fn a_cut_path_resumes_on_its_own_branch() {
        let w = world("path-resume", true, false).await;
        w.forge.repos().pulls_fail = 1;
        let s = w
            .start(&w.max, &super::essai("nouveau-projet", "weebo"))
            .await;
        let url = s.body["authorizeUrl"].as_str().unwrap();
        for want in ["forge_down", "ok&pr=12"] {
            let (code, state) = w.forge.authorize(url, max());
            let (to, _, _) = w
                .callback(
                    &w.max,
                    s.cookie.as_deref(),
                    &format!("code={code}&state={state}"),
                )
                .await;
            assert_eq!(
                to,
                format!("/self-service/nouveau-projet?selfservice={want}")
            );
        }
        let commits = w
            .writes()
            .iter()
            .filter(|l| l.contains("/contents?"))
            .count();
        assert_eq!(commits, 1, "{:?}", w.writes());
    }

    /// No write right on the team repository: Forgejo's 403 is said as such.
    #[tokio::test]
    async fn forgejo_refusing_the_write_is_said() {
        let w = world("forbidden", true, false).await;
        w.forge.repos().forbidden = true;
        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/component?selfservice=forbidden"
        );
        assert!(w.forge.repos().branches.is_empty());
    }

    /// §10.2: Forgejo does not answer → `forge_down`, nothing written, the
    /// flow cookie kept for a retry.
    #[tokio::test]
    async fn forgejo_down_writes_nothing_and_says_so() {
        let w = world("down", true, true).await;
        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!(s.code, 200, "{}", s.body);
        let state = w.flow(s.cookie.as_deref().unwrap())["state"]
            .as_str()
            .unwrap()
            .to_owned();
        let (to, cookies, _) = w
            .callback(
                &w.max,
                s.cookie.as_deref(),
                &format!("code=abc&state={state}"),
            )
            .await;
        assert_eq!(to, "/self-service/component?selfservice=forge_down");
        assert!(cookies.iter().all(|c| !c.starts_with(PREFIX)));
        assert!(w.forge.seen().is_empty());
    }

    /// §4.1, §10.2: the OAuth2 client's files are missing → the button is
    /// disabled (`ready: false`), `pull-requests` → 503 `no_client`; removed
    /// between the click and the return → `invalid_client`.
    #[tokio::test]
    async fn missing_credentials_disable_phase_two_only() {
        let w = world("nocreds", false, false).await;
        let page = json(
            w.portal
                .get("/api/v1/self-service/offers", Some(&w.max))
                .await,
        )
        .await;
        assert_eq!(page["pullRequests"], json!({ "ready": false }));
        let s = w.start(&w.max, &weebo_image()).await;
        assert_eq!((s.code, s.body["error"].as_str()), (503, Some("no_client")));
        assert!(s.cookie.is_none());
        let res = w
            .post(
                "/api/v1/self-service/render",
                &w.max,
                &weebo_image(),
                Some(ORIGIN),
            )
            .await;
        assert_eq!(res.status(), 200, "phase 1 still works");

        let w = world("gone", true, false).await;
        let s = w.start(&w.max, &weebo_image()).await;
        std::fs::remove_file(w.dir.join("FORGEJO_CLIENT_SECRET")).unwrap();
        assert_eq!(
            w.back(&w.max, &s, max()).await,
            "/self-service/component?selfservice=invalid_client"
        );
        assert!(w.writes().is_empty());
    }

    /// §4.2: a flow cookie over 4000 bytes is refused before anything is set.
    #[tokio::test]
    async fn a_flow_cookie_over_4000_bytes_is_refused_up_front() {
        let w = world("big", true, false).await;
        let mut values = serde_json::Map::new();
        values.insert("metadata.name".into(), json!("big"));
        for i in 0..14 {
            values.insert(format!("spec.note{i}"), json!("n".repeat(256)));
        }
        let s = w
            .start(
                &w.max,
                &json!({ "offer": "notes", "team": "weebo", "values": values }),
            )
            .await;
        assert_eq!((s.code, s.body["error"].as_str()), (400, Some("too_large")));
        assert!(s.cookie.is_none());
    }

    /// §4.2 « double clic »: two clicks are two flows, two cookies, two
    /// suffixes, two branches, two pull requests.
    #[tokio::test]
    async fn a_double_click_makes_two_flows() {
        let w = world("double", true, false).await;
        let a = w.start(&w.max, &weebo_image()).await;
        let b = w.start(&w.max, &weebo_image()).await;
        assert_ne!(a.cookie, b.cookie);
        let (fa, fb) = (
            w.flow(a.cookie.as_deref().unwrap()),
            w.flow(b.cookie.as_deref().unwrap()),
        );
        assert_ne!(fa["suffix"], fb["suffix"]);
        assert_eq!(
            w.back(&w.max, &a, max()).await,
            "/self-service/component?selfservice=ok&pr=12"
        );
        assert_eq!(
            w.back(&w.max, &b, max()).await,
            "/self-service/component?selfservice=ok&pr=13"
        );
        assert_eq!(w.forge.repos().branches.len(), 2);
    }
}
