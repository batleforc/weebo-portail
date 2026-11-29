//! RFC 0010 phase 1 against a real apiserver, **as the operator's account**
//! with the chart's RBAC (self-service on): the offers pass reads the
//! AppProjects of `argocd`, the offers' CRDs and the named policies, and
//! writes one `SelfServiceOffer` per offer, which every signed-in user
//! reads. Open for a team only when its AppProject, the CRD and the policy
//! agree (T1); a policy the operator cannot read is `Unknown`, never
//! « allowed »; written on change only.

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test, with its message"
)]

use catalog_adapters_outbound::forgejo::ForgejoForge;
use catalog_adapters_outbound::self_service::KubeOffers;
use catalog_api::self_service::reason;
use catalog_api::{SelfServiceOffer, SelfServiceOfferSpec};
use catalog_application::self_service::{OffersPass, TeamRepos};
use k8s_openapi::api::core::v1::Namespace;
use kube::api::{Api, ListParams, PostParams};
use kube::{Client, ResourceExt};
use serde_json::{Value, json};
use testkit::chart::{apply_rbac, render_with};
use testkit::crds::{create, install};
use testkit::envtest::EnvTestCluster;
use testkit::world::{MAX, MOBILE, OPERATOR, READERS, SA_GROUPS, phase2};

const COMPONENT: &str = r#"{ "id": "component", "title": "Déclarer un projet",
  "kind": { "group": "catalog.weebo.io", "version": "v1alpha1", "kind": "Component" },
  "file": "selfservice-component-{name}.yaml",
  "fields": [
    { "path": "metadata.name", "label": "Nom", "type": "dns-label", "required": true },
    { "path": "spec.locations[0].slug", "label": "Dépôt", "type": "slug", "required": true } ] }"#;

fn offer(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// An organization offer (phase 3's kind, schemaless here) under `policy`.
fn organization(id: &str, policy_group: &str, policy_kind: &str) -> Value {
    json!({ "id": id, "title": "Créer une organisation Forgejo",
        "kind": { "group": "forgejo.weebo.io", "version": "v1alpha1", "kind": "ForgejoOrganization" },
        "policy": { "group": policy_group, "version": "v1alpha1", "kind": policy_kind },
        "file": "selfservice-forgejo-organization-{name}.yaml",
        "fields": [{ "path": "metadata.name", "label": "Nom", "type": "dns-label", "required": true }] })
}

async fn app_project(admin: &Client, team: &str, kinds: &[(&str, &str)]) {
    let list: Vec<Value> = kinds
        .iter()
        .map(|(g, k)| json!({ "group": g, "kind": k }))
        .collect();
    create(
        admin,
        json!({ "apiVersion": "argoproj.io/v1alpha1", "kind": "AppProject",
                "metadata": { "name": format!("team-{team}"), "namespace": "argocd" },
                "spec": { "namespaceResourceWhitelist": list } }),
    )
    .await
    .unwrap();
}

fn reasons(o: &SelfServiceOffer) -> Vec<(String, bool, String)> {
    o.status
        .as_ref()
        .unwrap()
        .teams
        .iter()
        .map(|t| (t.team.clone(), t.open, t.reason.clone()))
        .collect()
}

#[tokio::test]
async fn offers_follow_app_projects_crds_and_policies() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    let ns: Namespace =
        serde_json::from_value(json!({ "metadata": { "name": "argocd" } })).unwrap();
    Api::<Namespace>::all(admin.clone())
        .create(&PostParams::default(), &ns)
        .await
        .unwrap();
    install(&admin, "argoproj.io", "AppProject", "appprojects", true)
        .await
        .unwrap();
    install(
        &admin,
        "forgejo.weebo.io",
        "ForgejoNamespacePolicy",
        "forgejonamespacepolicies",
        false,
    )
    .await
    .unwrap();
    install(
        &admin,
        "authentik.weebo.io",
        "AuthentikNamespacePolicy",
        "authentiknamespacepolicies",
        false,
    )
    .await
    .unwrap();
    // The chart's values: component and org (its CRD get and its policy
    // list are granted); `org-unread`'s policy is not in the chart.
    let values = json!({ "selfService": { "enabled": true, "forge": "forgejo",
        "offers": [offer(COMPONENT), organization("org", "forgejo.weebo.io", "ForgejoNamespacePolicy")] } });
    let file = std::env::temp_dir().join(format!("selfservice-values-{}.yaml", std::process::id()));
    std::fs::write(&file, values.to_string()).unwrap();
    apply_rbac(
        &admin,
        &render_with(
            &[file.to_str().unwrap()],
            &["operator.forgejoCr.enabled=true"],
        )
        .unwrap(),
    )
    .await
    .unwrap();
    std::fs::remove_file(&file).unwrap();
    app_project(
        &admin,
        "weebo",
        &[
            ("catalog.weebo.io", "Component"),
            ("forgejo.weebo.io", "ForgejoOrganization"),
        ],
    )
    .await;
    app_project(
        &admin,
        "mobile",
        &[("hardening.weebo.io", "WeeboSiProject")],
    )
    .await;

    let offers: Vec<SelfServiceOfferSpec> = serde_json::from_value(json!([
        offer(COMPONENT),
        organization("org", "forgejo.weebo.io", "ForgejoNamespacePolicy"),
        organization(
            "org-unread",
            "authentik.weebo.io",
            "AuthentikNamespacePolicy"
        ),
    ]))
    .unwrap();
    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let run = |offers: Vec<SelfServiceOfferSpec>| {
        let operator = operator.clone();
        async move {
            OffersPass::new(
                KubeOffers::new(operator, "argocd".into()),
                offers,
                true,
                None::<TeamRepos<ForgejoForge>>,
            )
            .run(jiff::Timestamp::now())
            .await
        }
    };
    let get = |name: &'static str| {
        let admin = admin.clone();
        async move { Api::<SelfServiceOffer>::all(admin).get(name).await.unwrap() }
    };

    let r = run(offers.clone()).await;
    assert!(r.beat);
    assert_eq!(r.writes, 3);
    let component = get("component").await;
    assert_eq!(
        reasons(&component),
        [
            (
                "mobile".to_owned(),
                false,
                reason::NOT_IN_APP_PROJECT.to_owned()
            ),
            ("weebo".to_owned(), true, reason::OPEN.to_owned()),
        ]
    );
    let status = component.status.unwrap();
    assert_eq!(status.crd_version.as_deref(), Some("v1alpha1/1"));
    assert!(
        status
            .schema
            .unwrap()
            .pointer("/properties/spec/properties/locations")
            .is_some()
    );
    // The organization's CRD is not installed yet.
    assert_eq!(reasons(&get("org").await)[1].2, reason::CRD_MISSING);
    // The errors are only about the policy the chart does not grant.
    assert!(
        r.errors
            .iter()
            .all(|e| e.contains("AuthentikNamespacePolicy")),
        "{:?}",
        r.errors
    );

    // The CRD arrives; no policy object yet: allowed, policies being absent.
    install(
        &admin,
        "forgejo.weebo.io",
        "ForgejoOrganization",
        "forgejoorganizations",
        true,
    )
    .await
    .unwrap();
    run(offers.clone()).await;
    assert_eq!(
        reasons(&get("org").await)[1],
        ("weebo".to_owned(), true, reason::OPEN.to_owned())
    );
    // T1: the operator's policy denies team-weebo.
    create(
        &admin,
        json!({ "apiVersion": "forgejo.weebo.io/v1alpha1", "kind": "ForgejoNamespacePolicy",
                "metadata": { "name": "weebo-allow" },
                "spec": { "rules": [
                    { "namespaces": ["forgejo"], "allowedKinds": ["ForgejoOrganization"] },
                    { "namespaces": ["team-weebo"], "allowedKinds": ["ForgejoOrganization"], "effect": "Deny" } ] } }),
    )
    .await
    .unwrap();
    run(offers.clone()).await;
    assert_eq!(reasons(&get("org").await)[1].2, reason::DENIED_BY_POLICY);
    // A policy the operator may not list (403): Unknown, closed.
    let unread = get("org-unread").await;
    assert_eq!(
        reasons(&unread)[1],
        ("weebo".to_owned(), false, reason::UNKNOWN.to_owned())
    );

    // V4: an unchanged pass writes nothing.
    let before = get("component").await.resource_version();
    assert_eq!(run(offers.clone()).await.writes, 0);
    assert_eq!(get("component").await.resource_version(), before);

    // T8 (accepted): every signed-in user reads the offers; none writes one.
    for user in [MAX, MOBILE] {
        let as_user = cluster.client_as_user(user, &[READERS]).await.unwrap();
        let api = Api::<SelfServiceOffer>::all(as_user);
        assert_eq!(
            api.list(&ListParams::default()).await.unwrap().items.len(),
            3
        );
        let mut forged = get("component").await;
        forged.metadata.resource_version = None;
        forged.metadata.name = Some("forged".into());
        let refused = api.create(&PostParams::default(), &forged).await;
        assert!(
            matches!(refused, Err(kube::Error::Api(ref s)) if s.code == 403),
            "{refused:?}"
        );
    }

    // Off: every offer is swept (RFC 0010 §13).
    let r = OffersPass::new(
        KubeOffers::new(operator.clone(), "argocd".into()),
        offers,
        false,
        None::<TeamRepos<ForgejoForge>>,
    )
    .run(jiff::Timestamp::now())
    .await;
    assert_eq!(r.deletes, 3);
    let left = Api::<SelfServiceOffer>::all(admin.clone())
        .list(&ListParams::default())
        .await
        .unwrap();
    assert!(
        left.items.is_empty(),
        "{:?}",
        left.items
            .iter()
            .map(ResourceExt::name_any)
            .collect::<Vec<_>>()
    );
}
