#!/usr/bin/env bash
# Assertions on a rendered chart (task chart:test), RFC 0007 §5.1 and §6.3:
#   - no Role/ClusterRole grants `secrets`, the `impersonate` verb or `*`;
#   - no binding names the portal's ServiceAccount (the portal has no right);
#   - the portal never mounts a ServiceAccount token.
# Prints one line per violation and exits with their count (0: clean).
# Usage: assert-render.sh <rendered.yaml>
#        assert-render.sh --self-test   (the checks can fail: a fixture that
#        breaks each rule once must give exactly 7 violations)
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
FIXTURE
  set +e
  "$0" "$fixture" 2>/dev/null
  n=$?
  set -e
  [ "$n" = 7 ] || { echo "self-test: $n violations in the fixture, expected 7 (secrets, impersonate, * resource, * verb, portal binding, account token, pod token)" >&2; exit 1; }
  echo "self-test: the 7 violations of the fixture are found"
  exit 0
fi

violations=$(yq -o=json -I=0 '.' "$1" | jq -rs '
  map(select(. != null)) as $docs
  | ($docs[] | select(.kind == "Role" or .kind == "ClusterRole") | .rules[]?
      | ((.resources // [])[] | select(. == "secrets" or . == "*") | "role \(.) resource"),
        ((.verbs // [])[] | select(. == "impersonate" or . == "*") | "role \(.) verb")),
    ($docs[] | select(.kind == "RoleBinding" or .kind == "ClusterRoleBinding") | .subjects[]?
      | select(.kind == "ServiceAccount" and .name == "portal") | "binding names the portal account"),
    ($docs[] | select(.kind == "ServiceAccount" and .metadata.name == "portal")
      | select(.automountServiceAccountToken != false) | "portal account mounts its token"),
    ($docs[] | select(.kind == "Deployment" and .metadata.name == "portal")
      | select(.spec.template.spec.automountServiceAccountToken != false) | "portal pod mounts a token"),
    (if any($docs[]; .kind == "Deployment" and .metadata.name == "portal") then empty else "portal Deployment missing" end)
')
if [ -n "$violations" ]; then
  printf '%s\n' "$violations" >&2
  exit "$(printf '%s\n' "$violations" | wc -l)"
fi
