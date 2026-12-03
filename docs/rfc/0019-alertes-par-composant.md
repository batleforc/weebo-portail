# RFC 0019 — Les alertes en cours, par composant

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Implemented (2026-11-30 ; phases 1 à 5, PR #2 : `cd2b634`, `1fc3a65`, `bb8dfef`, `8055a6c`, `d493dd6`) ; ClickStack non livré |
| Short       | Alertes par composant                                         |
| Settles     | Comment le portail montre, sur la fiche d'un composant et dans « Ce qui bloque », les alertes en cours de la supervision (Alertmanager et Gatus d'abord ; Uptime Kuma ensuite ; Grafana et ClickStack sous condition, §15 décisions 6 et 7), sans privilège nouveau pour le portail |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5                                               |
| Created     | 2026-11-30                                                    |
| Supersedes  | —                                                             |
| Touches     | `crates/domain` (`alerts.rs` : rattachement, bornes, tri, sévérité), `crates/application` (port `AlertSource`, `components/operations.rs`), `crates/adapters-outbound` (un adaptateur par source, `http.rs`, `crd_knows_alerts`, `ArgoApplications`), `crates/catalog-api` (`CatalogOperationsStatus`, `CatalogIndex::updated_at`), `crates/operator` (`[features.alerts]`, écouteur du webhook), `crates/adapters-inbound` (`run` : réveil), `crates/portal-http` (`/me/dashboard`, onglet Exploitation), `ui` (`OperationsTab.vue`, `queue.ts`, `HomeQueue.vue`, `messages.ts`), chart (`operator.alerts`, NetworkPolicy, Service), CRD `CatalogOperations`, docs |
| Risk        | high                                                          |

> Document de référence (~8 000 mots, tableaux compris) : le §1, le §7 et le
> §15 suffisent pour décider. S'applique **après** la RFC 0018 (Accepted),
> dont il reprend `status.links`, la mise en page de l'onglet et le filtre
> par team de « Ce qui bloque ».

---

## 1. Summary

Aujourd'hui l'onglet Exploitation d'un projet ou d'une brique donne **un
lien** vers sa supervision, construit et jamais appelé (RFC 0008 phase 5,
[R1]) ; la RFC 0018 en fait une liste de liens. Pour savoir si quelque
chose sonne, il faut cliquer et chercher. Cette RFC fait lire par
**l'opérateur**, dans sa passe des projets, les alertes en cours des
sources de supervision configurées, et les écrit dans le `CatalogOperations`
du composant concerné, **dans la même écriture** que ses liens. Le portail
les lit comme il lit déjà l'onglet : avec le jeton de la personne, sous les
droits de `tabs.operations`.

Chaque source passe par un **port** `AlertSource` : ajouter une source,
c'est écrire un adaptateur. Alertmanager et Gatus sont livrés d'abord,
Uptime Kuma ensuite ; Grafana et ClickStack attendent un fait à constater
(§6.P.6, §15 décisions 6 et 7). Un **webhook entrant** sur l'opérateur
permet à une source de dire « quelque chose a changé » : il avance la passe
suivante, il n'apporte aucune donnée.

### Before / after

```toml
# configuration de l'opérateur, avec cette RFC
[features.alerts]
enabled = true
webhook_listen = "0.0.0.0:8090"

[[features.alerts.sources]]
id = "am"
kind = "alertmanager"
url = "http://alertmanager.monitoring.svc:9093"   # http : *.svc seulement
token_file = "/run/secrets/alerts/am"
webhook_secret_file = "/run/secrets/alerts/am-webhook"
webhook_auth = "bearer"
link_hosts = ["alertmanager.weebo.poc"]
# namespaces = ["team-weebo"]     (facultatif)
# namespace_label = "namespace"   (défaut)
# component_label = "service"     (défaut, comme le lien ClickStack)
```

```text
# aujourd'hui, onglet de weebo-portail
SUPERVISION
Ouvrir la supervision dans ClickStack ↗

# avec cette RFC (et la RFC 0018)
SUPERVISION
Alertes en cours · 2
 critique        HighErrorRate   depuis le 30/11 à 09:12   am ↗
 avertissement   PodRestarting   depuis le 30/11 à 06:40   am ↗
Runbook ↗
Supervision ↗   Tableau Grafana ↗
Contact de la team weebo : #weebo-astreinte sur le chat
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        O1["passe des projets"] -->|"lien construit"| C1["CatalogOperations"]
        C1 -->|"jeton de la personne"| P1["portail"]
    end
    subgraph W["avec cette RFC"]
        S["sources : Alertmanager, Gatus, Uptime Kuma (Grafana, ClickStack sous condition)"] -->|"lues dans la passe, en parallèle"| O2["passe des projets"]
        H["webhook (réveil seulement)"] -.->|"avance la passe suivante"| O2
        O2 -->|"une écriture : liens + alertes"| C2["CatalogOperations"]
        C2 -->|"jeton de la personne"| P2["portail"]
    end
```

Le portail n'appelle aucune source et ne reçoit rien : la seule surface
nouvelle est le webhook de l'opérateur, interne au cluster, qui ne fait
qu'avancer une passe.

---

## 2. Motivation

1. **Rien ne dit qu'un composant sonne.** `OperationsTab.vue` n'affiche que
   `dashboardUrl` [R1] ; un SRE devant la fiche d'un projet ne voit pas
   qu'une alerte critique court depuis une heure.
2. **« Ce qui bloque » ignore la supervision.** `queueOf`
   (`ui/src/queue.ts`, [R2]) assemble workspaces, CI en échec et
   contrôles ; aucune alerte n'y entre, alors que c'est la page du matin.
3. **Plusieurs outils, aucun point commun.** Alertmanager, Grafana, Gatus,
   Uptime Kuma et ClickStack ont chacun leur API et leur forme ; décision 2
   de l'exploitant du 2026-11-30 [R3] : un port, un adaptateur par source.
4. **L'interrogation seule arrive en retard.** Une passe tourne toutes les
   `resync_seconds` [R4] ; une alerte qui vient de partir attend la passe
   suivante. Décision 2 [R3] : un webhook pour déclencher un événement.

---

## 3. Goals / non-goals

**Goals**

- Les alertes **en cours** d'un composant, lisibles dans son onglet
  Exploitation et dans « Ce qui bloque », sous les mêmes droits que
  l'onglet, jamais dans la copie publique.
- Une source de plus = un adaptateur de plus derrière `AlertSource`.
- Une source muette ou jamais lue se voit : « source injoignable » ou
  « alertes non lues », jamais « aucune alerte ».
- Un webhook authentifié qui avance la passe.

**Non-goals**

- **Historique des alertes** : la supervision le garde ; le portail
  deviendrait sinon un stockage, contre la décision « pas de Redis » [R3].
- **Acquitter, faire taire, créer une alerte** : lecture seule.
- **Notifier** (courriel, chat) : c'est le métier d'Alertmanager.
- **Une fraîcheur à la seconde** : la fraîcheur est celle d'une passe ; le
  webhook avance la passe, il ne la remplace pas (§15 décision 9).
- **Prendre le corps du webhook comme donnée** : §15 décision 4.
- **Montrer une alerte non rattachée** à un composant : elle pourrait
  appartenir à une team que la personne ne lit pas (T5) ; seul son compte
  par namespace est montré.
- **Plusieurs répliques de l'opérateur** : il tourne seul (`replicas: 1`,
  `Recreate`, pas d'élection de chef, [R12]) ; limites et réveils du webhook
  vivent en mémoire pour ce seul pod.

---

## 4. User-facing design

### 4.1 Configuration

```toml
[features.alerts]
enabled = false                    # défaut : éteint
webhook_listen = "0.0.0.0:8090"    # facultatif ; absent : pas de webhook

[[features.alerts.sources]]
id = "gatus"                       # ^[a-z][a-z0-9-]{0,30}$, unique
kind = "gatus"                     # alertmanager | grafana | gatus | uptime-kuma | clickstack
url = "https://status.weebo.poc"
token_file = "/run/secrets/alerts/gatus"          # requis : alertmanager, grafana, uptime-kuma, clickstack ; facultatif : gatus
webhook_secret_file = "/run/secrets/alerts/gatus-hook"   # facultatif
webhook_auth = "bearer"            # hmac | bearer ; requis avec webhook_secret_file
link_hosts = ["status.weebo.poc"]  # hôtes des liens gardés ; vide : aucun lien
namespaces = ["team-weebo"]        # facultatif ; absent : tout namespace de team
webhook_from = "monitoring"        # namespace d'où vient l'appel ; requis avec webhook_secret_file
namespace_label = "namespace"      # alertmanager, grafana seulement
component_label = "service"        # alertmanager, grafana seulement
```

- **Éteint par défaut** : aucun appel sortant, aucun écouteur, aucun champ
  d'alerte. Allumée, la feature exige `[features.operations]` allumée :
  les alertes vivent dans `CatalogOperations` [R1].
- `webhook_listen` **absent** : aucun port ouvert, la lecture suit la passe.
  Une source **sans** `webhook_secret_file` refuse tout appel (`401`), même
  quand l'écouteur est ouvert : défaut fermé.
- `link_hosts` **absent ou vide** : aucun lien d'alerte n'est gardé (défaut
  fermé, T6). `namespaces` **absent** : tout namespace de team ; **vide** :
  refusé au démarrage (une source qui n'alimente personne est une faute).
- **Rattachement par source** (décision 12) :

  | `kind` | namespace | composant |
  | --- | --- | --- |
  | alertmanager, grafana | label `namespace_label` | label `component_label` |
  | gatus | `group` du point | `name` du point |
  | uptime-kuma | `monitor_name` de la forme `<namespace>/<composant>` | idem |
  | clickstack | selon §6.P (décision 6) | idem |

- Chart : `operator.alerts.enabled: false`, `operator.alerts.sources[]`,
  secrets montés en fichiers comme `token_file` des forges [R5].

### 4.2 Behaviour rules

- **Dans la passe des projets** (décision 9), avant la construction des
  `CatalogOperations` : toutes les sources sont lues **en parallèle**, 10 s
  par source et 15 s pour l'ensemble ; une source hors délai est muette pour
  cette passe. Seules les alertes **en cours** sont gardées (Alertmanager :
  `active=true&silenced=false&inhibited=false`, [R6] ; Gatus : dernier
  résultat en échec ; Uptime Kuma : `monitor_status` à 0).
- **Une écriture** : les alertes rattachées entrent dans le
  `CatalogOperationsStatus` que `status()` construit déjà
  (`components/operations.rs`, [R1]) ; `sweep_operations` compare le status
  entier et n'écrit que s'il change. Aucun horodatage par passe n'entre dans
  ce status (décision 10).
- **Rattachement**, deux règles distinctes :
  - **projet** : une alerte va au composant `(ns, nom)` selon le tableau du
    §4.1, si `ns` est un namespace de team, **dans `namespaces`** quand il
    est donné, et qu'un projet confirmé `nom` y existe ;
  - **brique** : une alerte `(ns, nom)` va à la brique dont l'Application
    s'appelle `nom` et a `ns` pour namespace de destination
    (`ApplicationView.destination_namespace`, nouveau). `ns` n'a pas à
    être un namespace de team, mais il est filtré par `namespaces` quand il
    est donné (contrôle de T5). L'alerte va au `CatalogOperations` de la
    brique (namespace de sa team ou `catalog-platform`, [R1]), qui n'existe
    que si la feature Build est allumée et la liste Argo CD lue ce tour
    (`operations::bricks`, `components.rs:913`) ; sinon l'alerte d'une
    brique est non rattachée et comptée comme telle ;
  - toute autre alerte est écartée.
- **Alertes non rattachées** : écartées, comptées par source
  (`catalog_alerts_unmatched`) ; si elles nomment un namespace de team
  connu, chaque `CatalogOperations` de ce namespace porte leur nombre
  (`alertsUnmatched`), sans nom ni texte. Une source qui rend des alertes
  dont **aucune** ne se rattache journalise un `warn` qui nomme les labels
  attendus.
- **Bornes** : 16 alertes par composant, critiques d'abord puis par
  ancienneté ; le reste est compté (`alertsTruncated`). Labels gardés : ceux
  du rattachement et `severity`, 64 au plus lus, le reste ignoré.
- **Sévérité** : `critical`, `warning`, `info`, `unknown` (toute autre
  valeur, ou absente). Gatus et Uptime Kuma : `warning`.
- **Textes** : `name` ≤ 128 et `summary` ≤ 256 caractères, caractères de
  contrôle **et de format** (Unicode Cf : bidi, largeur nulle) retirés.
  **Lien** : gardé seulement s'il passe `safe_link` [R8] et que son hôte est
  dans `link_hosts`.
- **Source muette** (erreur, délai, réponse hors forme) : ses alertes
  précédentes, relues dans le status existant, sont gardées marquées
  `stale` ; la condition `AlertSourceUnreachable` (source, depuis quand,
  cause courte **sans URL**) est posée ; le battement `alerts:<id>`
  n'avance pas [R4]. Au-delà de **24 h**, les alertes `stale` sont retirées
  et seule la condition reste. Jamais de liste vide à la place.
- **Liste des `CatalogOperations` en échec** (`store.operations()` rend une
  erreur) : les alertes précédentes ne peuvent pas être relues, donc
  **aucun** `CatalogOperations` n'est écrit ce tour, ni par la passe ni
  pour les alertes ; la condition et son « depuis quand » restent tels
  quels. Sans cela, une source muette plus une liste en échec écriraient
  une liste vide et remettraient à zéro le délai de 24 h.
- **`since`** : la date de début rendue par la source quand elle en a une
  (Alertmanager et Grafana : `startsAt`). Gatus et Uptime Kuma n'en rendent
  pas de stable : `since` est la **première fois vue**, reprise du status
  existant tant que l'alerte y est, posée à l'heure de la passe sinon. Une
  date qui changerait à chaque passe ferait réécrire chaque objet.
- **Secret illisible au démarrage** (`token_file`, `webhook_secret_file`
  absent, illisible, non UTF-8 ou trop court) : cette source seule est
  désactivée, condition `AlertSourceUnreachable` (cause `SecretUnreadable`),
  `catalog_alert_source_up = 0` ; le catalogue tourne (décision 14).
- **Aucune alerte** : l'UI dit « Aucune alerte en cours. » seulement si
  chaque source a un battement `alerts:<id>` récent (de moins de trois resyncs) et qu'aucune condition
  ne la dit muette ; sinon « Alertes non lues : … ».
- **Fraîcheur** : le battement `alerts:<id>` de `CatalogIndex` [R4] ; il
  n'entre **pas** dans `updated_at()` ni dans le bandeau du catalogue (comme
  `longhorn`, [R13]) : une supervision en panne ne dit pas le catalogue
  périmé. L'onglet affiche l'heure de lecture par source.
- **Webhook** : `POST /hooks/alerts/<id>` authentifié pose un signal qui
  fait partir la passe suivante sans attendre le minuteur ; au plus **une
  passe anticipée par 60 s**, les appels entre-temps sont absorbés. Le corps
  n'est jamais interprété. Une passe anticipée est une passe entière (forges
  comprises, avec leur cache ETag).
- **Source retirée de la configuration** : ses alertes et sa condition sont
  retirées à la passe suivante, son battement n'est plus gardé.
- **Feature éteinte** : tous les champs d'alerte sont retirés de chaque
  `CatalogOperations` à la passe suivante.
- **Copie publique** : `public_copy` (`operations.rs:81`, [R1]) retire tous
  les champs d'alerte ; un onglet public ne publie jamais ses alertes
  (décision 11).

### 4.3 Validation

Refusé au démarrage de l'opérateur (erreurs de **forme** : l'opérateur, seul
pod en `Recreate`, ne tourne pas, donc tout le catalogue s'arrête jusqu'à la
correction [R12]) :

| Condition | Message | Rationale |
| --- | --- | --- |
| `url` ni `https://<hôte>[:port]` ni `http://<svc>.<ns>.svc[:port]` ; hôte avec `@` ou `{` ; plus de 1 024 octets | `features.alerts.sources[am].url: https://<host> or http://<svc>.<ns>.svc only` | décision 15 ; même règle d'hôte que `dashboard_url` [R5] |
| `id` hors motif, ou en double | `features.alerts.sources[2].id: must match ^[a-z][a-z0-9-]{0,30}$ and be unique` | il nomme la route, le battement et la métrique |
| plus de 8 sources | `features.alerts.sources: 8 at most` | borne du coût d'une passe |
| `kind` inconnu | `features.alerts.sources[x].kind: alertmanager, grafana, gatus, uptime-kuma or clickstack` | aucun adaptateur |
| `webhook_secret_file` sans `webhook_auth` ou sans `webhook_from` | `features.alerts.sources[am]: webhook_secret_file needs webhook_auth and webhook_from` | ni auth ni NetworkPolicy à écrire |
| `namespaces = []`, ou un hôte vide dans `link_hosts` | `features.alerts.sources[am].namespaces: omit it or name one namespace` | source qui n'alimente personne |
| `token_file` absent pour un `kind` qui l'exige | `features.alerts.sources[am].token_file: required for alertmanager` | lecture impossible |
| feature allumée sans `[features.operations]` | `features.alerts needs features.operations` | nulle part où écrire |

Avertissements :

| Condition | Behaviour | Surfaced in |
| --- | --- | --- |
| source muette ou secret illisible | `stale`, condition `AlertSourceUnreachable` | onglet (« source injoignable »), une ligne « à surveiller » par source dans « Ce qui bloque », `catalog_alert_source_up` |
| alertes non rattachées | comptées | `catalog_alerts_unmatched`, `warn` si aucune ne se rattache, « N alertes de ce namespace ne sont rattachées à aucun composant » dans l'onglet |
| CRD sans les champs d'alerte | feature éteinte au démarrage | journal `error` ; contrôle sur le modèle de `crd_knows_relations` [R12], qui lui ne fait qu'avertir |
| webhook refusé | `401`, rien d'autre | `catalog_alert_webhook_total{result="refused"}`, journal `warn` |

### 4.4 API surface

Aucun point d'API nouveau sur le portail. `GET /api/v1/components/{ns}/{nom}`
et `GET /api/v1/resources/{ns}/{nom}` rendent déjà `operations` [R1] ;
`ProjectOperations` gagne, sous les mêmes noms que le CRD : `alerts[]`
(`source`, `name`, `severity`, `since`, `summary`, `link`, `stale`),
`alertsTruncated`, `alertsUnmatched`, `alertConditions[]`, et `alertSources[]`
(`id`, `readAt`) tiré du battement de l'index que le portail lit déjà
(`read_index`, [R2]). Client HeyApi régénéré. `GET /api/v1/me/dashboard`
gagne un bloc `alerts` (§6.3).

Surface nouvelle sur l'**opérateur**, interne au cluster (Service
`ClusterIP` seul, aucun Ingress) :

| Method | Path | Auth | Who may call | Limit |
| --- | --- | --- | --- | --- |
| POST | `/hooks/alerts/{id}` | HMAC-SHA256 du corps (préféré) ou bearer, par source | la source `{id}` ; NetworkPolicy : pods de `webhook_from` | `Content-Length` requis ≤ 64 Kio, en-têtes ≤ 8 Kio, lecture ≤ 5 s, 16 connexions, 60 appels authentifiés / min / source, 120 refus / min au total, une passe anticipée / 60 s |

### 4.5 Mocks

L'onglet garde son titre et ses textes actuels (`messages.operations`,
[R16]) ; l'ordre est celui de la RFC 0018 avec les alertes en tête :
alertes, runbook, liens, contact. Les heures passent par `formatDate`
[R16].

**Onglet, nominal (projet)**

```text
SUPERVISION
Alertes en cours · 3                          am lues le 30/11 à 10:02 · gatus lues le 30/11 à 10:02
 critique        HighErrorRate   depuis le 30/11 à 09:12   Ouvrir HighErrorRate dans am ↗
 avertissement   PodRestarting   depuis le 30/11 à 06:40   Ouvrir PodRestarting dans am ↗
 avertissement   api             depuis le 30/11 à 09:57   (gatus : pas de lien)
Runbook ↗
Supervision ↗   Tableau Grafana ↗
Contact de la team weebo : #weebo-astreinte sur le chat
```

Décide : alertes d'abord, sévérité en toutes lettres, chaque lien d'alerte
nommé par son alerte et sa source (« Ouvrir HighErrorRate dans am (nouvel
onglet) » pour un lecteur d'écran) ; une ligne sans lien le dit.

**Aucune alerte**

```text
SUPERVISION
Aucune alerte en cours.                       am lues le 30/11 à 10:02 · gatus lues le 30/11 à 10:02
Runbook ↗
Supervision ↗
```

**Tronqué, et alertes non rattachées**

```text
SUPERVISION
Alertes en cours · 16, et 4 autres alertes non affichées
 critique        HighErrorRate   depuis le 30/11 à 09:12   Ouvrir HighErrorRate dans am ↗
 …
3 alertes de ce namespace ne sont rattachées à aucun composant
(labels attendus : namespace et service).
```

**Source injoignable, ligne `stale`, sévérité inconnue**

```text
SUPERVISION
Alertes en cours · 2
 critique        HighErrorRate   depuis le 30/11 à 09:12   Ouvrir HighErrorRate dans am ↗
 sévérité inconnue  DiskSlow     depuis le 30/11 à 08:01   (pas à jour)
Source grafana injoignable depuis le 30/11 à 09:56 : ses alertes ne sont pas à jour.
```

Décide : une source muette ne se fait pas passer pour « aucune alerte » ;
« (pas à jour) » est dit en mots sur chaque ligne concernée.

**Alertes jamais lues** (CRD ou source pas encore lue)

```text
SUPERVISION
Alertes non lues : am, gatus.
Runbook ↗
```

**Feature éteinte** : aucune ligne d'alerte, l'onglet est celui de la
RFC 0018, inchangé.

**Brique (Dex)**

```text
SUPERVISION
Alertes en cours · 1                          am lues le 30/11 à 10:02
 avertissement   DexLatencyHigh  depuis le 30/11 à 09:40   Ouvrir DexLatencyHigh dans am ↗
Supervision ↗
```

**Pas le droit (refus du §6.P)** : texte existant de la fiche [R16].

```text
SUPERVISION
Réservé : cette dimension n'est lisible que par l'équipe propriétaire et ceux qu'elle autorise.
```

Décide : rien de neuf, c'est le refus de l'onglet aujourd'hui.

**« Ce qui bloque », lignes d'alerte, filtre de la RFC 0018**

```text
CE QUI BLOQUE                         Team [toutes ▾]   2 à faire · 3 à surveiller
à faire        alerte    weebo-portail    critique HighErrorRate (am)            Voir l'onglet
à faire        CI        weebo-portail    La CI est en échec : ci                voir sur la forge ↗
à surveiller   alerte    weebo-notify     avertissement QueueLag (am) (pas à jour) Voir l'onglet
à surveiller   alerte    weebo-portail    sévérité inconnue DiskSlow (grafana)   Voir l'onglet
à surveiller   source    grafana          source d'alertes injoignable
```

Décide : critique = à faire ; avertissement et inconnue = à surveiller ;
`info` jamais dans la file (décision 8) ; une source muette = une ligne par
source ; le filtre par team s'applique aux alertes (team du namespace,
« plateforme » pour une brique de `catalog-platform`, cachée par défaut
comme les lignes de brique de la RFC 0018).

---

## 5. Architecture

### 5.1 Un port, des adaptateurs, une écriture

```mermaid
flowchart TD
    R["run() : passe des projets"] --> F["lecture des sources<br/>en parallèle, 15 s au total"]
    W["webhook /hooks/alerts/id"] -->|"signal, une passe / 60 s"| R
    F --> P{"AlertSource"}
    P --> A1["alertmanager"]
    P --> A2["gatus"]
    P --> A3["uptime-kuma"]
    P --> A4["grafana (§6.P.6)"]
    P --> A5["clickstack (§6.P)"]
    F -->|"domain::alerts : rattachement, bornes"| S["status() de CatalogOperations"]
    S -->|"écrit si changé (sweep_operations)"| C["CatalogOperations"]
```

Prouve : le domaine ne voit qu'une liste de `FiringAlert` ; la forme de
chaque outil reste dans son adaptateur ; il n'y a qu'un écrivain.

**Invariant** : parce que les alertes sont construites dans le même
`OperationsWant` que les liens et écrites par le seul `sweep_operations`,
deux écritures ne peuvent pas s'effacer l'une l'autre, et un status
inchangé n'est pas réécrit.

### 5.2 Le webhook ne porte rien

```mermaid
sequenceDiagram
    participant S as source
    participant H as écouteur webhook
    participant R as run() (select!)
    participant API as API de la source
    S->>H: POST /hooks/alerts/am (signé)
    H->>H: id connu ? auth en temps constant, corps ≤ 64 Kio jeté
    H->>R: signal (absorbé si une passe anticipée < 60 s)
    R->>API: passe : GET des alertes en cours (jeton de l'opérateur)
    R->>R: écriture des CatalogOperations qui changent
```

**Invariant** : parce que le webhook ne fait que poser un signal, un appel
forgé peut au pire avancer une passe ; il ne peut ni ajouter, ni retirer,
ni modifier une alerte.

**Invariant** : parce que les alertes sont écrites dans `CatalogOperations`
et retirées de sa copie publique, une personne ne lit les alertes d'un
composant que si elle lit son onglet dans le namespace de sa team ; le
portail n'a aucun droit de plus.

---

## 6. Detailed design

### 6.1 `domain` et `application`

- `crates/domain/src/alerts.rs` (nouveau) : `FiringAlert { source, name,
  severity, since, summary, link, labels }` (`labels` : 64 au plus),
  `attach()` (tableau du §4.1, `namespaces`), `bound()` (16, tri),
  `severity_of()`, `clean_text()` (contrôles et Cf retirés), `keep_link()`
  (`safe_link` + `link_hosts`). Fonctions pures, sur le modèle de
  `technologies::eol` [R7].
- `crates/application/src/alerts.rs` (nouveau) : `trait AlertSource`, sur le
  modèle d'`EolSource` [R7] : `fn firing(&self) -> impl Future<Output =
  Result<Vec<FiringAlert>, String>> + Send` ; l'erreur est une cause courte,
  jamais un corps ni une URL. `read_all()` (nouveau) : `join_all` sous
  `tokio::time::timeout` de 15 s.
- `components/operations.rs` [R1] : `status()` reçoit les alertes
  rattachées du composant et les met dans le `CatalogOperationsStatus` ;
  les alertes `stale` d'une source muette sont reprises du status existant
  (déjà listé par `operations()`). `public_copy()` remet les champs
  d'alerte à vide. `bricks()` reçoit les alertes des briques.
- `ApplicationView` gagne `destination_namespace` (nouveau, lu de
  `spec.destination.namespace` par l'adaptateur des Applications) pour
  rattacher les alertes d'une brique.

### 6.2 `catalog-api`, `adapters-outbound`, `adapters-inbound`, `operator`

- `CatalogOperationsStatus` gagne `alerts: Vec<Alert>` (`length(max =
  16)`), `alerts_truncated: u32`, `alerts_unmatched: u32`,
  `alert_conditions: Vec<Condition>` (8 au plus) ; `Alert { source, name,
  severity, since, summary, link, stale }`, chaque champ borné au schéma.
  CRD régénérée (`task crdgen`).
- `CatalogIndex::updated_at()` [R13] écarte aussi les clés `alerts:*` ; le
  jeu des battements gardés par l'opérateur inclut `alerts:<id>` de chaque
  source configurée, et seulement d'elles.
- `crd_knows_alerts` (nouveau, à côté de `crd_knows_relations`, [R12]) :
  sans les champs d'alerte dans le CRD installé, la feature est éteinte au
  démarrage avec un `error`, pour ne pas réécrire chaque objet à chaque
  passe (un champ élagué rendrait la comparaison toujours fausse).
- Un module par `kind` dans `crates/adapters-outbound/src/alerts/`
  (nouveau) :
  - **alertmanager** : `GET /api/v2/alerts?active=true&silenced=false&inhibited=false`
    ; `labels`, `annotations.summary`, `startsAt`, `generatorURL` [R6].
  - **gatus** : `GET /api/v1/endpoints/statuses` [R9] ; un point dont le
    dernier résultat échoue devient une alerte ; `group` = namespace,
    `name` = composant. Schéma de réponse **à vérifier d'abord** (§6.P.7).
  - **uptime-kuma** : `GET /metrics` (clé d'API en mot de passe basique),
    `monitor_status` à 0 devient une alerte, `monitor_name` lu
    `<namespace>/<composant>` ; parseur du format texte Prometheus, borné
    (1 Mio, 10 000 lignes) [R10].
  - **grafana** : son Alertmanager intégré, chemin **à vérifier d'abord**
    (§6.P.6, décision 7).
  - **clickstack** : aucun point de liste confirmé [R11] ; livré seulement
    selon la décision 6.
- Client HTTP : `ReadHttp` des forges (`http.rs`, [R14]) gagne une taille
  maximale par appel (aujourd'hui fixée à `MAX_JSON`, 1 Mio) et un en-tête
  d'auth par source (bearer ou basique) ; délai 10 s, réponse ≤ 4 Mio, pas
  de redirection suivie, erreurs ramenées à une cause courte.
- `crates/adapters-inbound/src/lib.rs` `run` [R4] : un troisième bras du
  `select!` attend un `tokio::sync::Notify` (nouveau) posé par l'écouteur ;
  il lance la passe sans attendre le minuteur, au plus une fois par 60 s.
- `crates/operator/src/main.rs` : `AlertsFeature` (nouveau,
  `deny_unknown_fields`), validation du §4.3 dans `alerts_settings`
  (nouveau), avec la règle d'hôte de `operations_settings` extraite en
  fonction commune [R5]. L'écouteur est un second `axum::serve`, distinct de
  celui des sondes (`main.rs:566`, [R12]), avec `tower` et `tower-http`
  (déjà dans le workspace, [R15]) : `TimeoutLayer` 5 s,
  `ConcurrencyLimitLayer` 16, `RequestBodyLimitLayer` 64 Kio (feature `limit` de `tower-http`, à allumer), en-têtes
  ≤ 8 Kio, `Content-Length` exigé. La fenêtre par clé du `RateLimiter`
  du portail (`crates/portal-http/src/limit.rs`, [R17]), qui ne dépend que
  de `std`, est extraite dans `catalog-domain` (`limit`, nouveau) et
  partagée ; le middleware axum, lié à `AppState`, reste au portail et
  l'opérateur a le sien. 60 appels
  authentifiés / min / source, et un seau global de 120 refus / min.
- **Auth** : un `{id}` inconnu reçoit le même `401` qu'un secret manquant,
  sans seau créé, journalisé et compté sous `source="unknown"`, l'`id` brut
  jamais écrit. HMAC-SHA256 et comparaison en temps constant par `ring`
  (`hmac::verify`), déjà dans `Cargo.lock` [R18]. Grafana : en-tête
  `X-Grafana-Alerting-Signature`, horodatage facultatif signé
  `timestamp:corps`, refusé à plus de 5 min [R19]. Bearer : Alertmanager
  (`http_config.authorization`, [R6]) et Gatus (`headers` du fournisseur
  `custom`, [R9]) ; l'écouteur est en HTTP clair dans le cluster, le jeton
  ne compte donc que sur le chiffrement entre nœuds : HMAC est préféré.
- **Chart, NetworkPolicy** (CiliumNetworkPolicy de l'opérateur, [R20]) :
  - sortie vers une source `http://<svc>.<ns>.svc:<port>` : une règle
    `toEndpoints` sur le namespace `<ns>` et le port ;
  - sortie vers une source externe : `toFQDNs` sur l'hôte **sans** le port,
    `toPorts` sur le port de l'URL (443 par défaut) ;
  - entrée sur `webhook_listen` : `fromEndpoints` des namespaces
    `webhook_from`, sur ce port seul ; le gabarit **échoue au rendu** si une
    source a un secret de webhook sans `webhookFrom`.
  - Service `ClusterIP` `catalog-operator-hooks` sur ce port, aucun Ingress.

### 6.3 `portal-http` et `ui`

- `ProjectOperations` rend les champs du §4.4 ; `alertSources` vient du
  battement de l'index déjà lu.
- `get_dashboard` (`routes/workspaces.rs`, [R2]) : **après** la boucle des
  projets et des builds, et avec son propre budget `ALERT_READS = 100`
  (nouveau), liste `CatalogOperations` de chaque namespace de team déjà
  listé, puis de `catalog-platform`, avec le jeton de la personne ; un refus
  (`refused_or`) : pas d'alertes de là pour elle. `HOME_READS` et les blocs
  existants sont inchangés. Le bloc `alerts` porte `namespace`, `name`,
  `kind` (projet ou brique), `team`, l'alerte, et une entrée par source
  muette ; `info` n'y entre jamais.
- **Partage** : une team qui lit l'onglet par partage n'a qu'un `get` par
  nom (`Role catalog-tab-operations-<nom>`) ; la liste lui est refusée, elle
  voit les alertes dans l'onglet, pas dans « Ce qui bloque ».
- `queue.ts` : `QueueRow` gagne `{ kind: "alert" }` et `{ kind: "source" }`
  ; `critical` → `todo` ; `warning`, `unknown` → `watch` ; `stale` ajoute
  « (pas à jour) » ; le filtre par team de la RFC 0018 s'y applique.
  `OperationsTab.vue` : la liste au-dessus du runbook ; `messages.ts` : les
  textes du §4.5.

### 6.P Proof against a real client

Client : Google Chrome 158 sur `portal.weebo.poc`, opérateur réel,
Alertmanager v0.35.1, Gatus v5.38.0, Uptime Kuma 2.5.12 et Grafana 13.3.2
de la supervision de weebo-si, `curl 8` pour le webhook ; comptes `max`
(team weebo) et `bob` (autre team, sans partage).

1. Une règle de test `HighErrorRate{namespace="team-weebo",service="weebo-portail",severity="critical"}`
   part ; après une passe, `kubectl get catalogoperations -n team-weebo
   component.weebo-portail -o jsonpath='{.status.alerts[0].name}'` rend
   `HighErrorRate`, et l'onglet l'affiche ; deux passes de plus sans
   changement ne réécrivent pas l'objet (`resourceVersion` inchangé).
2. Avec le webhook d'Alertmanager branché, la passe suivante part dès
   l'appel (journal `pass started reason=webhook`) ; trois envois en 10 s
   donnent une seule passe anticipée.
3. **Refus** : `curl -X POST .../hooks/alerts/am -d '{"alerts":[...]}'`
   sans en-tête rend `401` ; aucune passe anticipée n'est journalisée.
4. **Refus** : un appel signé portant une alerte inventée rend `204` ;
   l'alerte inventée n'apparaît nulle part.
5. **Refus** : `curl -X POST .../hooks/alerts/inconnu` rend `401` ;
   `catalog_alert_webhook_total{source="unknown"}` augmente, le journal ne
   contient pas `inconnu`.
6. **À vérifier d'abord** (décision 7) : le chemin de lecture des alertes en
   cours de Grafana (`/api/alertmanager/grafana/api/v2/alerts` supposé, non
   confirmé [R19]) avec un compte de service au rôle le plus faible ; un
   compte sans ce rôle doit recevoir `403`, **pas** `200 []`. Faux : pas
   d'adaptateur grafana.
7. **À vérifier d'abord** : la forme de `/api/v1/endpoints/statuses` de
   Gatus et si `security` la protège [R9] ; un point `group: team-weebo`,
   `name: weebo-portail` en échec apparaît sur weebo-portail.
8. Un moniteur Uptime Kuma `team-weebo/weebo-portail` à l'arrêt apparaît
   sur weebo-portail ; un moniteur `google` est compté dans
   `catalog_alerts_unmatched{source="kuma"}`.
9. **Refus** : `bob` ouvre l'onglet : texte « Réservé » ; la réponse
   capturée de `/api/v1/me/dashboard` ne contient aucune alerte de
   `team-weebo`. Le projet rendu public (`tabs.operations.visibility:
   Public`) : sa copie dans `catalog-public` n'a aucun champ d'alerte.
10. **Refus** : une alerte de la source `gatus` (dont `namespaces =
    ["team-weebo"]`) dans le groupe `team-autre` n'apparaît nulle part ; un
    `generatorURL` vers `https://ailleurs.example` est retiré.
11. Alertmanager arrêté : après une passe, l'onglet dit « Source am
    injoignable », les alertes précédentes restent avec « (pas à jour) »,
    `catalog_alert_source_up{source="am"}` vaut 0, et le bandeau du catalogue
    **ne** s'allume **pas**. Opérateur redémarré pendant la panne : les
    alertes restent marquées.

**Deliberately untouched**, so reviewers do not go looking:

- Les droits du portail : il lit `CatalogOperations` comme aujourd'hui.
- Les droits de l'opérateur sur l'apiserver : il écrit déjà
  `CatalogOperations` ; aucun verbe ni ressource de plus.
- `ValidatingAdmissionPolicy catalog-operator-grants` : aucun rôle nouveau.
- La construction des liens et le contact : RFC 0018.

---

## 7. Security

**Rating:** high — l'opérateur, qui détient les droits d'écriture du
catalogue, gagne une surface entrante (webhook), des sorties vers cinq
outils et des secrets nouveaux ; des textes et des liens venus de ces outils
sont affichés.

### 7.1 Threat model

```mermaid
flowchart LR
    X["source de supervision (réponses non fiables)"] -- "B1 : HTTP(S), jeton" --> O["opérateur"]
    Y["pod de webhook_from"] -- "B2 : webhook, HMAC ou bearer" --> O
    O -- "B3 : status bornés, jamais en copie publique" --> K["apiserver"]
    K -- "B4 : jeton de la personne" --> P["portail"]
    P -- "JSON" --> U["navigateur"]
```

Entrées non fiables : chaque réponse des sources (labels, textes, liens,
noms de points et de moniteurs), chaque requête du webhook (chemin,
en-têtes, corps). Les règles écrites dans l'interface de Grafana, les points
Gatus et les moniteurs Uptime Kuma ne sont pas revus dans weebo-si.

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Usurpation : un pod appelle le webhook | B2 | secret par source, `ring::hmac::verify` ou bearer en temps constant ; sans secret, `401` ; NetworkPolicy d'entrée depuis `webhook_from` ; tests `webhook_without_secret_is_refused`, `webhook_bad_signature_is_refused`, chart `webhook_ingress_needs_webhook_from` | aucun |
| T2 | Falsification : un appel authentifié porte de fausses alertes | B2 | le corps est jeté sans être lu ; test `webhook_body_never_becomes_an_alert` | une passe anticipée (accepté) |
| T3 | Rejeu d'un appel signé | B2 | sans effet hors une passe anticipée ; horodatage Grafana refusé à plus de 5 min ; test `old_grafana_timestamp_is_refused` | un bearer volé se rejoue sans limite de temps : une passe par 60 s au plus |
| T4 | Déni de service : rafale, connexions lentes, gros corps | B2 | `Content-Length` ≤ 64 Kio, lecture 5 s, 16 connexions, en-têtes 8 Kio, 60 appels / min / source **après** auth, 120 refus / min au total, une passe anticipée / 60 s ; tests `webhook_bursts_wake_once`, `slow_webhook_is_cut`, `oversized_webhook_body_is_refused`, `refused_calls_do_not_spend_a_source_budget` | un pod de `webhook_from` peut épuiser le seau global des refus (aucun effet sur la lecture) |
| T5 | Divulgation / falsification : une alerte rangée chez une autre team | B1, B3 | rattachement strict à un composant existant ; `namespaces` par source ; non rattachées jetées (compte seul) ; tests `unmatched_alert_is_dropped`, `alert_outside_source_namespaces_is_dropped` | une source sans `namespaces` dont une règle pose un faux `namespace` range l'alerte chez une autre team (accepté, décision 5, resserré par la décision 13) |
| T6 | Injection : texte ou lien hostile (hameçonnage) | B1 | 128 / 256 caractères, contrôles et Cf retirés, rendu en texte ; lien gardé seulement si `safe_link` et hôte dans `link_hosts` ; tests `hostile_alert_is_text`, `bidi_and_zero_width_are_stripped`, `link_outside_link_hosts_is_dropped` | aucun |
| T7 | Déni de service : réponse énorme ou lente | B1 | 10 s par source, 15 s au total, réponse ≤ 4 Mio, 64 labels lus, 16 alertes gardées ; parseur Uptime Kuma fuzzé ; tests `huge_source_answer_is_refused`, `slow_source_does_not_hold_the_pass` | une passe dure jusqu'à 15 s de plus |
| T8 | Divulgation : fuite d'un jeton de source | B1 | fichiers montés, jamais dans un journal, une condition ni une erreur ; test `source_error_has_no_body_nor_token` | Alertmanager n'a pas de jeton en lecture seule : un jeton volé lit **et** peut poser des silences ou des alertes ; Grafana : rôle le plus faible (décision 7) ; accepté, révocable dans l'outil |
| T9 | Élévation : SSRF par une URL configurée | B1 | URL fixée par la configuration, refus du §4.3, `http` limité à `*.svc`, NetworkPolicy de sortie par source, pas de redirection suivie ; tests `alerts_url_must_be_https_or_svc`, chart `alert_egress_per_source` | aucun |
| T10 | Divulgation : battement ou condition qui nomme une source ou son URL | B3 | `id` sans secret ; conditions sans URL ni corps ; test `conditions_have_no_url` | l'`id` d'une source est lisible avec l'index (accepté) |
| T11 | Divulgation : alertes publiées par la copie publique | B3 | `public_copy` vide les champs d'alerte ; test `public_copy_has_no_alerts` | aucun |
| T12 | Divulgation : un `id` hostile dans le chemin du webhook | B2 | `id` inconnu = `401`, aucun seau, métrique `unknown`, jamais journalisé ; test `unknown_webhook_id_is_not_logged` | aucun |

### 7.2 Authentication and authorisation

- **Webhook** : refusé sans secret configuré pour la source (défaut fermé),
  avant toute lecture du corps et tout signal. Contourner l'auth n'apporte
  qu'une passe anticipée (T2).
- **Lecture** : aucun droit nouveau. Une personne voit les alertes d'un
  composant si et seulement si l'apiserver lui laisse lire son
  `CatalogOperations` dans le namespace de la team (RFC 0008 §5.2, [R1]) ;
  jamais par la copie publique (T11).

### 7.3 Input handling and injection

Réponses JSON et texte Prometheus d'Uptime Kuma : tailles bornées avant
analyse, champs inconnus ignorés, 64 labels lus au plus. Le corps du webhook
n'est pas analysé ; l'`id` du chemin n'est comparé qu'à la liste
configurée. Aucune URL n'est construite depuis une alerte : seul le lien
fourni est repris, s'il passe `safe_link` et `link_hosts`. Le client ne
suit pas les redirections et ramène ses erreurs à une cause courte [R14].

### 7.4 Secrets and cryptography

Deux secrets par source au plus (jeton de lecture, secret de webhook), en
fichiers montés depuis des Secret du chart, lus au démarrage ; rotation =
redémarrage, comme les jetons des forges [R5]. Un secret illisible
désactive sa source seule (décision 14). HMAC-SHA256 et comparaison en
temps constant par `ring` ; rien de maison.

### 7.5 Abuse and resource exhaustion

Une passe coûte au plus 8 lectures de plus, 15 s au plus. Le webhook ne
peut provoquer qu'une passe anticipée par 60 s ; un appelant non
authentifié coûte au plus 64 Kio lus en 5 s et un calcul HMAC, dans 16
connexions et 120 refus par minute.

### 7.6 Existing defences that still hold

Liens `https://` seulement (T9 de la RFC 0008, [R8]) ; droits par onglet et
`TabWiderThanProject` ; politique d'admission de l'opérateur ; portail sans
privilège (RFC 0007).

---

## 8. Supply chain

Aucune dépendance nouvelle dans `Cargo.lock` : `ring` 0.17.14 y est déjà
[R18] et devient une dépendance directe de `operator` ; `tower` et
`tower-http` sont déjà des dépendances du workspace [R15] et le deviennent
de `operator`. Aucune image, action ni outil nouveau. `task audit` à
relancer après ces ajouts directs.

---

## 9. Data and privacy

| Data | Personal? | Where stored | Retention | Who can read it | Leaves the instance? |
| --- | --- | --- | --- | --- | --- |
| alertes en cours (nom, sévérité, début, résumé, lien) | non en principe ; un résumé peut citer une personne si la règle l'écrit | etcd, `CatalogOperations.status` (jamais la copie publique) | tant que l'alerte est en cours ; `stale` 24 h au plus | qui lit l'onglet dans le namespace de la team | non |
| nombre d'alertes non rattachées par namespace | non | idem | remplacé à chaque passe | idem | non |
| battement `alerts:<id>` | non | `CatalogIndex` | tant que la source est configurée | qui lit l'index | non |
| jetons et secrets de webhook | non (secrets) | Secret Kubernetes, monté | jusqu'à rotation | l'opérateur | non |
| corps du webhook | inconnu | nulle part : jeté | — | personne | non |

Aucun historique. Tout est dérivé : ni sauvegarde ni restauration à prévoir ;
un `CatalogOperations` restauré est réécrit à la passe suivante.

---

## 10. Operability

### 10.1 Observability

- **Métriques** (préfixe existant de l'opérateur) :
  `catalog_alert_source_up{source}`, `catalog_alerts_firing{source,severity}`,
  `catalog_alerts_unmatched{source}`, `catalog_alert_webhook_total{source,result}`
  (`accepted`, `refused`, `limited`). `source` est un `id` configuré ou
  `unknown` : 9 valeurs au plus.
- **Journaux** : `warn` à chaque refus du webhook (source ou `unknown`,
  cause, jamais l'en-tête ni l'`id` brut), à chaque source muette, et quand
  une source rend des alertes dont aucune ne se rattache (avec les labels
  attendus) ; `error` si le CRD n'a pas les champs d'alerte ; `debug` par
  lecture.
- **Alertes** : aucune nouvelle ici ; deux règles proposées pour la
  supervision elle-même : `catalog_alert_source_up == 0` pendant 3 passes,
  et `catalog_alerts_unmatched > 0` pendant 1 h.

### 10.2 Failure modes

| Failure | Detected by | Behaviour | Recovery |
| --- | --- | --- | --- |
| source injoignable ou lente | délai, statut HTTP | fermé et visible : alertes `stale` (24 h), condition, battement arrêté ; passe allongée de 15 s au plus | la source revient |
| source qui ment (`200 []` après un redémarrage d'Alertmanager, ou rôle Grafana trop faible) | aucun automatiquement | « aucune alerte » à tort jusqu'au renvoi des règles | §6.P.6 exige un `403` pour un rôle trop faible ; documenté |
| réponse hors forme | analyse | comme injoignable | corriger l'adaptateur ou la source |
| secret illisible au démarrage | lecture du fichier | source désactivée, condition `SecretUnreadable` | monter le secret, redémarrer |
| erreur de forme de la configuration | refus au démarrage | **opérateur arrêté** : `replicas: 1`, `Recreate`, tout le catalogue s'arrête, bandeau après 3 resyncs | corriger les valeurs du chart |
| CRD sans champs d'alerte (Helm n'actualise pas `crds/`) | `crd_knows_alerts` | feature éteinte, `error` ; aucune boucle de réécriture | appliquer `deploy/crd` |
| webhook en panne | absence d'appels | aucune : la passe lit quand même | — |
| échec du bind de `webhook_listen` | démarrage | refus de démarrer (comme les sondes, [R12]) | changer le port |
| opérateur redémarré | — | les alertes d'une source muette sont reprises du status, `stale` | — |
| source retirée | configuration | ses alertes, condition et battement retirés | — |

Une source muette ne passe jamais au vert : montrer « aucune alerte » quand
on ne sait pas serait le mode d'échec dangereux.

### 10.3 Performance and capacity

Par passe : une requête par source (8 au plus) en parallèle, ≤ 4 Mio
chacune, 15 s au plus en tout. Par `CatalogOperations` : 16 alertes ×
~600 octets (estimation) ≈ 10 Kio au plus ; écrit seulement s'il change.
`/me/dashboard` : jusqu'à 100 lectures de plus, sur un budget à part ; les
blocs existants gardent leurs 200 lectures. Passes anticipées : une par
60 s au plus, chacune une passe entière (appels aux forges compris).

---

## 11. Other concerns

- **Accessibility** : la sévérité et l'état « pas à jour » sont dits en
  mots, jamais par la seule couleur ; chaque lien d'alerte a un nom
  accessible qui reprend son texte visible puis « (nouvel onglet) » ;
  « source injoignable » est du texte, pas une icône.
- **Internationalisation** : le portail n'a que le français ; les noms
  d'alerte restent tels que la source les donne.
- **Compliance** : aucun contrôle touché ; la surveillance existe déjà,
  elle est seulement rendue visible.
- **Licensing** : inchangé.
- **Documentation** : `docs/interfaces-et-exploitation.md` (section
  Alertes), valeurs du chart commentées, et pour chaque source : secret,
  webhook, contrat de rattachement (labels Alertmanager, `group`/`name`
  Gatus, `<namespace>/<composant>` Uptime Kuma), `link_hosts`.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Ne rien faire, les liens de la RFC 0018 mènent aux alertes | un clic par composant, et « Ce qui bloque » reste aveugle (motivation 2) |
| Le portail interroge les sources à la lecture | droit et sortie nouveaux sur le portail, contre la RFC 0007 ; et un appel par affichage |
| Un CRD `CatalogAlerts` à part | un rôle, une liaison et une règle d'admission de plus pour les mêmes droits que l'onglet |
| Une tâche d'alertes à part, avec son propre gestionnaire de champs | fraîcheur à la seconde, mais deux écrivains sur un status, une comparaison partielle à tenir et à tester (décision 9) |
| Webhook qui porte les alertes comme données | corps non fiable à analyser et à stocker, falsification possible (décision 4) |
| Le webhook sur le portail | le portail n'a pas le droit d'écrire |
| Lire Prometheus (`ALERTS`) au lieu de chaque outil | couvre Alertmanager seulement |

---

## 13. Rollout and compatibility

- **Défaut** : éteint ; rien ne change, `CatalogOperations` garde sa forme.
- **Ordre** : après la RFC 0018 (même objet, même `task crdgen`) ; une seule
  CRD `CatalogOperations` porte `links` puis les champs d'alerte.
- **Migration** : champs ajoutés, facultatifs ; un portail ancien les
  ignore. **Helm n'actualise jamais `crds/`** : appliquer `deploy/crd`
  avant l'image, sinon `crd_knows_alerts` éteint la feature.
- **Prérequis** : Uptime Kuma 3.x désactive `/metrics` par défaut [R10] : il
  faut l'allumer et créer une clé d'API avant de déclarer la source ; un
  jeton de lecture par source ; une source externe sert
  du TLS d'une autorité de confiance, une source interne peut servir
  `http://<svc>.<ns>.svc` ; pour le webhook, un secret partagé des deux
  côtés et `webhookFrom` ; le contrat de rattachement de chaque source.
- **Rollback** : d'abord éteindre la feature avec l'image actuelle (une
  passe retire les champs d'alerte), puis revenir chart **et** image
  ensemble (`helm rollback`), jamais l'image seule : l'ancien opérateur
  refuse `[features.alerts]` (`deny_unknown_fields`) et ne retirerait pas des
  alertes figées. Aucun risque du §7 rouvert.

---

## 14. Test plan

- **Unit** (`crates/domain/src/alerts/tests.rs`, nouveau) : rattachement par
  `kind`, `namespaces`, bornes, tri, sévérités (`unknown`), `clean_text`,
  `keep_link`.
- **Unit** (`crates/application/src/components/tests.rs`) : alertes dans
  `status()`, `stale` repris du status existant, retrait après 24 h,
  source retirée, `public_copy_has_no_alerts`, `brick_alert_follows_destination_namespace`,
  `failed_operations_listing_keeps_stale_alerts`, et `two_passes_write_once`
  (aussi avec des alertes Gatus et Uptime Kuma : `since` ne bouge pas)
  (alertes présentes, aucune réécriture).
- **Unit** (`crates/adapters-outbound/src/alerts/`) : chaque adaptateur
  contre une réponse enregistrée (`testkit`, comme `RecordedEol`).
- **Unit** (`crates/catalog-api`) : `updated_at` ignore `alerts:*`.
- **Integration** (envtest) : feature éteinte, aucun champ d'alerte ;
  allumée, l'alerte d'Alertmanager enregistré arrive sur le bon objet ; CRD
  ancienne, feature éteinte.
- **Integration** (`crates/portal-http/tests`) :
  `alerts_never_shrink_the_existing_blocks` (100 namespaces de team : même
  `todo` qu'avant), `info` absent du bloc.
- **Chart** : `alert_egress_per_source` (`toEndpoints` pour `*.svc`,
  `toFQDNs` + port sinon), `webhook_ingress_needs_webhook_from`.
- **Proof** : §6.P.
- **Security** : T1 `webhook_without_secret_is_refused`,
  `webhook_bad_signature_is_refused` ; T2 `webhook_body_never_becomes_an_alert`
  ; T3 `old_grafana_timestamp_is_refused` ; T4 `webhook_bursts_wake_once`,
  `slow_webhook_is_cut`, `oversized_webhook_body_is_refused`,
  `refused_calls_do_not_spend_a_source_budget` ; T5
  `unmatched_alert_is_dropped`, `alert_outside_source_namespaces_is_dropped`,
  `alerts_follow_operations_rights` ; T6 `hostile_alert_is_text`,
  `bidi_and_zero_width_are_stripped`, `link_outside_link_hosts_is_dropped` ;
  T7 `huge_source_answer_is_refused`, `slow_source_does_not_hold_the_pass`
  et la cible de fuzz `prometheus_text` (nouvelle) ; T8
  `source_error_has_no_body_nor_token` ; T9 `alerts_url_must_be_https_or_svc`
  ; T10 `conditions_have_no_url` ; T11 `public_copy_has_no_alerts` ; T12
  `unknown_webhook_id_is_not_logged`.
- **Audit** : `task audit` vert.
- **Existing suites** : `the_dashboard_link_is_built_never_called`,
  `the_operations_tab_follows_its_tab_never_wider`, `chart_rbac.rs` ; côté
  UI, `queueOf` est testé dans `ui/src/ClonePanel.test.ts` et l'onglet dans
  `ui/src/InterfacesTab.test.ts`, étendus pour les lignes d'alerte.

---

## 15. Decisions and open questions

### Resolved

| # | Question | Decision |
| --- | --- | --- |
| 1 | Sources couvertes | **Alertmanager, Grafana, Gatus / Uptime Kuma, ClickStack, derrière un port `AlertSource`.** Décision 2 de l'exploitant [R3]. Grafana et ClickStack sous condition (décisions 6 et 7). |
| 2 | Un webhook ? | **Oui, sur l'opérateur, comme réveil.** Décision 2 [R3] ; le corps n'est pas une donnée. |
| 3 | Où garder les alertes | **`CatalogOperations.status`**, pour hériter des droits de l'onglet et garder le portail sans état [R3]. |
| 4 | Sources sans API de liste : le corps du webhook comme donnée ? | **Pas maintenant** : à rouvrir seulement si le §6.P confirme l'absence d'API, avec ses propres lignes de menace [R21]. |
| 5 | Confiance dans le label `namespace` d'une alerte | **Acceptée** pour les règles revues dans weebo-si ; resserrée par la décision 13 [R21]. |
| 6 | ClickStack : une API de liste existe-t-elle ? | **Porte, pas un fait acquis** : le §6.P le constate ; l'adaptateur n'est livré que si elle existe [R21]. |
| 7 | Grafana : chemin de lecture et rôle | **Porte** : le §6.P.6 le constate avant la phase Grafana ; rôle le plus faible, `403` pour un rôle insuffisant, jamais `Admin` [R21]. |
| 8 | Où montrer les alertes `info` | **Dans l'onglet seulement**, jamais dans « Ce qui bloque » [R21]. |
| 9 | Un écrivain ou deux pour le status ? | **Un seul** : les sources sont lues en parallèle dans la passe des projets (15 s au plus) et les alertes écrites avec les liens ; le webhook avance la passe suivante (une par 60 s). Fraîcheur d'une passe, pas de la seconde [R22]. |
| 10 | Où dire quand les alertes ont été lues ? | **Dans le battement `alerts:<id>` de l'index, pas dans chaque objet**, et hors du bandeau du catalogue : un horodatage par objet réécrirait tout à chaque passe [R22]. |
| 11 | Les alertes d'un onglet public ? | **Jamais dans la copie publique** : le texte vient de la supervision, pas de l'auteur du dépôt (T11) [R22]. |
| 12 | Rattacher Gatus et Uptime Kuma, qui n'ont pas ces labels ? | **Par convention de nom** : Gatus `group` = namespace, `name` = composant ; Uptime Kuma `<namespace>/<composant>` ; le reste est compté et jeté [R22]. |
| 13 | Faire confiance aux sources non revues (interface Grafana, Gatus, Uptime Kuma) ? | **Listes par source** : `link_hosts` (lien vers un autre hôte retiré, vide par défaut) et `namespaces` facultatif (alerte d'un autre namespace jetée) [R22]. |
| 14 | Secret de source illisible au démarrage | **La source seule est désactivée** (condition, métrique) ; les erreurs de forme restent fatales, sachant qu'elles arrêtent tout le catalogue (`Recreate`) [R22]. |
| 15 | `http` pour une source interne ? | **Seulement `http://<svc>.<ns>.svc[:port]`**, atteint par une règle `toEndpoints` ; les sources externes restent en `https` par `toFQDNs` avec leur port [R22]. |

### Still open

Aucune. Les décisions 6 et 7 sont des **portes** : elles fixent la règle ;
le fait (API ClickStack, chemin Grafana) est constaté au §6.P avant la
phase concernée.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | `domain::alerts`, port `AlertSource`, adaptateur Alertmanager, champs du CRD et `crd_knows_alerts`, écriture dans la passe, retrait de la copie publique, battements hors bandeau, NetworkPolicy de sortie, onglet, métriques. Utile seule. |
| 2 | Bloc `alerts` de `/me/dashboard` (budget à part) et lignes de « Ce qui bloque », filtre de la RFC 0018. |
| 3 | Webhook : écouteur, auth HMAC et bearer, limites, signal dans `run`, NetworkPolicy d'entrée, Service — la surface et ses contrôles ensemble. |
| 4 | Adaptateur Gatus après §6.P.7 ; Grafana après §6.P.6 (décision 7). |
| 5 | Uptime Kuma (parseur et sa cible de fuzz) ; ClickStack selon la décision 6. |

Chaque phase laisse l'arbre vert et la feature éteinte par défaut ; T11 et
T9 arrivent avec la phase 1, T1 à T4 et T12 avec la phase 3.

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | weebo-portail : `crates/catalog-api/src/lib.rs` (`CatalogOperationsStatus`), `crates/application/src/components/operations.rs` (`status`, `public_copy:81`, `bricks:100`, `sweep_operations` et sa comparaison du status entier), `ui/src/components/OperationsTab.vue`, `docs/interfaces-et-exploitation.md` ; RFC 0008 (Accepted) | weebo-portail `0427d71` | §1, §2, §4, §6.1, §7.2 |
| R2 | `ui/src/queue.ts` (`queueOf`), `crates/portal-http/src/routes/workspaces.rs` (`get_dashboard`, `HOME_READS = 200`, `refused_or`), `crates/portal-http/src/routes/api.rs` (`read_index`) | weebo-portail `0427d71` | §2, §4.4, §6.3 |
| R3 | `docs/reprise.md` § « Besoins d'exploitation (SRE) », décisions de l'exploitant du 2026-11-30 (2 : port hexagonal et webhook ; « pas de Redis ») | 2026-11-30 | §2, §3, §15 |
| R4 | `crates/catalog-api/src/lib.rs` (`CatalogIndex.heartbeat`, `resync_seconds`), `crates/adapters-inbound/src/lib.rs` (`run`, `select!` sur le minuteur, battements) | weebo-portail `0427d71` | §2, §4.2, §6.2 |
| R5 | `crates/operator/src/main.rs` (`OperationsFeature`, `operations_settings` et sa règle d'hôte, `token_file`) | weebo-portail `0427d71` | §4.1, §4.3, §6.2, §7.4 |
| R6 | Alertmanager `api/v2/openapi.yaml` (`GET /alerts`, `active`, `silenced`, `inhibited` ; `gettableAlert`) et doc `webhook_config` (`http_config` : `basic_auth`, `authorization`, `oauth2` ; pas de signature), https://github.com/prometheus/alertmanager et https://prometheus.io/docs/alerting/latest/configuration/ ; v0.35.1 (2026-11-24) | lu le 2026-11-30 | §4.2, §6.2 |
| R7 | `crates/application/src/technologies.rs:15` (`EolSource`), `crates/domain/src/technologies/` (logique pure derrière lui) | weebo-portail `0427d71` | §6.1 |
| R8 | `crates/catalog-api/src/lib.rs` (`safe_link`, T9) | weebo-portail `0427d71` | §4.2, §7 |
| R9 | Gatus README (`/api/v1/endpoints/statuses` ; `group`, `name` ; fournisseur `custom` avec `headers`, sans signature ; schéma de réponse et protection non documentés), https://github.com/TwiN/gatus ; v5.38.0 | lu le 2026-11-30 | §6.2, §6.P.7 |
| R10 | Uptime Kuma wiki, Prometheus-Integration et Prometheus-API-Keys (`/metrics`, `monitor_status`, `monitor_name`, clé d'API en mot de passe basique, ≥ 1.21.0 ; 3.0.0-beta désactive `/metrics` par défaut), https://github.com/louislam/uptime-kuma/wiki ; 2.5.12 | lu le 2026-11-30 | §6.2 |
| R11 | ClickStack : doc MCP (`/api/mcp`, Bearer, 600 req/min), notes de @hyperdx/api 2.47.0 (`POST/DELETE /api/v2/alerts/{id}/silenced`) ; aucune liste confirmée, https://clickhouse.com/docs/use-cases/observability/clickstack | lu le 2026-11-30 | §6.2, §15 |
| R12 | `crates/operator/src/main.rs:566` (écouteur des sondes), `:578-592` (`crd_knows_relations`) ; `crates/adapters-outbound/src/components.rs:105` ; `deploy/charts/weebo-portail/templates/operator.yaml:365-368` (`replicas: 1`, `Recreate`, pas d'élection) | weebo-portail `0427d71` | §3, §4.3, §6.2, §10.2 |
| R13 | `crates/catalog-api/src/lib.rs:920-932` (`updated_at` écarte `longhorn`) | weebo-portail `0427d71` | §4.2, §6.2 |
| R14 | `crates/adapters-outbound/src/http.rs` (`ReadHttp`, `MAX_JSON` 1 Mio, délai 10 s, pas de redirection, causes courtes) | weebo-portail `0427d71` | §6.2, §7.3 |
| R15 | `Cargo.lock` : `tower` 0.5.3, `tower-http` 0.6.11 et 0.7.1 ; `crates/portal-http/Cargo.toml` (`tower`, `tower-http` du workspace) | weebo-portail `0427d71` | §6.2, §8 |
| R16 | `ui/src/messages.ts:183` (texte « Réservé »), `:513-519` (`operations` : titre « Supervision », lien, `linkLabel`), `:750` (`formatDate`) | weebo-portail `0427d71` | §4.5 |
| R17 | `crates/portal-http/src/limit.rs:25` (`RateLimiter`) | weebo-portail `0427d71` | §6.2 |
| R18 | `Cargo.lock` : `ring` 0.17.14 | weebo-portail `0427d71` | §6.2, §8 |
| R19 | Grafana, contact point webhook (HMAC-SHA256, `X-Grafana-Alerting-Signature`, horodatage facultatif `timestamp:corps`) ; chemin de lecture des alertes en cours non trouvé, https://grafana.com/docs/grafana/latest/alerting/configure-notifications/manage-contact-points/integrations/webhook-notifier/ ; 13.3.2 | lu le 2026-11-30 | §6.2, §6.P.6 |
| R20 | `deploy/charts/weebo-portail/templates/networkpolicy.yaml:62-97` (CiliumNetworkPolicy de l'opérateur : apiserver, DNS, `toFQDNs` sur 443) | weebo-portail `0427d71` | §6.2 |
| R21 | Décisions de l'exploitant, session du 2026-11-30 (questions ouvertes de la 0019 : corps du webhook pas maintenant, label `namespace` accepté, `info` dans l'onglet seulement, ClickStack et Grafana constatés par le §6.P) | 2026-11-30 | §15 |
| R22 | Décisions de l'exploitant après la revue finale, session du 2026-11-30 (un écrivain, alertes hors copie publique, convention de nom Gatus / Uptime Kuma, listes `link_hosts` et `namespaces`, secret illisible = source désactivée, `http` pour `*.svc` seulement) | 2026-11-30 | §4, §6, §15 |
| R23 | Commits de la branche `feat/rfc-0018-0019` (PR #2) : `cd2b634`, `1fc3a65`, `bb8dfef`, `8055a6c`, `d493dd6` et la correction des écarts du webhook ; `Cargo.lock` : `hyper` 1.13.0, `hyper-util` 0.1.21 | PR #2, 2026-11-30 | §18 |

---

## 18. Revision against the tree (2026-11-30)

Livré en cinq phases sur `feat/rfc-0018-0019` (PR #2, [R23]), après la
RFC 0018. `task lint`, `task test` (435 tests Rust, 145 tests UI, la
nouvelle cible de fuzz `prometheus_text` : 30 s, 2,1 M exécutions, aucun
plantage), `task chart:test` et `task audit` passent.

**Pas livré**

- **ClickStack** : aucune API de liste confirmée (décision 6) ;
  `kind = "clickstack"` est refusé au démarrage (« no adapter yet »).
- **Grafana** : livré sur le chemin que nomme le texte, derrière sa
  propre configuration, avec un commentaire `shortcut:` ; le chemin et le
  `403` d'un rôle faible (§6.P.6) restent à constater (décision 7).
- **Gatus** : la forme de la réponse (§6.P.7) reste à constater ; seuls
  `name`, `group` et `results[].success/errors` sont lus.
- **§6.P** : aucune observation n'a tourné sur un cluster.

**Écarts avec le texte, et pourquoi**

1. Les métriques gardent le préfixe existant `weebo_catalog_`.
2. `ReadHttp` n'a pas changé : il prend déjà une taille par appel ;
   l'en-tête d'authentification est passé par appel.
3. **Limites du webhook** : le corps est borné à 64 Kio par axum après un
   `Content-Length` exigé (la feature `limit` de `tower-http` n'est pas
   allumée), le corps lu en 5 s, 16 appels à la fois. **Corrigé après
   l'implémentation** : la lecture des en-têtes n'était pas bornée ;
   l'écouteur passe d'`axum::serve` à `webhook::serve`, qui sert chaque
   connexion avec `hyper` (`header_read_timeout` 5 s), garde 64 connexions
   ouvertes au plus et coupe toute connexion à 15 s. `hyper` et
   `hyper-util` deviennent des dépendances directes de l'opérateur ; ils
   étaient déjà dans `Cargo.lock` par axum. Test `slow_headers_are_cut`.
4. Le webhook répond aussi `411`, `413`, `431`, `408` ou `429` selon la
   limite atteinte ; le texte ne citait que `401`.
5. Le nom de l'en-tête d'horodatage de Grafana,
   `X-Grafana-Alerting-Timestamp`, est une hypothèse : Grafana le laisse
   configurer, la documentation dit de le poser.
6. Les sources sont lues dans la boucle `run` et données à la passe par
   `set_alert_reads`, plutôt que tenues par la passe ; `application`
   dépend désormais de `tokio` directement.
7. Le portail ne connaît que les sources qui ont battu au moins une fois
   (il n'a pas la configuration de l'opérateur) : « Alertes non lues »
   nomme les sources muettes ou périmées qu'il voit. Une source déclarée
   qui n'a jamais répondu n'y figure pas ; sa condition
   `AlertSourceUnreachable` et la métrique `weebo_catalog_alert_source_up`
   la disent. Chaque fiche lue avec un onglet Exploitation coûte une lecture
   de l'index de plus.
8. Les secrets de jeton et de webhook viennent d'un seul Secret, clés
   `<id>` et `<id>-webhook`. **Corrigé après l'implémentation** : un
   secret de webhook illisible désactivait toute la source ; il ne ferme
   plus que le webhook (chaque appel refusé), la source reste lue à chaque
   passe, comme le voulait la décision 14. Test
   `an_unreadable_webhook_secret_closes_the_webhook_only`.
9. L'envtest passe par un vrai apiserver et vérifie que la CRD installée
   porte les champs d'alerte ; « CRD ancienne : feature éteinte » et
   « feature éteinte » sont couverts par des tests unitaires.
10. Les tests du webhook tournent l'un après l'autre (`SERIAL`) : la
    capture des journaux de `unknown_webhook_id_is_not_logged` n'est pas
    fiable en parallèle.

**Revue de la PR #2 (2026-12-03)**

- « Ce qui bloque » : les alertes sont triées (critique, avertissement,
  inconnue, puis la plus ancienne, comme `bound`) **avant** la coupe à 50 ;
  les 100 lectures de `CatalogOperations` partent huit à la fois, dans
  l'ordre, sur le même budget (`alerts_never_shrink_the_existing_blocks`).
- §4.3 : un hôte vide ou qui n'est pas un nom d'hôte (schéma, port,
  chemin, `@`) dans `link_hosts` est refusé sous sa propre clé :
  `features.alerts.sources[am].link_hosts: "<valeur>" is not a host name
  (no scheme, port, path nor @)`, et non plus avec le message de
  `namespaces` du tableau du §4.3.
- §4.1, brique : deux Applications du même nom (deux namespaces d'Argo CD)
  rendent la brique ambiguë ; elle ne prend aucune alerte, comptée non
  rattachée (`brick_with_an_ambiguous_application_takes_no_alert`).
- T5 : `namespaces` absent reste « tout namespace de team » (décisions 5
  et 13) ; le changer contredirait une décision. Les valeurs du chart et
  `docs/interfaces-et-exploitation.md` disent maintenant qu'une source
  dont les règles ne sont pas revues doit porter `namespaces`.
- T3 : l'horodatage Grafana reste facultatif (le §4.4 et [R19]) ; les
  valeurs et la doc demandent de le régler sur le point de contact.
- La liste des vérifications sur le cluster est dans
  `docs/verifications-cluster.md`.

**Menaces (§7.1) et leurs tests**

| # | Test qui le prouve |
| --- | --- |
| T1, T3 | `webhook_without_secret_is_refused`, `webhook_bad_signature_is_refused`, `old_grafana_timestamp_is_refused` |
| T2 | `webhook_body_never_becomes_an_alert` |
| T4 | `webhook_bursts_wake_once`, `slow_webhook_is_cut`, `slow_headers_are_cut`, `oversized_webhook_body_is_refused`, `refused_calls_do_not_spend_a_source_budget` |
| T5 | `alert_outside_source_namespaces_is_dropped`, `unmatched_alert_is_dropped`, `brick_alert_follows_destination_namespace`, `alerts_follow_operations_rights` (envtest) |
| T6 | `hostile_alert_is_text`, `bidi_and_zero_width_are_stripped`, `link_outside_link_hosts_is_dropped` |
| T7 | `huge_source_answer_is_refused`, `slow_source_does_not_hold_the_pass`, la cible de fuzz `prometheus_text` |
| T8 | `source_error_has_no_body_nor_token` |
| T9 | `alerts_url_must_be_https_or_svc`, `alert_egress_per_source`, `webhook_ingress_needs_webhook_from` |
| T10 | `conditions_have_no_url` |
| T11 | `public_copy_has_no_alerts` |
| T12 | `unknown_webhook_id_is_not_logged` |

**§8** : `ring` 0.17.14 devient direct (il était transitif) ; `hyper`
1.13.0 et `hyper-util` 0.1.21 deviennent directs (écart 3). Aucune crate
nouvelle dans `Cargo.lock`. `task audit` passe (pnpm : un avis modéré sans
rapport, sous le seuil ; scan d'image sauté faute d'`IMAGE`).

**§4.5** : les mocks sont restés tels qu'écrits ; pas de capture d'écran
jointe.

