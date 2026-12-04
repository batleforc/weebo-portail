#!/usr/bin/env bash
# Assertions on a rendered chart (task chart:test), RFC 0007 §5.1, §6.2-§6.4:
#   - no Role/ClusterRole grants `secrets`, the `impersonate` verb or `*`;
#   - no binding names the portal's ServiceAccount (the portal has no right,
#     §6.P.9), and the only ServiceAccount ever bound is catalog-operator;
#   - the portal never mounts a ServiceAccount token;
#   - catalog-reader reads catalog.weebo.io only, and is bound to a Group;
#   - catalog-index-reader gets the catalog-index ConfigMap, by name, only;
#   - catalog-operator-grants exists, fails closed, and is bound with Deny;
#   - catalog-operator-components (the operator only touches the finalizer
#     of a team's Component) exists, fails closed, and is bound with Deny;
#   - the operator's FQDN egress names only api.github.com, gitlab.com or
#     a forge's host on 443 (decision Q9), never a pattern;
#   - catalog-build-reader (RFC 0008 §6.2) reads catalogbuilds only, and the
#     chart binds it to Groups only (catalog-public, catalog-platform);
#     catalog-operations-reader (phase 5) likewise for catalogoperations,
#     and catalog-panel-reader (RFC 0020 §6.4) for catalogpanels;
#   - catalog-operator-rbac (roles, rolebindings, and the team's
#     catalogbuilds and catalogoperations) exists and is never
#     bound cluster-wide: the operator writes RBAC only where a team
#     namespace binds it (§6.2);
#   - threat T9 (RFC 0009): the operator's cluster-wide ClusterRole has no
#     rule on roles nor rolebindings; workspace-usage-reader reads
#     workspaceusages only and the chart never binds it (weebo-si's user-app
#     does); catalog-operator-workspace-usage exists, fails closed, and is
#     bound with Deny;
#   - the operator's cluster-wide ClusterRole only reads what it observes:
#     every rule outside catalog.weebo.io is get/list/watch (RFC 0007 phase
#     4: the angos, BatleHub and Authentik CRs are read, never written);
#   - RFC 0010 §7.2: catalog-selfservice-reader reads selfserviceoffers
#     only (get, list) and is bound to Groups only; no role but the
#     operator's writes selfserviceoffers or their status (threat T13);
#     catalog-operator-appprojects only lists appprojects; the operator gets
#     CRDs by name only, never all of them;
#   - catalog-operator-grants-delete exists, fails closed, bound with Deny;
#     the operator reads no Application nor Longhorn volume cluster-wide;
#   - the portal's CiliumNetworkPolicy lets nothing out to the Internet
#     (no FQDN, CIDR or world entity, §6.P.11); the operator has one too.
# Prints one line per violation and exits with their count (0: clean).
# Usage: assert-render.sh <rendered.yaml>
#        assert-render.sh --self-test   (the checks can fail: a fixture that
#        breaks each rule once must give exactly 39 violations)
set -euo pipefail

if [ "${1:-}" = --self-test ]; then
  # Written to a temp file, not committed: as a manifest it is the insecure
  # RBAC that Trivy's misconfig scan rightly refuses.
  fixture=$(mktemp --suffix=.yaml)
  trap 'rm -f "$fixture"' EXIT
  cat > "$fixture" <<'FIXTURE'
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: too-much }
rules:
  - apiGroups: [""]
    resources: [secrets]
    verbs: [get]
  - apiGroups: [""]
    resources: [users]
    verbs: [impersonate]
  - apiGroups: ["*"]
    resources: ["*"]
    verbs: ["*"]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: RoleBinding
metadata: { name: portal-reads, namespace: portal }
roleRef: { apiGroup: rbac.authorization.k8s.io, kind: ClusterRole, name: too-much }
subjects:
  - { kind: ServiceAccount, name: portal, namespace: portal }
---
apiVersion: v1
kind: ServiceAccount
metadata: { name: portal, namespace: portal }
---
apiVersion: apps/v1
kind: Deployment
metadata: { name: portal, namespace: portal }
spec:
  selector: { matchLabels: { app: portal } }
  template:
    metadata: { labels: { app: portal } }
    spec:
      serviceAccountName: portal
      containers: [{ name: portal, image: portal }]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: catalog-reader }
rules:
  - apiGroups: [catalog.weebo.io]
    resources: [components]
    verbs: [get, update]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: RoleBinding
metadata: { name: catalog-reader, namespace: catalog-public }
roleRef: { apiGroup: rbac.authorization.k8s.io, kind: ClusterRole, name: catalog-reader }
subjects:
  - { kind: User, name: someone }
---
apiVersion: rbac.authorization.k8s.io/v1
kind: Role
metadata: { name: catalog-index-reader, namespace: catalog-public }
rules:
  - apiGroups: [""]
    resources: [configmaps]
    verbs: [get]
---
apiVersion: admissionregistration.k8s.io/v1
kind: ValidatingAdmissionPolicy
metadata: { name: catalog-operator-grants }
spec:
  failurePolicy: Ignore
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRoleBinding
metadata: { name: everywhere }
roleRef: { apiGroup: rbac.authorization.k8s.io, kind: ClusterRole, name: catalog-operator-rbac }
subjects:
  - { kind: ServiceAccount, name: catalog-operator, namespace: portal }
---
apiVersion: cilium.io/v2
kind: CiliumNetworkPolicy
metadata: { name: catalog-operator-wide, namespace: portal }
spec:
  endpointSelector: { matchLabels: { app.kubernetes.io/name: catalog-operator } }
  egress:
    - toFQDNs: [{ matchPattern: "*.github.com" }]
      toPorts: [{ ports: [{ port: "443", protocol: TCP }] }]
---
apiVersion: cilium.io/v2
kind: CiliumNetworkPolicy
metadata: { name: portal, namespace: portal }
spec:
  endpointSelector: { matchLabels: { app.kubernetes.io/name: portal } }
  egress:
    - toFQDNs: [{ matchName: api.github.com }]
    - toEntities: [world]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: catalog-operator }
rules:
  - apiGroups: [rbac.authorization.k8s.io]
    resources: [rolebindings]
    verbs: [create]
  - apiGroups: [angos.weebo.io]
    resources: [angosrepositories]
    verbs: [get, patch]
  - apiGroups: [argoproj.io]
    resources: [applications]
    verbs: [get, list, watch]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRoleBinding
metadata: { name: usage-everyone }
roleRef: { apiGroup: rbac.authorization.k8s.io, kind: ClusterRole, name: workspace-usage-reader }
subjects:
  - { apiGroup: rbac.authorization.k8s.io, kind: Group, name: everyone }
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: catalog-operations-reader }
rules:
  - apiGroups: [catalog.weebo.io]
    resources: [catalogoperations, catalogbuilds]
    verbs: [get]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: catalog-panel-reader }
rules:
  - apiGroups: [catalog.weebo.io]
    resources: [catalogpanels, components]
    verbs: [get]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: catalog-selfservice-reader }
rules:
  - apiGroups: [catalog.weebo.io]
    resources: [selfserviceoffers]
    verbs: [get, update]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRoleBinding
metadata: { name: catalog-selfservice-reader }
roleRef: { apiGroup: rbac.authorization.k8s.io, kind: ClusterRole, name: catalog-selfservice-reader }
subjects:
  - { apiGroup: rbac.authorization.k8s.io, kind: User, name: someone }
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: offer-forger }
rules:
  - apiGroups: [catalog.weebo.io]
    resources: [selfserviceoffers/status]
    verbs: [patch]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: Role
metadata: { name: catalog-operator-appprojects, namespace: argocd }
rules:
  - apiGroups: [argoproj.io]
    resources: [appprojects]
    verbs: [list, delete]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata: { name: catalog-operator }
rules:
  - apiGroups: [apiextensions.k8s.io]
    resources: [customresourcedefinitions]
    verbs: [get]
---
apiVersion: rbac.authorization.k8s.io/v1
kind: Role
metadata: { name: catalog-operator-leader, namespace: portal }
rules:
  - apiGroups: [coordination.k8s.io]
    resources: [leases]
    verbs: [get, update, delete]
FIXTURE
  set +e
  "$0" "$fixture" 2>/dev/null
  n=$?
  set -e
  # secrets, impersonate, * resource, * verb, portal binding, account token,
  # pod token, catalog-reader verb, binding to a non-Group, index-reader
  # without resourceNames, policy fails open, policy unbound, FQDN egress,
  # world egress, operator policy missing, catalog-operator-rbac missing,
  # catalog-operator-rbac bound cluster-wide, catalog-operator-components
  # missing, catalog-operator-components unbound, operator FQDN pattern,
  # catalog-build-reader missing, operator RBAC cluster-wide,
  # workspace-usage-reader missing, workspace-usage-reader bound by the
  # chart, catalog-operator-workspace-usage missing and unbound, the
  # operator writing a brick it observes, catalog-operations-reader reading
  # more than catalogoperations; catalog-selfservice-reader writing (twice:
  # its own rule and the one on every role but the operator's), bound
  # to a User, another role writing an offer's status, the AppProjects
  # Role deleting, every CRD readable by the operator, the leader Role
  # writing any Lease;
  # catalog-operator-grants-delete missing and unbound, the Applications
  # read cluster-wide.
  [ "$n" = 39 ] || { echo "self-test: $n violations in the fixture, expected 39" >&2; exit 1; }
  echo "self-test: the 39 violations of the fixture are found"
  exit 0
fi

violations=$(yq -o=json -I=0 '.' "$1" | jq -rs '
  map(select(. != null)) as $docs
  | def kind($k): $docs[] | select(.kind == $k);
    def named($k; $n): $docs[] | select(.kind == $k and .metadata.name == $n);
    def require($k; $n): if any($docs[]; .kind == $k and .metadata.name == $n) then empty else "\($k) \($n) missing" end;
  ((kind("Role"), kind("ClusterRole")) | .rules[]?
      | ((.resources // [])[] | select(. == "secrets" or . == "*") | "role \(.) resource"),
        ((.verbs // [])[] | select(. == "impersonate" or . == "*") | "role \(.) verb")),
  ((kind("RoleBinding"), kind("ClusterRoleBinding")) | .subjects[]?
      | select(.kind == "ServiceAccount")
      | if .name == "portal" then "binding names the portal account"
        elif .name != "catalog-operator" then "binding names the account \(.name)"
        else empty end),
  (named("ServiceAccount"; "portal") | select(.automountServiceAccountToken != false) | "portal account mounts its token"),
  (named("Deployment"; "portal") | select(.spec.template.spec.automountServiceAccountToken != false) | "portal pod mounts a token"),
  require("Deployment"; "portal"),
  require("ClusterRole"; "catalog-reader"),
  (named("ClusterRole"; "catalog-reader") | .rules[]
      | select((.apiGroups != ["catalog.weebo.io"])
               or any(.resources[]; . != "components" and . != "resources")
               or any(.verbs[]; . != "get" and . != "list" and . != "watch"))
      | "catalog-reader grants more than catalog reads"),
  require("RoleBinding"; "catalog-reader"),
  (named("RoleBinding"; "catalog-reader") | .subjects[] | select(.kind != "Group") | "catalog-reader bound to a \(.kind), not the readers group"),
  require("Role"; "catalog-index-reader"),
  (named("Role"; "catalog-index-reader") | .rules[]
      | select(.resources != ["configmaps"] or .verbs != ["get"] or .resourceNames != ["catalog-index"])
      | "catalog-index-reader is not get on catalog-index by name"),
  require("ClusterRole"; "catalog-build-reader"),
  (named("ClusterRole"; "catalog-build-reader") | .rules[]
      | select(.apiGroups != ["catalog.weebo.io"] or .resources != ["catalogbuilds"]
               or any(.verbs[]; . != "get" and . != "list" and . != "watch"))
      | "catalog-build-reader grants more than reading catalogbuilds"),
  (named("RoleBinding"; "catalog-build-reader") | .subjects[] | select(.kind != "Group") | "catalog-build-reader bound to a \(.kind), not a group"),
  require("ClusterRole"; "catalog-operations-reader"),
  (named("ClusterRole"; "catalog-operations-reader") | .rules[]
      | select(.apiGroups != ["catalog.weebo.io"] or .resources != ["catalogoperations"]
               or any(.verbs[]; . != "get" and . != "list" and . != "watch"))
      | "catalog-operations-reader grants more than reading catalogoperations"),
  (named("RoleBinding"; "catalog-operations-reader") | .subjects[] | select(.kind != "Group") | "catalog-operations-reader bound to a \(.kind), not a group"),
  require("ClusterRole"; "catalog-panel-reader"),
  (named("ClusterRole"; "catalog-panel-reader") | .rules[]
      | select(.apiGroups != ["catalog.weebo.io"] or .resources != ["catalogpanels"]
               or any(.verbs[]; . != "get" and . != "list" and . != "watch"))
      | "catalog-panel-reader grants more than reading catalogpanels"),
  require("ValidatingAdmissionPolicy"; "catalog-operator-grants"),
  (named("ValidatingAdmissionPolicy"; "catalog-operator-grants") | select(.spec.failurePolicy != "Fail") | "catalog-operator-grants does not fail closed"),
  (if any($docs[]; .kind == "ValidatingAdmissionPolicyBinding" and .spec.policyName == "catalog-operator-grants" and (.spec.validationActions | index("Deny")))
   then empty else "catalog-operator-grants has no Deny binding" end),
  require("ValidatingAdmissionPolicy"; "catalog-operator-grants-delete"),
  (named("ValidatingAdmissionPolicy"; "catalog-operator-grants-delete") | select(.spec.failurePolicy != "Fail") | "catalog-operator-grants-delete does not fail closed"),
  (if any($docs[]; .kind == "ValidatingAdmissionPolicyBinding" and .spec.policyName == "catalog-operator-grants-delete" and (.spec.validationActions | index("Deny")))
   then empty else "catalog-operator-grants-delete has no Deny binding" end),
  (named("ClusterRole"; "catalog-operator") | .rules[] | select(any(.resources[]; . == "applications" or . == "volumes"))
      | "catalog-operator reads Applications or Longhorn volumes cluster-wide"),
  require("ValidatingAdmissionPolicy"; "catalog-operator-components"),
  (named("ValidatingAdmissionPolicy"; "catalog-operator-components") | select(.spec.failurePolicy != "Fail") | "catalog-operator-components does not fail closed"),
  (if any($docs[]; .kind == "ValidatingAdmissionPolicyBinding" and .spec.policyName == "catalog-operator-components" and (.spec.validationActions | index("Deny")))
   then empty else "catalog-operator-components has no Deny binding" end),
  ($docs[] | select(.kind == "CiliumNetworkPolicy" and .spec.endpointSelector.matchLabels["app.kubernetes.io/name"] == "catalog-operator")
      | .spec.egress[]? | select(has("toFQDNs"))
      | ((.toFQDNs[] | select(has("matchName") | not) | "operator egress by FQDN pattern"),
         (select([.toPorts[]?.ports[]?.port] != ["443"]) | "operator FQDN egress on a port other than 443"))),
  require("ClusterRole"; "catalog-operator-rbac"),
  (named("ClusterRole"; "catalog-operator-rbac") | .rules[]
      | select((.apiGroups != ["rbac.authorization.k8s.io"] or any(.resources[]; . != "roles" and . != "rolebindings"))
               and (.apiGroups != ["catalog.weebo.io"] or any(.resources[]; . != "catalogbuilds" and . != "catalogbuilds/status"
                                                                   and . != "catalogoperations" and . != "catalogoperations/status"
                                                                   and . != "catalogpanels" and . != "catalogpanels/status")))
      | "catalog-operator-rbac grants more than roles, rolebindings, catalogbuilds, catalogoperations and catalogpanels"),
  (kind("ClusterRoleBinding") | select(.roleRef.name == "catalog-operator-rbac") | "catalog-operator-rbac bound cluster-wide"),
  (named("ClusterRole"; "catalog-operator") | .rules[]
      | select(any((.resources // [])[]; . == "roles" or . == "rolebindings"))
      | "catalog-operator writes RBAC cluster-wide"),
  (named("ClusterRole"; "catalog-operator") | .rules[]
      | select((.apiGroups | index("catalog.weebo.io") | not)
               and (.apiGroups | index("rbac.authorization.k8s.io") | not)
               and any(.verbs[]; . != "get" and . != "list" and . != "watch"))
      | "catalog-operator writes \(.resources | join(",")) it only observes"),
  require("ClusterRole"; "workspace-usage-reader"),
  (named("ClusterRole"; "workspace-usage-reader") | .rules[]
      | select(.apiGroups != ["catalog.weebo.io"] or .resources != ["workspaceusages"]
               or any(.verbs[]; . != "get" and . != "list" and . != "watch"))
      | "workspace-usage-reader grants more than reading workspaceusages"),
  ((kind("RoleBinding"), kind("ClusterRoleBinding")) | select(.roleRef.name == "workspace-usage-reader")
      | "workspace-usage-reader bound by the chart (weebo-si user-app binds it)"),
  require("ValidatingAdmissionPolicy"; "catalog-operator-workspace-usage"),
  (named("ValidatingAdmissionPolicy"; "catalog-operator-workspace-usage") | select(.spec.failurePolicy != "Fail") | "catalog-operator-workspace-usage does not fail closed"),
  (if any($docs[]; .kind == "ValidatingAdmissionPolicyBinding" and .spec.policyName == "catalog-operator-workspace-usage" and (.spec.validationActions | index("Deny")))
   then empty else "catalog-operator-workspace-usage has no Deny binding" end),
  require("ClusterRole"; "catalog-selfservice-reader"),
  (named("ClusterRole"; "catalog-selfservice-reader") | .rules[]
      | select(.apiGroups != ["catalog.weebo.io"] or .resources != ["selfserviceoffers"]
               or any(.verbs[]; . != "get" and . != "list"))
      | "catalog-selfservice-reader grants more than reading selfserviceoffers"),
  require("ClusterRoleBinding"; "catalog-selfservice-reader"),
  (named("ClusterRoleBinding"; "catalog-selfservice-reader") | .subjects[] | select(.kind != "Group") | "catalog-selfservice-reader bound to a \(.kind), not the readers group"),
  ((kind("Role"), kind("ClusterRole")) | select(.metadata.name != "catalog-operator") | .rules[]?
      | select(any((.resources // [])[]; startswith("selfserviceoffers"))
               and any((.verbs // [])[]; . != "get" and . != "list" and . != "watch"))
      | "a role other than catalog-operator writes selfserviceoffers"),
  require("Role"; "catalog-operator-leader"),
  (named("Role"; "catalog-operator-leader") | .rules[]
      | select(.apiGroups != ["coordination.k8s.io"] or .resources != ["leases"]
               or (.verbs != ["create"] and (.resourceNames != ["catalog-operator"] or any(.verbs[]; . != "get" and . != "update"))))
      | "catalog-operator-leader grants more than its own Lease"),
  (named("Role"; "catalog-operator-appprojects") | .rules[]
      | select(.apiGroups != ["argoproj.io"] or .resources != ["appprojects"] or .verbs != ["list"])
      | "catalog-operator-appprojects grants more than listing appprojects"),
  (named("ClusterRole"; "catalog-operator") | .rules[]
      | select(any((.resources // [])[]; . == "customresourcedefinitions")
               and (((.resourceNames // []) | length) == 0 or .verbs != ["get"]))
      | "catalog-operator reads CRDs other than by name"),
  require("CiliumNetworkPolicy"; "portal"),
  (named("CiliumNetworkPolicy"; "portal") | .spec.egress[]?
      | (select(has("toFQDNs") or has("toCIDR") or has("toCIDRSet")) | "portal egress to an address outside the cluster"),
        ((.toEntities // [])[] | select(. == "world" or . == "all") | "portal egress to entity \(.)")),
  require("CiliumNetworkPolicy"; "catalog-operator")
')
if [ -n "$violations" ]; then
  printf '%s\n' "$violations" >&2
  exit "$(printf '%s\n' "$violations" | wc -l)"
fi
