//! The `WorkspaceUsage` of each workspace namespace (RFC 0009 §5.2, §6.2):
//! the Longhorn volumes bound to its PVCs and its quotas, read by the
//! operator because the namespace's owner cannot. A Longhorn `Volume` is
//! untrusted input (any shape the apiserver holds): [`volume`] keeps only
//! what fits the bounds, the rest is dropped (cible de fuzz `longhorn_volume`).

use std::collections::BTreeMap;

use catalog_api::{MAX_USAGE_LINES, QuotaUsage, VolumeUsage, WorkspaceUsageStatus};
use serde_json::Value;

/// What the operator keeps of a Longhorn `Volume` (`volumes.longhorn.io`,
/// RFC 0009 [R4]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeView {
    pub namespace: String,
    pub pvc: String,
    pub size: u64,
    pub allocated: u64,
}

/// One resource of a `ResourceQuota`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaView {
    pub namespace: String,
    pub resource: String,
    pub used: String,
    pub hard: String,
}

/// Longest quantity kept (`100Gi`, `500m`).
const MAX_QUANTITY: usize = 64;

/// A lower-case DNS name of `max` characters at most (a namespace: 63, a
/// PVC or a resource name: 253).
fn dns(s: &str, max: usize) -> bool {
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    s.len() <= max
        && edge(s.chars().next())
        && edge(s.chars().last())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.'))
}

/// Bytes, as Longhorn writes them: `spec.size` is a string of digits,
/// `status.actualSize` a number (either form accepted).
fn bytes(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) if !s.is_empty() && s.len() <= 20 => s.parse().ok(),
        _ => None,
    }
}

/// A Longhorn `Volume` bound to a PVC: `spec.size`,
/// `status.actualSize`, `status.kubernetesStatus.namespace` and `.pvcName`
/// (RFC 0009 §6.2). `None` for anything else: unbound, size zero or
/// unreadable, names that are not DNS names. A missing `actualSize` is not
/// read as zero: the volume is then unknown, never « empty ».
pub fn volume(v: &Value) -> Option<VolumeView> {
    let k8s = v.pointer("/status/kubernetesStatus")?;
    let namespace = k8s.get("namespace")?.as_str()?;
    let pvc = k8s.get("pvcName")?.as_str()?;
    let size = bytes(v.pointer("/spec/size")).filter(|s| *s > 0)?;
    let allocated = bytes(v.pointer("/status/actualSize"))?;
    (dns(namespace, 63) && dns(pvc, 253)).then(|| VolumeView {
        namespace: namespace.to_owned(),
        pvc: pvc.to_owned(),
        size,
        allocated,
    })
}

/// A quota line, `None` past the bounds.
pub fn quota(namespace: &str, resource: &str, used: &str, hard: &str) -> Option<QuotaView> {
    let quantity = |q: &str| !q.is_empty() && q.len() <= MAX_QUANTITY && q.is_ascii();
    (dns(namespace, 63) && dns(resource, 253) && quantity(used) && quantity(hard)).then(|| {
        QuotaView {
            namespace: namespace.to_owned(),
            resource: resource.to_owned(),
            used: used.to_owned(),
            hard: hard.to_owned(),
        }
    })
}

/// `allocated / size` to the nearest percent, saturating.
pub fn percent(allocated: u64, size: u64) -> u32 {
    let (a, s) = (u128::from(allocated), u128::from(size));
    let p = a
        .saturating_mul(100)
        .saturating_add(s / 2)
        .checked_div(s)
        .unwrap_or(0);
    u32::try_from(p).unwrap_or(u32::MAX)
}

/// The `WorkspaceUsage` status of each of `namespaces`: its volumes and
/// quota lines, sorted, 32 of each at most. A namespace with neither still
/// gets one (empty): « read, nothing there » is not « unknown ».
pub fn usages(
    namespaces: &[String],
    volumes: &[VolumeView],
    quotas: &[QuotaView],
) -> BTreeMap<String, WorkspaceUsageStatus> {
    let mut out: BTreeMap<String, WorkspaceUsageStatus> = namespaces
        .iter()
        .map(|ns| (ns.clone(), WorkspaceUsageStatus::default()))
        .collect();
    for v in volumes {
        if let Some(s) = out.get_mut(&v.namespace) {
            s.volumes.push(VolumeUsage {
                pvc: v.pvc.clone(),
                size: v.size,
                percent: percent(v.allocated, v.size),
            });
        }
    }
    for q in quotas {
        if let Some(s) = out.get_mut(&q.namespace) {
            s.quota.push(QuotaUsage {
                resource: q.resource.clone(),
                used: q.used.clone(),
                hard: q.hard.clone(),
            });
        }
    }
    for s in out.values_mut() {
        s.volumes.sort_by(|a, b| a.pvc.cmp(&b.pvc));
        s.volumes.truncate(MAX_USAGE_LINES);
        s.quota
            .sort_by(|a, b| (&a.resource, &a.hard).cmp(&(&b.resource, &b.hard)));
        s.quota.truncate(MAX_USAGE_LINES);
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// RFC 0009 [R4], as `kubectl get volumes.longhorn.io -o json` shows it.
    fn longhorn(ns: &str, pvc: &str, actual: Value) -> Value {
        json!({
            "apiVersion": "longhorn.io/v1beta2", "kind": "Volume",
            "metadata": { "name": "pvc-1", "namespace": "longhorn" },
            "spec": { "size": "10737418240" },
            "status": { "actualSize": actual,
                        "kubernetesStatus": { "namespace": ns, "pvcName": pvc, "pvName": "pvc-1" } }
        })
    }

    #[test]
    fn a_bound_volume_is_read_with_its_rounded_percent() {
        let v = volume(&longhorn(
            "dev-ws-max",
            "storage-workspace1a2b",
            json!(10_030_194_688_u64),
        ))
        .unwrap();
        assert_eq!(v.size, 10_737_418_240);
        assert_eq!(percent(v.allocated, v.size), 93);
        // [R4]'s second volume: 7 315 705 856 → 68 %.
        assert_eq!(percent(7_315_705_856, 10_737_418_240), 68);
        // Snapshots can allocate past the size; never a division by zero.
        assert_eq!(percent(2, 1), 200);
        assert_eq!(percent(1, 0), 0);
        assert_eq!(percent(u64::MAX, 1), u32::MAX);
    }

    #[test]
    fn anything_unbound_unreadable_or_hostile_is_dropped() {
        let ok = longhorn("dev-ws-max", "claim-devworkspace", json!("42"));
        assert_eq!(volume(&ok).unwrap().allocated, 42);
        for bad in [
            longhorn("dev-ws-max", "storage-x", Value::Null),
            longhorn("dev-ws-max", "storage-x", json!(-1)),
            longhorn("dev-ws-max", "storage-x", json!("99999999999999999999999")),
            longhorn("Dev-WS", "storage-x", json!(1)),
            longhorn("dev-ws-max", "../secret", json!(1)),
            longhorn("dev-ws-max", "<script>", json!(1)),
            longhorn(&"a".repeat(64), "storage-x", json!(1)),
            json!({ "spec": { "size": "10" }, "status": { "actualSize": 1 } }),
            json!({ "spec": { "size": "0" }, "status": { "actualSize": 1,
                    "kubernetesStatus": { "namespace": "dev-ws-max", "pvcName": "p" } } }),
            json!([1, 2]),
        ] {
            assert_eq!(volume(&bad), None, "{bad}");
        }
    }

    #[test]
    fn quota_lines_are_bounded() {
        assert!(quota("dev-ws-max", "requests.storage", "20Gi", "100Gi").is_some());
        assert!(quota("dev-ws-max", "pods", "0", "20").is_some());
        assert!(quota("dev-ws-max", "pods", "", "20").is_none());
        assert!(quota("dev-ws-max", "pods", &"9".repeat(65), "20").is_none());
        assert!(quota("dev-ws-max", "Pods", "0", "20").is_none());
    }

    /// Only the workspace namespaces get one; each its own lines, sorted.
    #[test]
    fn each_workspace_namespace_gets_its_own_lines_only() {
        let ns = vec!["dev-ws-max".to_owned(), "dev-ws-empty".to_owned()];
        let vol = |ns: &str, pvc: &str| VolumeView {
            namespace: ns.into(),
            pvc: pvc.into(),
            size: 100,
            allocated: 85,
        };
        let out = usages(
            &ns,
            &[
                vol("dev-ws-max", "storage-b"),
                vol("dev-ws-max", "storage-a"),
                vol("team-weebo", "data"),
            ],
            &[
                quota("dev-ws-max", "requests.storage", "20Gi", "100Gi").unwrap(),
                quota("dev-ws-max", "pods", "0", "20").unwrap(),
                quota("monitoring", "pods", "9", "10").unwrap(),
            ],
        );
        assert_eq!(out.len(), 2);
        let max = &out["dev-ws-max"];
        let pvcs: Vec<&str> = max.volumes.iter().map(|v| v.pvc.as_str()).collect();
        assert_eq!(pvcs, ["storage-a", "storage-b"]);
        assert_eq!(max.volumes[0].percent, 85);
        let res: Vec<&str> = max.quota.iter().map(|q| q.resource.as_str()).collect();
        assert_eq!(res, ["pods", "requests.storage"]);
        assert_eq!(out["dev-ws-empty"], WorkspaceUsageStatus::default());
        let many: Vec<VolumeView> = (0..40)
            .map(|i| vol("dev-ws-max", &format!("storage-{i:02}")))
            .collect();
        assert_eq!(usages(&ns, &many, &[])["dev-ws-max"].volumes.len(), 32);
    }
}
