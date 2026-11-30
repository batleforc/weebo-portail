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
| `weebo_catalog_selfservice_offers` | `state` | paires (offre, team) `open` et `closed` (RFC 0010 §10.1) |
| `weebo_portal_http_requests_total` | `route`, `method`, `status` | une requête du portail |
| `weebo_portal_http_request_duration_seconds` | `route` | sa durée |

`route` est le gabarit de la route (`/api/v1/components/{namespace}/{name}`),
ou `static` : jamais le chemin ni la requête (menace T16), donc ni nom de
projet, ni code OAuth. `crates/portal-http/tests/metrics.rs` le vérifie.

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
| Passe en échec | `increase(weebo_catalog_pass_total{result="error"}[30m]) > 2` | une forge, Argo CD ou Longhorn ne répond plus |
| Connexion cassée | `sum(rate(weebo_portal_http_requests_total{route=~"/auth/.*callback.*",status=~"5.."}[10m])) > 0` | Dex ou Forgejo refuse l'échange (dont `invalid_client`, RFC 0010 §10) |
| Portail en erreur | `sum(rate(weebo_portal_http_requests_total{status=~"5.."}[10m])) / sum(rate(weebo_portal_http_requests_total[10m])) > 0.05` | l'apiserver ou le relais ne répond plus |

## Non couvert

- Aucune métrique par appel de forge (weebo-forgejo en a : `metered.rs`).
- Les passes de l'opérateur ne sont pas vérifiées par un test : seul le
  portail l'est.
- Le journal du portail n'est en JSON qu'avec `LOG_FORMAT=json` (le chart
  le pose) ; hors chart, il est en texte.
