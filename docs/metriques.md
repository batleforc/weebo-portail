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

`route` est le gabarit de la route (`/api/v1/components/{namespace}/{name}`),
ou `static` : jamais le chemin ni la requête (menace T16), donc ni nom de
projet, ni code OAuth. `crates/portal-http/tests/metrics.rs` le vérifie.

`target` vient du cookie du flux, scellé par le portail après un rendu
réussi : c'est un identifiant de configuration, jamais un nom saisi ; sans
cookie, il vaut `unknown`. Ni personne, ni team, ni nom de projet.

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
| Portail en erreur | `sum(rate(weebo_portal_http_requests_total{status=~"5.."}[10m])) / sum(rate(weebo_portal_http_requests_total[10m])) > 0.05` | l'apiserver ou le relais ne répond plus |

## Non couvert

- Aucune métrique par appel de forge (weebo-forgejo en a : `metered.rs`).
- Les compteurs de passes de l'opérateur ne sont pas vérifiés par un test ;
  le délai de confirmation l'est dans `application`
  (`the_first_confirmation_reports_its_delay_once`), pas son export.
- Le journal du portail n'est en JSON qu'avec `LOG_FORMAT=json` (le chart
  le pose) ; hors chart, il est en texte.
