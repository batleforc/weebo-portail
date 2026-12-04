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
changelog = {{ .Values.operator.operations.changelog }}
{{- with .Values.operator.operations.dashboardUrl }}
dashboard_url = {{ . | quote }}
{{- end }}
{{- range .Values.operator.operations.links }}

[[features.operations.links]]
title = {{ .title | quote }}
url = {{ .url | quote }}
{{- end }}
{{- end }}
{{- $kinds := include "weebo-portail.alertKinds" . | fromJson }}
{{- with .Values.operator.alerts }}
{{- if .enabled }}

[features.alerts]
enabled = true
{{- $hooks := false }}
{{- range .sources }}{{ if .webhookAuth }}{{ $hooks = true }}{{ end }}{{ end }}
{{- if $hooks }}
webhook_listen = {{ printf "0.0.0.0:%v" .webhookPort | quote }}
{{- end }}
{{- range .sources }}

[[features.alerts.sources]]
id = {{ required "operator.alerts.sources[].id is required" .id | quote }}
kind = {{ required "operator.alerts.sources[].kind is required" .kind | quote }}
url = {{ required "operator.alerts.sources[].url is required" .url | quote }}
{{- if (ternary .token (index $kinds .kind | default false) (hasKey . "token")) }}
token_file = {{ printf "/run/secrets/alerts/%s" .id | quote }}
{{- end }}
link_hosts = {{ .linkHosts | default list | toJson }}
{{- with .namespaces }}
namespaces = {{ . | toJson }}
{{- end }}
{{- with .namespaceLabel }}
namespace_label = {{ . | quote }}
{{- end }}
{{- with .componentLabel }}
component_label = {{ . | quote }}
{{- end }}
{{- if .webhookAuth }}
webhook_secret_file = {{ printf "/run/secrets/alerts/%s-webhook" .id | quote }}
webhook_auth = {{ .webhookAuth | quote }}
webhook_from = {{ required (printf "operator.alerts.sources[%s].webhookFrom is required with webhookAuth" .id) .webhookFrom | quote }}
{{- end }}
{{- end }}
{{- end }}
{{- end }}
{{- range $source := list "angos" "batlehub" "authentik" }}
{{- if (index $.Values.operator $source).enabled }}

[features.{{ $source }}]
enabled = true
{{- end }}
{{- end }}
{{- with .Values.selfService }}
{{- if .enabled }}

{{ dict "features" (dict "self_service" (dict "enabled" true "forge" .forge "team_repo" .teamRepo "branch" .branch "offers" (.offers | default list))) | toToml }}
{{- end }}
{{- end }}
{{- range (include "weebo-portail.plugins" . | fromJson).items }}
{{- if ne (.manifest.side | default "operator") "portal" }}
{{- $id := .id }}
{{- $cfg := deepCopy (.values.config | default dict) }}
{{- $_ := set $cfg "enabled" true }}
{{- range (.manifest.needs | default dict).secrets }}
{{- $_ := set $cfg . (printf "/run/secrets/plugins/%s/%s" $id .) }}
{{- end }}

{{ dict "plugins" (dict $id $cfg) | toToml }}
{{- end }}
{{- end }}
{{- end }}

{{/* RFC 0020 §6.1: the enabled plugins, by id, with their manifest
({"items": [{id, values, manifest}]}, for fromJson). An id with no
manifest in plugins/ fails, enabled or not, as the operator would. */}}
{{- define "weebo-portail.plugins" -}}
{{- $items := list }}
{{- /* RFC 0020 §13: operator.checks.* are the plugins they became. */}}
{{- $plugins := deepCopy (.Values.plugins | default dict) }}
{{- range $id, $on := dict "branch-protection" .Values.operator.checks.branchProtection "runbook" .Values.operator.checks.runbook }}
{{- if and $on (not (hasKey $plugins $id)) }}{{ $_ := set $plugins $id (dict "enabled" true) }}{{ end }}
{{- end }}
{{- /* RFC 0020 §6.7: an offer with server_set and no behavior is the
deprecated alias of forgejo-org.owner, which turns the plugin on. */}}
{{- if .Values.selfService.enabled }}
{{- range (.Values.selfService.offers | default list) }}
{{- if and .server_set (not .behavior) (not (hasKey $plugins "forgejo-org")) }}{{ $_ := set $plugins "forgejo-org" (dict "enabled" true) }}{{ end }}
{{- end }}
{{- end }}
{{- range $id, $p := $plugins }}
{{- $m := $.Files.Get (printf "plugins/%s.yaml" $id) }}
{{- if not $m }}{{ fail (printf "plugins.%s: no such plugin in this chart" $id) }}{{ end }}
{{- if $p.enabled }}
{{- $manifest := fromYaml $m }}
{{- if and ($manifest.needs | default dict).secrets (not $p.secret) }}{{ fail (printf "plugins.%s.secret is required: its manifest needs secrets" $id) }}{{ end }}
{{- $items = append $items (dict "id" $id "values" $p "manifest" $manifest) }}
{{- end }}
{{- end }}
{{- dict "items" $items | toJson }}
{{- end }}

{{/* RFC 0020 §6.3: {kind: reads with a token} of the alerts port, the
core's (plugins/_kinds.yaml) and the enabled plugins' (provides.sources). */}}
{{- define "weebo-portail.alertKinds" -}}
{{- $kinds := dict }}
{{- range (.Files.Get "plugins/_kinds.yaml" | fromYaml).alerts }}{{ $_ := set $kinds .kind (.token | default false) }}{{ end }}
{{- range (include "weebo-portail.plugins" . | fromJson).items }}
{{- range ((.manifest.provides | default dict).sources | default list) }}
{{- if eq .port "alerts" }}{{ $_ := set $kinds .kind (.token | default false) }}{{ end }}
{{- end }}
{{- end }}
{{- $kinds | toJson }}
{{- end }}

{{/* RFC 0019 §6.2, RFC 0020 §6.1: the egress rule of one URL (JSON):
https by FQDN, its port or 443; http://<svc>.<ns>.svc to that namespace. */}}
{{- define "weebo-portail.egressRule" -}}
{{- $u := urlParse . }}
{{- $hostport := split ":" $u.host }}
{{- if eq $u.scheme "https" }}
{{- dict "toFQDNs" (list (dict "matchName" $hostport._0)) "toPorts" (list (dict "ports" (list (dict "port" ($hostport._1 | default "443") "protocol" "TCP")))) | toJson }}
{{- else }}
{{- $parts := splitList "." $hostport._0 }}
{{- dict "toEndpoints" (list (dict "matchLabels" (dict "k8s:io.kubernetes.pod.namespace" (index $parts 1)))) "toPorts" (list (dict "ports" (list (dict "port" ($hostport._1 | default "80") "protocol" "TCP")))) | toJson }}
{{- end }}
{{- end }}

{{/* The resource name of an offer's kind (RFC 0010 §6.1): `plural`, else the
lower-case kind plus `s`, `ies` after a consonant `y` (OfferKind::plural). */}}
{{- define "weebo-portail.plural" -}}
{{- if .plural }}{{ .plural }}
{{- else }}
{{- $k := lower .kind }}
{{- if regexMatch "[^aeiou]y$" $k }}{{ trimSuffix "y" $k }}ies{{ else }}{{ $k }}s{{ end }}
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
{{- with .hostBrick }}
host_brick = {{ . | quote }}
{{- end }}
{{- with .mirrorBrick }}
mirror_brick = {{ . | quote }}
{{- end }}
{{- end }}
{{- with .Values.portal.daily }}
{{- if or .message .memes }}

[features.daily]
{{- with .message }}
message = {{ . | quote }}
{{- end }}
{{- with .messageBy }}
message_by = {{ . | quote }}
{{- end }}
{{- if .memesConfigMap }}
memes_dir = "/run/daily-memes"
{{- end }}
{{- range .memes }}

[[features.daily.memes]]
file = {{ .file | quote }}
alt = {{ .alt | quote }}
{{- with .by }}
by = {{ . | quote }}
{{- end }}
{{- end }}
{{- end }}
{{- end }}
{{- with .Values.selfService }}
{{- if .enabled }}

{{- /* One table through toToml: the paths (RFC 0012) are nested lists. */}}
{{- $ss := dict "enabled" true "forge_url" .forgeUrl "team_repo" .teamRepo "branch" .branch }}
{{- if .openPullRequests }}
{{- $_ := set $ss "open_pull_requests" true }}
{{- $_ := set $ss "oauth_client_id_file" "/run/secrets/forgejo-oauth/FORGEJO_CLIENT_ID" }}
{{- $_ := set $ss "oauth_client_secret_file" "/run/secrets/forgejo-oauth/FORGEJO_CLIENT_SECRET" }}
{{- end }}
{{- with .paths }}
{{- $_ := set $ss "paths" . }}
{{- end }}
{{ dict "features" (dict "self_service" $ss) | toToml }}
{{- end }}
{{- end }}
{{- /* RFC 0020 §4.1: whether each plugin is on, its keys being the operator's. */}}
{{- range (include "weebo-portail.plugins" . | fromJson).items }}

[plugins.{{ .id }}]
enabled = true
{{- end }}
{{- end }}

{{/* RFC 0019 phase 3: "true" when a source of the alerts has a webhook. */}}
{{- define "weebo-portail.alertHooks" -}}
{{- if .Values.operator.alerts.enabled }}
{{- range .Values.operator.alerts.sources }}{{ if .webhookAuth }}true{{ end }}{{ end }}
{{- end }}
{{- end }}
