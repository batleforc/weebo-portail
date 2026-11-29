//! The public copy against a real apiserver, **as the operator's account**
//! with the chart's RBAC and policies, and a recorded Forgejo (RFC 0007
//! §5.5, §6.2, phase 3). Envtest has no garbage collector: the cleanup
//! proven here is the finalizer and the sweep, which do not need one.
//! - §6.P.14: two teams, a public project of the same name → two copies
//!   `catalog-public/<namespace>.<name>`, readable by the readers group;
//!   the declaration deleted from Git → its copy goes with it;
//! - T6: back to `Team` → copy swept and finalizer withdrawn; an orphan
//!   copy is swept; the operator cannot change a team's Component beyond
//!   its finalizer (policy `catalog-operator-components`).

#![expect(
    clippy::unwrap_used,
    reason = "integration test helpers: a panic is a failed test, with its message"
)]

use std::collections::BTreeSet;

use catalog_adapters_outbound::components::{ForgejoMirrors, KubeComponents};
use catalog_adapters_outbound::forgejo::{ForgeToken, ForgejoForge};
use catalog_api::{Component, FINALIZER};
use catalog_application::components::{ComponentPass, ForgeEntry, Mirrors};
use catalog_domain::component::ForgeView;
use kube::api::{DeleteParams, ListParams, Patch, PatchParams, PostParams};
use kube::{Api, Client, ResourceExt};
use serde_json::json;
use testkit::envtest::EnvTestCluster;
use testkit::forgejo::RecordedForgejo;
use testkit::world::{IMAGE, MOBILE, OPERATOR, READERS, SA_GROUPS, declare, phase2};

type Pass = ComponentPass<KubeComponents, ForgejoForge, ForgejoMirrors>;

fn pass(operator: &Client, forge: &RecordedForgejo) -> Pass {
    let client = ForgejoForge::new(&forge.url, Some(ForgeToken::new("t".into())), None).unwrap();
    let view = ForgeView {
        id: "forgejo".into(),
        host: "git.weebo.poc".into(),
        allowed_owners: vec!["batleforc-org".into(), "weebo-si-operator".into()],
    };
    ComponentPass::new(
        KubeComponents::new(
            operator.clone(),
            "catalog-public".into(),
            "catalog-unclaimed".into(),
        ),
        vec![ForgeEntry::new(
            view,
            client,
            jiff::SignedDuration::from_secs(900),
        )],
        Some(Mirrors {
            source: ForgejoMirrors::new(operator.clone()),
            forge: "forgejo".into(),
        }),
    )
}

async fn visibility(admin: &Client, ns: &str, name: &str, v: &str) {
    Api::<Component>::namespaced(admin.clone(), ns)
        .patch(
            name,
            &PatchParams::default(),
            &Patch::Merge(json!({ "spec": { "visibility": v } })),
        )
        .await
        .unwrap();
}

async fn copies(admin: &Client) -> BTreeSet<String> {
    Api::<Component>::namespaced(admin.clone(), "catalog-public")
        .list(&ListParams::default())
        .await
        .unwrap()
        .items
        .iter()
        .map(ResourceExt::name_any)
        .collect()
}

fn finalized(c: &Component) -> bool {
    c.finalizers().iter().any(|f| f == FINALIZER)
}

#[tokio::test]
async fn public_copies_are_written_swept_and_follow_their_declaration() {
    let cluster = EnvTestCluster::start().await;
    phase2(&cluster).await;
    let admin = cluster.client();
    let forge = RecordedForgejo::start().await;
    declare(&admin, "team-weebo", "app", &[("forgejo", IMAGE)], &[]).await;
    declare(
        &admin,
        "team-mobile",
        "app",
        &[("forgejo", "weebo-si-operator/weebo-forgejo")],
        &[],
    )
    .await;
    visibility(&admin, "team-weebo", "app", "Public").await;
    visibility(&admin, "team-mobile", "app", "Public").await;
    // An orphan copy, left by a crash between two passes.
    let orphan: Component = serde_json::from_value(json!({
        "apiVersion": "catalog.weebo.io/v1alpha1", "kind": "Component",
        "metadata": { "name": "team-gone.x", "labels": {
            "app.kubernetes.io/managed-by": "catalog-operator",
            "catalog.weebo.io/origin": "published" } },
        "spec": { "locations": [{ "forge": "forgejo", "slug": IMAGE }] }
    }))
    .unwrap();
    Api::<Component>::namespaced(admin.clone(), "catalog-public")
        .create(&PostParams::default(), &orphan)
        .await
        .unwrap();

    let operator = cluster.client_as_user(OPERATOR, SA_GROUPS).await.unwrap();
    let mut pass = pass(&operator, &forge);
    let report = pass.run(jiff::Timestamp::now()).await;
    assert!(report.errors.is_empty(), "{report:?}");

    // §6.P.14: two teams, one name, two copies; the orphan is gone.
    assert_eq!(
        copies(&admin).await,
        BTreeSet::from(["team-mobile.app".to_owned(), "team-weebo.app".to_owned()])
    );
    let public: Api<Component> = Api::namespaced(admin.clone(), "catalog-public");
    let copy = public.get("team-weebo.app").await.unwrap();
    assert_eq!(copy.labels()["catalog.weebo.io/origin"], "published");
    assert_eq!(copy.labels()["catalog.weebo.io/source"], "team-weebo.app");
    assert!(copy.annotations().is_empty() && copy.owner_references().is_empty());
    let source = Api::<Component>::namespaced(admin.clone(), "team-weebo")
        .get("app")
        .await
        .unwrap();
    assert_eq!(copy.status, source.status);
    assert_eq!(copy.status.as_ref().unwrap().team.as_deref(), Some("weebo"));
    assert!(finalized(&source));
    // Every signed-in user reads the copy; not the declaration of another team.
    let reader = cluster.client_as_user(MOBILE, &[READERS]).await.unwrap();
    Api::<Component>::namespaced(reader.clone(), "catalog-public")
        .get("team-weebo.app")
        .await
        .unwrap();
    assert!(
        Api::<Component>::namespaced(reader, "team-weebo")
            .get("app")
            .await
            .is_err()
    );

    // T6: the operator may only touch its finalizer on a team's Component.
    // The policy is loaded asynchronously: wait for its first refusal.
    let op_weebo: Api<Component> = Api::namespaced(operator.clone(), "team-weebo");
    let mut refused = None;
    for _ in 0..50 {
        match op_weebo
            .patch(
                "app",
                &PatchParams::default(),
                &Patch::Merge(json!({ "spec": { "sharedWith": ["mobile"] } })),
            )
            .await
        {
            Err(e) => {
                refused = Some(e);
                break;
            }
            Ok(_) => {
                Api::<Component>::namespaced(admin.clone(), "team-weebo")
                    .patch(
                        "app",
                        &PatchParams::default(),
                        &Patch::Merge(json!({ "spec": { "sharedWith": null } })),
                    )
                    .await
                    .unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
    match refused.expect("the policy never refused a spec change") {
        kube::Error::Api(s) => assert!(
            s.message.contains("catalog-operator-components"),
            "refused, but not by the policy: {s:?}"
        ),
        other => panic!("{other:?}"),
    }
    let label = op_weebo
        .patch(
            "app",
            &PatchParams::default(),
            &Patch::Merge(json!({ "metadata": { "labels": { "x": "y" } } })),
        )
        .await;
    assert!(label.is_err(), "a label change passed");
    assert!(
        op_weebo
            .delete("app", &DeleteParams::default())
            .await
            .is_err()
    );

    // Back to Team: swept, finalizer withdrawn.
    visibility(&admin, "team-mobile", "app", "Team").await;
    let report = pass.run(jiff::Timestamp::now()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(
        copies(&admin).await,
        BTreeSet::from(["team-weebo.app".to_owned()])
    );
    let mobile = Api::<Component>::namespaced(admin.clone(), "team-mobile")
        .get("app")
        .await
        .unwrap();
    assert!(!finalized(&mobile));

    // §6.P.14: deleted from Git (Argo CD prunes it) → it waits for its
    // finalizer, the pass removes the copy, then the object is gone.
    let weebo: Api<Component> = Api::namespaced(admin.clone(), "team-weebo");
    weebo.delete("app", &DeleteParams::default()).await.unwrap();
    assert!(
        weebo
            .get("app")
            .await
            .unwrap()
            .metadata
            .deletion_timestamp
            .is_some()
    );
    let report = pass.run(jiff::Timestamp::now()).await;
    assert!(report.errors.is_empty(), "{report:?}");
    assert!(copies(&admin).await.is_empty());
    assert!(weebo.get_opt("app").await.unwrap().is_none());
}
