{{- define "weebo-portail.labels" -}}
app.kubernetes.io/part-of: weebo-portail
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ .Chart.Name }}-{{ .Chart.Version }}
{{- end }}

{{/* Non-root, read-only, no capability: the images run as 65532 (Containerfile). */}}
{{- define "weebo-portail.podSecurityContext" -}}
runAsNonRoot: true
runAsUser: 65532
runAsGroup: 65532
seccompProfile:
  type: RuntimeDefault
{{- end }}

{{- define "weebo-portail.containerSecurityContext" -}}
allowPrivilegeEscalation: false
readOnlyRootFilesystem: true
capabilities:
  drop: [ALL]
{{- end }}

{{/* The operator's TOML (RFC 0007 §4.1), no secret. */}}
{{- define "weebo-portail.operatorConfig" -}}
health_listen = "0.0.0.0:8081"

[catalog]
resync_seconds = {{ int .Values.catalog.resyncSeconds }}
public_namespace = {{ .Values.catalog.publicNamespace | quote }}
unclaimed_namespace = {{ .Values.catalog.unclaimedNamespace | quote }}
platform_namespace = {{ .Values.catalog.platformNamespace | quote }}
platform_app_projects = {{ .Values.catalog.platformAppProjects | default list | toJson }}

[features.argocd]
enabled = {{ .Values.operator.argocd.enabled }}
namespace = {{ .Values.operator.argocd.namespace | quote }}
url = {{ .Values.operator.argocd.url | quote }}
{{- range .Values.operator.forges }}

[[forges]]
id = {{ required "operator.forges[].id is required" .id | quote }}
kind = {{ .kind | default "forgejo" | quote }}
base_url = {{ required "operator.forges[].baseUrl is required" .baseUrl | quote }}
{{- if eq (.kind | default "forgejo") "github" }}
app_id = {{ required "operator.forges[].appId is required for a github forge" .appId | int64 }}
app_private_key_file = {{ printf "/run/secrets/forges/%s" .id | quote }}
{{- else }}
token_file = {{ printf "/run/secrets/forges/%s" .id | quote }}
{{- end }}
{{- if and $.Values.operator.forgeCaConfigMap (eq (.kind | default "forgejo") "forgejo") }}
ca_file = "/run/forge-ca/ca.crt"
{{- end }}
allowed_owners = {{ required "operator.forges[].allowedOwners is required" .allowedOwners | toJson }}
poll_seconds = {{ int (.pollSeconds | default 900) }}
{{- end }}
{{- if .Values.operator.forgejoCr.enabled }}

[features.forgejo-cr]
enabled = true
forge = {{ .Values.operator.forgejoCr.forge | quote }}
{{- end }}
{{- with .Values.operator.technologies }}
{{- if .enabled }}

[features.technologies]
enabled = true
eol_url = {{ .eolUrl | quote }}
eol_refresh = {{ .eolRefresh | quote }}
eol_max_age = {{ .eolMaxAge | quote }}
eol_grace = {{ .eolGrace | quote }}
{{- end }}
{{- end }}
{{- if .Values.operator.build.enabled }}

[features.build]
enabled = true
lint_contexts = {{ .Values.operator.build.lintContexts | toJson }}
{{- end }}
{{- if .Values.operator.workspaceUsage.enabled }}

[features.workspace_usage]
enabled = true
longhorn_namespace = {{ .Values.operator.workspaceUsage.longhornNamespace | quote }}
{{- end }}
{{- if .Values.operator.interfaces.enabled }}

[features.interfaces]
enabled = true
{{- end }}
{{- if .Values.operator.operations.enabled }}

[features.operations]
enabled = true
dashboard_url = {{ .Values.operator.operations.dashboardUrl | quote }}
{{- end }}
{{- range $source := list "angos" "batlehub" "authentik" }}
{{- if (index $.Values.operator $source).enabled }}

[features.{{ $source }}]
enabled = true
{{- end }}
{{- end }}
{{- end }}

{{/* The portal's TOML (RFC 0007 §4.1); secrets are files, never values. */}}
{{- define "weebo-portail.portalConfig" -}}
[server]
listen = "0.0.0.0:8080"
health_listen = "0.0.0.0:8081"
public_url = {{ .Values.portal.publicUrl | quote }}
static_dir = "/app/ui/dist"

[auth]
issuer = {{ .Values.portal.auth.issuer | quote }}
client_id = {{ .Values.portal.auth.clientId | quote }}
client_secret_file = "/run/secrets/oidc/client_secret"
kube_audience = {{ .Values.portal.auth.kubeAudience | quote }}
session_key_file = "/run/secrets/session/key"
{{- if .Values.portal.auth.caConfigMap }}
ca_file = "/run/oidc-ca/ca.crt"
{{- end }}

[kube]
api_url = {{ .Values.portal.kube.apiUrl | quote }}
ca_file = "/run/kube/ca.crt"

[catalog]
public_namespace = {{ .Values.catalog.publicNamespace | quote }}
show_eol = {{ .Values.portal.showEol }}
platform_namespace = {{ .Values.catalog.platformNamespace | quote }}
{{- with .Values.portal.dashboard }}

[features.dashboard]
enabled = {{ .enabled }}
workspace_namespace = {{ .workspaceNamespace | quote }}
che_url = {{ .cheUrl | quote }}
dormant_after = {{ .dormantAfter | quote }}
volume_watch = {{ .volumeWatch }}
log_tail_lines = {{ .logTailLines | int }}
{{- end }}
{{- end }}
