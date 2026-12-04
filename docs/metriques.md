# Les métriques du portail et de l'opérateur

Les deux binaires servent `GET /metrics` (format Prometheus, HTTP en clair)
sur un port à eux, `metrics.port` du chart (9090), par le socle du kit
(`weebo_kit_runtime::telemetry`, variable `WEEBO_METRICS_ADDR`). Avec
`OTEL_EXPORTER_OTLP_ENDPOINT`, les mêmes points partent aussi en OTLP, avec
les traces.

Le port n'est jamais derrière l'ingress. La `CiliumNetworkPolicy` du chart
le garde fermé tant que `networkPolicy.metricsFrom` ne nomme pas le
collecteur ; chaque pair n'atteint que ce port.

## Ce qui est mesuré

| Métrique | Étiquettes | Sens |
| --- | --- | --- |
| `weebo_catalog_pass_total` | `pass`, `result` | une passe de l'opérateur : `components`, `usage`, `offers`, et `catalog` pour le tour entier (`success` : source lue et index écrit) |
| `weebo_catalog_pass_duration_seconds` | `pass` | sa durée |
| `weebo_catalog_source_up` | `source` | 1 quand la source a répondu à ce tour, 0 sinon, pour chaque battement de la configuration : `argocd`, l'id de chaque forge, les sources de briques, `longhorn`, `self-service`, `alerts:<id>` (RFC 0007 §10.1 : `catalog_source_up` et `catalog_forge_up` en une seule série) |
| `weebo_catalog_leader` | aucune | 1 sur la réplique qui tient le `Lease` `catalog-operator` |
| `weebo_catalog_selfservice_offers` | `state` | paires (offre, team) `open` et `closed` (RFC 0010 §10.1) |
| `weebo_portal_http_requests_total` | `route`, `method`, `status` | une requête du portail |
| `weebo_portal_http_request_duration_seconds` | `route` | sa durée |
| `weebo_portal_selfservice_pull_requests_total` | `target`, `outcome` | une demande du self-service revenue de Forgejo (RFC 0012) : `target` est l'identifiant de l'offre ou du parcours, `outcome` l'issue (`ok`, `already`, `exists`, `denied`, `forge_down`…) |
| `weebo_catalog_component_ready_delay_seconds` | aucune | du `creationTimestamp` d'un `Component` à la passe qui le confirme pour la première fois (son descripteur lu) |
| `weebo_catalog_components` | `ready` | projets déclarés, `true` ou `false` (RFC 0007 §10.1) ; non mis à jour quand la liste des `Component` échoue |
| `weebo_catalog_grants` | aucune | `RoleBinding` que l'opérateur tient dans les namespaces de team (lecteurs, partages, onglets) ; non mis à jour quand les droits restent inchangés (liste des utilisateurs ou des teams en échec) |
| `weebo_catalog_checks` | `check`, `value` | projets par contrôle du `Component` et valeur (`todo`, `watch`, `unknown`, `ok`) (RFC 0008 §10.1) ; un contrôle disparu de tous les projets retombe à 0 |
| `weebo_catalog_deployments` | `state` | Applications Argo CD des projets par état de déploiement (RFC 0017 §10.1) : `up_to_date`, `behind`, `not_comparable`, `unknown` ; non mis à jour quand Argo CD n'a pas répondu ou que le CRD `Component` ne connaît pas encore les champs de la RFC 0017 |
| `weebo_catalog_changelog_reads_total` | `result` | `CHANGELOG.md` cherchés à un commit déployé (RFC 0017 §10.1) : `read` (lu à la forge), `cached` (servi par le cache, un commit ne change pas), `absent` (pas de fichier : release du tag au chemin 2), `unreadable` (> 1 Mio, binaire, non UTF-8 : condition `ChangelogUnreadable`) |
| `weebo_catalog_eol_up` | aucune | 1 quand la dernière lecture de la source de fin de vie a répondu (RFC 0008 §10.1) ; absente tant que rien n'a été lu |
| `weebo_catalog_eol_last_sync_seconds` | aucune | heure Unix de la dernière réponse de cette source : son âge, `time() - …`, tient lieu de battement |
| `weebo_plugin_up` | `plugin` | 1 quand le plugin a répondu sans paniquer pour chaque projet de la dernière passe (RFC 0020 §6.9) ; absente pour un plugin éteint ou sans projet |
| `weebo_plugin_refused_total` | `plugin`, `reason` | ce qu'un plugin a rendu et que le registre a refusé : `undeclared-check` (un check absent de son manifeste, T1), `undeclared-tab` (un onglet absent de son manifeste), `panel-too-large` (un panneau de plus de 64 Kio, remplacé par un bloc « contenu trop grand »), `panic` (ses checks et panneaux gardent leur dernière valeur) |
| `weebo_portal_logins_total` | `result` | un retour de connexion (RFC 0007 §10.1) : `success`, `denied` (refusé par la personne chez Dex), `invalid` (sans code, état ou cookie, ou session trop grosse), `refused` (jeton refusé), `error` (Dex n'a pas répondu à l'échange) |
| `weebo_portal_kube_requests_total` | `verb`, `status` | une requête à l'apiserver au nom de la personne : `verb` vaut `get`, `list`, `create` ; `status` est le code HTTP, ou `error` sans réponse |
| `weebo_portal_log_reads_total` | `status` | un « Vérifier le clone » passé le limiteur (RFC 0009 §10.1) : `read`, `refused`, `gone`, `no_clone`, `not_found`, `error` |
| `weebo_portal_diagnostics_total` | `diagnostic` | un log de clone lu, par diagnostic reconnu, ou `none` : ce qui ne se reconnaît pas encore |

Toutes les étiquettes sont des ensembles fermés écrits dans le code : ni
personne, ni team, ni projet, ni workspace. `check` est un nom de contrôle
de l'opérateur (`argocd`, `runtime-eol`…), jamais celui d'un statut de CI.

`route` est le gabarit de la route (`/api/v1/components/{namespace}/{name}`),
ou `static` : jamais le chemin ni la requête (menace T16), donc ni nom de
projet, ni code OAuth. `crates/portal-http/tests/metrics.rs` le vérifie.

`target` vient du cookie du flux, scellé par le portail après un rendu
réussi : c'est un identifiant de configuration, jamais un nom saisi ; sans
cookie, il vaut `unknown`. Ni personne, ni team, ni nom de projet.

### Métriques propres aux plugins

Déclarées dans les manifestes (`weebo_plugin_<id>_*`, RFC 0020 §6.9) ;
liste générée par `task recu`, voir [Les plugins](plugins.md).

<!-- plugin-metrics:start -->
Aucun plugin du dépôt ne déclare de métrique propre.
<!-- plugin-metrics:end -->

## Le self-service sert-il ?

Les deux dernières séries sont le critère de succès de la RFC 0012 :

| Question | Expression |
| --- | --- |
| Demandes abouties par offre ou parcours, sur 30 jours | `sum by (target) (increase(weebo_portal_selfservice_pull_requests_total{outcome="ok"}[30d]))` |
| Part des demandes qui échouent | `sum(increase(weebo_portal_selfservice_pull_requests_total{outcome!~"ok\|already"}[30d])) / sum(increase(weebo_portal_selfservice_pull_requests_total[30d]))` |
| Délai médian de confirmation d'un projet | `histogram_quantile(0.5, sum by (le) (rate(weebo_catalog_component_ready_delay_seconds_bucket[30d])))` |

Seuils proposés, à confirmer : au moins une demande par team dans le mois,
et une médiane de confirmation sous 30 minutes. Le délai compte depuis la
création du `Component` dans le cluster, donc après la fusion et la
synchronisation d'Argo CD ; il ne voit pas le temps de relecture de la pull
request. Le compteur ne voit que les demandes de la phase 2 : un YAML copié
à la main n'est pas compté.

## Dans weebo-si

Le collecteur `otel-node` découvre ses cibles par annotations du gabarit de
pod. Dans les valeurs du chart :

```yaml
podAnnotations:
  io.opentelemetry.discovery.metrics/enabled: "true"
  io.opentelemetry.discovery.metrics/scraper: "prometheus_simple"
  # Suffixée du port : le pod du portail en a trois.
  io.opentelemetry.discovery.metrics.9090/config: |
    collection_interval: "30s"
    endpoint: "`endpoint`"
    metrics_path: "/metrics"
networkPolicy:
  metricsFrom:
    - fromEndpoints:
        - matchLabels:
            k8s:io.kubernetes.pod.namespace: monitoring
            app.kubernetes.io/instance: otel-node
```

Les clés d'annotation sont celles que décrit
`2.argo/helm/monitoring/templates/otel/node-collector.yaml` ; à relire là-bas
avant de les poser, rien n'a été essayé sur le cluster.

## Alertes à brancher

Écrites en PromQL ; à traduire dans l'outil d'alerte du SI.

| Alerte | Expression | Pourquoi |
| --- | --- | --- |
| Catalogue en retard | `increase(weebo_catalog_pass_total{pass="catalog",result="success"}[30m]) == 0` | trois `resync` (600 s) sans tour réussi : les fiches vieillissent |
| Source muette | `min by (source) (max_over_time(weebo_catalog_source_up[30m])) == 0` | une forge, Argo CD ou une source de briques n'a pas répondu depuis trois tours (tuile ClickStack de la RFC 0007 §10.1) |
| Passe en échec | `increase(weebo_catalog_pass_total{result="error"}[30m]) > 2` | une forge, Argo CD ou Longhorn ne répond plus |
| Connexion cassée | `sum(rate(weebo_portal_http_requests_total{route="/auth/callback",status=~"5.."}[10m])) > 0` | Dex refuse l'échange. Le retour de Forgejo (`/auth/forgejo/callback`) répond toujours `303` : il ne se voit pas ici, mais à la ligne suivante |
| Identifiants OAuth2 de Forgejo refusés | `sum(increase(weebo_portal_selfservice_pull_requests_total{outcome="invalid_client"}[15m])) > 0` | avertissement (RFC 0010 §10.1) : l'application OAuth2 du portail a été supprimée ou son secret changé ; toute demande échoue jusqu'à ce qu'elle soit recréée (`docs/self-service.md`) |
| Dex en panne | `sum(increase(weebo_portal_logins_total{result="error"}[15m])) > 0` | RFC 0007 §10.2 : aucune nouvelle session tant que Dex ne répond pas |
| Apiserver injoignable | `sum(rate(weebo_portal_kube_requests_total{status="error"}[10m])) > 0` | le portail n'affiche plus rien : il n'a pas de copie |
| Fin de vie trop vieille | `time() - weebo_catalog_eol_last_sync_seconds > 7 * 86400` | au-delà d'`eol_max_age` (7 jours par défaut), `runtime-eol` vaut « inconnu » partout |
| Portail en erreur | `sum(rate(weebo_portal_http_requests_total{status=~"5.."}[10m])) / sum(rate(weebo_portal_http_requests_total[10m])) > 0.05` | l'apiserver ou le relais ne répond plus |

## Non couvert

- Aucune métrique par appel de forge (weebo-forgejo en a : `metered.rs`) :
  ni `catalog_forge_requests_total` (RFC 0007), ni
  `catalog_file_errors_total`, ni `catalog_status_writes_total` (RFC 0008),
  ni `catalog_workspace_usage_last_sync_seconds` (RFC 0009).
- Les séries de l'opérateur ne sont pas vérifiées à l'export ; ce qu'elles
  comptent l'est dans `application` (`the_first_confirmation_reports_its_delay_once`,
  `shares_follow_the_declaration_and_survive_a_failed_listing`,
  `the_argocd_check_follows_the_applications_of_confirmed_projects`,
  `a_cut_source_keeps_its_last_answer_until_max_age`). Celles du portail
  le sont dans `portal-http/tests/metrics.rs`.
- `verb` de `weebo_portal_kube_requests_total` se déduit de la méthode et
  de `limit=` (toute liste du relais en pose un) : un raccourci noté
  `shortcut:` dans `relay.rs`.
- Le journal du portail n'est en JSON qu'avec `LOG_FORMAT=json` (le chart
  le pose) ; hors chart, il est en texte.
