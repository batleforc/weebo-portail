# RFC 0016 — Les liens entre briques, et les workspaces dans le graphe

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Implemented (2026-11-30 ; phases 1 et 2 : `da2388f` et le commit de la phase 2) |
| Short       | Briques et workspaces dans le graphe                          |
| Settles     | Comment une brique dit ce qu'elle utilise, et comment les workspaces de la personne entrent dans le graphe (Eclipse Che → workspace → BatleHub) |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5                                               |
| Created     | 2026-11-30                                                    |
| Supersedes  | RFC 0014 §3, non-goal « Lier un workspace à un projet », pour le graphe seulement |
| Touches     | `crates/domain` (`brick()`, références), `crates/catalog-api` (`ResourceSpec.relations`), `crates/adapters-outbound` (annotations de l'Application), `crates/portal-http` (`Brick`, `GET /api/v1/me/workspaces`), `ui` (`relations.ts`, `graph.ts`, vues du graphe, fiche de brique), CRD `Resource`, docs |
| Risk        | medium                                                        |

> Document de référence (~4 500 mots) : le §1 et le §15 suffisent pour décider.

---

## 1. Summary

Aujourd'hui, seul un **projet** déclare ses relations, dans son
`catalog-info.yaml` (RFC 0014). Une brique de la plateforme (une Application
Argo CD) n'en a aucune, et un workspace n'est pas dans le graphe. On ne voit
donc pas que les workspaces tournent sur Eclipse Che, ni qu'ils tirent leurs
paquets de BatleHub. Cette RFC donne deux sources de liens nouvelles.

1. **Une brique déclare ce qu'elle utilise** par une annotation sur son
   Application Argo CD, avec la grammaire de références de la RFC 0014.
2. **Les workspaces de la personne** deviennent des nœuds de son graphe,
   avec trois liens que le portail lit déjà ou peut lire avec son jeton :
   *hébergé par* Che, *image* (le projet qui la publie), *miroir de paquets*
   (BatleHub, par la feature `registry-config` du durcissement).

### Before / after

```yaml
# Application Argo CD de weebo-si (2.argo) : ce que l'équipe plateforme écrit
metadata:
  name: che
  annotations:
    catalog.weebo.io/depends-on: "resource:dex, resource:devworkspace-operator, resource:traefik"
```

```text
# aujourd'hui
graphe centré sur Eclipse Che   « Eclipse Che n'utilise rien et n'est utilisé
                                  par aucun projet que vous lisez. »

# avec cette RFC
graphe centré sur Eclipse Che   UTILISÉ PAR · 3                UTILISE · 3
                                weebo-si (workspace)  ──┐      Dex
                                weebo-portail (ws)    ──┼─→ Che ─→ devworkspace-operator
                                weebo-dotfiles (ws)   ──┘      Traefik
graphe centré sur un workspace  Eclipse Che ←hébergé par─ weebo-si ─image→ weebodevimage
                                                                    ─miroir→ BatleHub
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        P1["projet (catalog-info.yaml)"] -->|"relations"| G1["graphe"]
        B1["brique (Application)"] -.->|"aucune"| G1
    end
    subgraph W["avec cette RFC"]
        P2["projet"] -->|"relations"| G2["graphe de la personne"]
        B2["Application : annotation depends-on"] -->|"opérateur → Resource.spec.relations"| G2
        D["DevWorkspace de la personne (son jeton)"] -->|"hébergé par, image, miroir"| G2
    end
```

Les liens d'un workspace ne quittent jamais la session de sa personne : ils
sont calculés à la lecture, avec son jeton, et ne sont écrits nulle part.

---

## 2. Motivation

1. **Une brique ne dit pas ce qu'elle utilise.** `brick()`
   (`crates/domain/src/lib.rs`, [R1]) ne lit de l'Application que ses
   labels, son nom, sa synchronisation et sa santé ; `ResourceSpec`
   (`catalog-api/src/lib.rs`, [R1]) n'a aucun champ de relation. La vue
   centrée sur Eclipse Che, Forgejo ou Authentik est vide, alors que la
   plateforme repose sur ces liens (61 Applications, [R2]).
2. **Les workspaces sont invisibles dans le graphe.** Ils sont la raison
   d'être de Che, et le premier client de BatleHub : `registry-config` du
   durcissement copie dans chaque namespace de workspace la configuration
   qui pointe vers le miroir [R3]. Aucun des deux liens n'apparaît.
3. **« Qui casse si BatleHub tombe ? » n'a pas de réponse.** La vue centrée
   sur BatleHub ne montre que les projets qui le déclarent, jamais les
   workspaces qui en dépendent chaque jour.

---

## 3. Goals / non-goals

**Goals**

- Une brique déclare ses relations vers d'autres briques ou des projets,
  par une annotation de son Application, sans droit nouveau.
- Les workspaces de la personne apparaissent dans **son** graphe, reliés à
  la brique qui les héberge, au projet de leur image et au miroir de
  paquets qu'ils utilisent.
- Les vues de la RFC 0015 (ensemble, centrée, tableau) montrent ces liens
  sans changer leurs bornes.

**Non-goals**

- **Les instances de bases de données comme nœuds** (`forgejo-pg`,
  `batlehub-valkey`) : ce ne sont pas des Applications ; les lister demande
  de lire les CR de quatre opérateurs (CNPG, Valkey, MongoDB, ClickHouse).
  Décision 4 du §15.
- **Les workspaces des autres** : un workspace est personnel (RFC 0009) ;
  aucun graphe ne montre celui d'une autre personne, même à un admin.
- **Lier un workspace aux projets qu'il clone** (`projects[].git` du
  devfile) : la RFC 0014 l'avait exclu ; il reste exclu ici, faute de
  savoir comparer une URL de clone à un emplacement sans faux positifs.
  L'image suffit au besoin exprimé.
- **Déduire automatiquement les liens entre briques** (par namespace, par
  CR) : une déduction se trompe sans prévenir ; une déclaration se relit.
- **Valider à l'écriture qu'une brique cible existe** : même règle que la
  RFC 0014, une référence non résolue est dite, jamais refusée.

---

## 4. User-facing design

### 4.1 Configuration

Côté plateforme, rien d'obligatoire : une Application sans annotation n'a
pas de relation, comme aujourd'hui.

```yaml
# Application Argo CD
metadata:
  annotations:
    catalog.weebo.io/depends-on: "resource:dex, resource:traefik, component:weebo/weebodevimage"
```

Côté portail, deux clés nouvelles de `[features.dashboard]`, absentes par
défaut (aucun lien de workspace n'est alors dessiné, rien n'est lu de plus) :

```toml
[features.dashboard]
# La brique qui héberge les workspaces : le nom de sa Resource.
host_brick = "che"
# La brique du miroir de paquets, reliée quand registry-config est posé.
mirror_brick = "batlehub"
```

### 4.2 Behaviour rules

**Relations d'une brique.**

- L'annotation est une liste de références séparées par des virgules, de
  la forme de la RFC 0014 (`[<kind>:][<team>/]<name>`) ; `kind` vaut
  `resource` par défaut, `component` est accepté (une brique qui utilise un
  projet), `api` aussi. 32 au plus, comme un projet.
- Le type de relation est toujours « dépend de » : l'annotation n'a qu'une
  clé (décision 2 du §15).
- Une référence invalide est écartée et dite par une condition
  `RelationInvalid` sur la `Resource`, affichée dans la fiche de la brique
  (onglet Déploiement, section Avertissements).
- Résolution : comme la RFC 0014, dans le navigateur, contre les listes
  déjà lues (projets, briques). Une brique illisible ou absente donne « non
  résolue », même texte.

**Workspaces.**

- Seuls les workspaces que `GET /api/v1/me/workspaces` rend à la personne
  (RFC 0009), donc les siens, et seulement quand le tableau de bord est
  allumé.
- Trois liens par workspace, chacun omis quand il n'est pas connu :

| Lien | Lu où | Mène à |
| --- | --- | --- |
| hébergé par | toujours | la brique `host_brick` |
| image | l'image du premier conteneur du devfile aplati (`spec.template.components[].container.image`) | le projet dont une facette `angos` porte ce dépôt d'image, sinon « non résolue » avec le dépôt |
| miroir | une ConfigMap du namespace du workspace qui porte `hardening.weebo.io/managed-by: weebo-si-operator` **et** `controller.devfile.io/mount-to-devworkspace: "true"` : une copie montée dans les workspaces par le durcissement, ce que fait `registry-config` [R3] | la brique `mirror_brick` |

- Dans la vue d'ensemble, les workspaces forment un groupe « Mes
  workspaces » ; dans la vue centrée, un workspace est un nœud de nature
  « workspace », qui mène à sa fiche (`/workspaces/<nom>`), et le graphe
  peut se centrer sur lui (`/graphe/workspaces/<nom>`).
- La vue centrée sur Che ou BatleHub montre les workspaces de la personne
  parmi « Utilisé par », sous la même borne de 24.

### 4.3 Validation

| Condition | Comportement | Visible où |
| --- | --- | --- |
| annotation illisible ou référence hors forme | référence écartée | condition `RelationInvalid` de la `Resource`, fiche de la brique |
| plus de 32 références | 32 gardées | condition `RelationsTruncated` |
| `host_brick` ou `mirror_brick` absent de la liste des briques | lien « non résolu » | dessin et tableau, comme une référence |
| image hors forme (plus de 512 caractères, contrôle) | pas de lien image | rien |

Rejeté au démarrage : `host_brick` ou `mirror_brick` qui n'est pas un nom
DNS.

### 4.4 API surface

| Method | Path | Auth | Who may call | Limit |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/resources` (par brique : `relations`) | session | inchangé | inchangée |
| GET | `/api/v1/me/workspaces` (par workspace : `image`, `mirror`) | session | la personne, ses workspaces | inchangée |

- `relations` : la même forme que `ProjectSummary.relations`
  (`ProjectRelation`), lue de `Resource.spec.relations`.
- `image` : le dépôt d'image sans étiquette ni condensat
  (`registry.internal/weebo/weebodevimage`), 512 caractères au plus.
- `mirror` : un booléen, vrai quand la ConfigMap de `registry-config` est
  présente.

### 4.5 Mocks

**Vue centrée sur Eclipse Che, nominal**

```text
GRAPHE › Eclipse Che                           [GRAPHE|TABLEAU] Profondeur [1 ▾]
Eclipse Che · utilisé par 3 · utilise 3
UTILISÉ PAR · 3                         UTILISE · 3
 weebo-si          workspace · actif ─┐  ┌─→ Dex                    brique · à jour
 weebo-portail     workspace · arrêté ┼→ Che ─→ devworkspace-operator brique · à jour
 weebo-dotfiles    workspace · actif ─┘  └─→ Traefik                brique · à jour
```

Décide : les workspaces de la personne parmi les utilisateurs de Che, avec
leur état en mot ; les dépendances déclarées par l'annotation à droite.

**Vue centrée sur un workspace**

```text
GRAPHE › weebo-si (workspace)
UTILISE · 3
 Eclipse Che     brique · à jour     hébergé par
 weebodevimage   projet · à faire    image
 BatleHub        brique · à jour     miroir de paquets
```

**Vue d'ensemble par team, avec le groupe des workspaces**

```text
┌Mes workspaces┐ ─3→ ┌Eclipse Che┐     ┌Team weebo──────┐ ─12→ ┌BatleHub┐
│3 workspaces  │ ─3┄▶ ┌BatleHub┐       │18 projets      │
└──────────────┘ ─3→ (Team weebo)      └────────────────┘
```

**Image non résolue**

```text
 registry.internal/weebo/weebodevimage   image · non résolue
 vérifiez le nom, ou demandez à l'autre team de partager le projet
```

**Tableau de bord éteint** : aucun nœud de workspace, aucune phrase ; la vue
centrée sur `/graphe/workspaces/x` dit le panneau « introuvable ».

---

## 5. Architecture

### 5.1 Deux sources, une résolution

```mermaid
flowchart LR
    A["Application (annotation)"] -->|"opérateur, droits inchangés"| R["Resource.spec.relations"]
    R -->|"GET /resources (jeton de la personne)"| U["navigateur : resolve()"]
    P["ProjectSummary.relations (RFC 0014)"] --> U
    D["DevWorkspace, ConfigMap registry-config (jeton de la personne)"] -->|"GET /me/workspaces"| U
    U --> G["arêtes : projets, briques, workspaces"]
```

Ce diagramme montre que la résolution reste unique et sans requête (RFC 0014
§5.1) : elle reçoit simplement deux sortes de déclarants de plus.
Invariant : **parce que les liens d'un workspace sont calculés dans la
réponse de `/me/workspaces`, rendue avec le jeton de sa personne, aucun
autre compte ne peut voir qu'un workspace existe, ni ce qu'il utilise.**

### 5.2 Un déclarant de plus dans `resolve()`

`relations.ts` passe d'un déclarant (`ProjectSummary`) à trois : projet,
brique, workspace. `Edge.from` devient une union de ces trois sortes ;
`graph.ts` gagne la nature « workspace » et le groupe « Mes workspaces ».
`overview()` et `ego()` gardent leurs bornes (24 par colonne, profondeur 2).

---

## 6. Detailed design

### 6.1 `domain` et `catalog-api`

- `ApplicationView` gagne `annotations` (seule
  `catalog.weebo.io/depends-on` est lue) ; `brick()` analyse l'annotation
  avec `descriptor::entity_ref` (RFC 0014), défaut `resource`.
- `ResourceSpec.relations: Vec<Relation>` (`length(max = 32)`, mêmes
  schémas que `ComponentStatus.relations`) ; `ResourceStatus` porte les
  conditions `RelationInvalid` et `RelationsTruncated`.

### 6.2 `adapters-outbound`

- `ArgoApplications` lit `metadata.annotations` de l'Application qu'elle
  lit déjà (`lib.rs`, `ApplicationSource::list` [R1]) : aucun verbe ni
  ressource de plus.

### 6.3 `portal-http`

- `Brick` gagne `relations` (`ProjectRelation`), vide non sérialisé.
- `Workspace` gagne `image` et `mirror` ; `dashboard.rs` lit l'image du
  devfile aplati qu'il lit déjà (`spec.template`) et liste les ConfigMap du
  namespace du workspace avec le sélecteur
  `hardening.weebo.io/managed-by=weebo-si-operator,controller.devfile.io/mount-to-devworkspace=true`,
  `limit=1`, avec le jeton de la personne.
- `DashboardConfig` gagne `host_brick` et `mirror_brick`, rendus à l'UI par
  `GET /api/v1/me` (à côté de `dashboard`).

### 6.4 `ui`

- `relations.ts` : déclarants brique et workspace ; `graph.ts` : nature
  `workspace`, groupe « Mes workspaces » ; `route.ts` :
  `/graphe/workspaces/<nom>` ; `BrickCard.vue` : « Utilise » et « Utilisé
  par », comme la fiche d'un projet ; `WorkspaceCard.vue` : lien « Voir le
  graphe ».

### 6.P Proof against a real client

Client : Google Chrome 158 sur `portal.weebo.poc`, opérateur réel, Che et
BatleHub de weebo-si ; Orca.

1. Après une passe, `kubectl get resource -n catalog-public che -o
   jsonpath='{.spec.relations}'` rend les trois références de l'annotation.
2. La vue centrée sur Eclipse Che montre, pour `max`, ses trois workspaces
   parmi « Utilisé par » et Dex, devworkspace-operator, Traefik à droite.
3. **Refus** : `alice`, sans workspace, ouvre la même vue : aucun nœud de
   workspace, et la réponse de `GET /api/v1/me/workspaces` capturée ne
   contient rien de `max`.
4. **Refus** : `/graphe/workspaces/weebo-si` ouvert par `alice` donne le
   panneau « introuvable », sans requête de plus que la liste.
5. Un workspace dont le namespace porte la ConfigMap de `registry-config`
   montre « miroir de paquets → BatleHub » ; supprimer la ConfigMap le
   retire à la lecture suivante.
6. Une annotation `catalog.weebo.io/depends-on: "Resource:Foo!"` donne la
   condition `RelationInvalid` sur la `Resource` et la ligne dans la fiche
   de la brique.
7. **À vérifier d'abord** : le jeton d'une personne liste les ConfigMap de
   son propre namespace de workspace (RBAC de Che et du durcissement), et
   aucune autre feature du durcissement ne pose la même paire de labels.
   Si l'un des deux est faux, le lien « miroir » est omis et la décision 3
   rouverte.

**Deliberately untouched**, so reviewers do not go looking:

- Les droits de l'opérateur : il lit déjà les Applications, annotations
  comprises.
- `relations.ts` `written()`, la garantie T1 de la RFC 0014 : inchangées.
- Le contrôle `workspace-*` et la santé des projets : un workspace reste
  hors de toute santé de projet (RFC 0009).

---

## 7. Security

**Rating:** medium — une annotation écrite par qui écrit les Applications
devient du texte affiché à tous ; un nouvel appel lit des ConfigMap avec le
jeton de la personne ; des données personnelles (ses workspaces) entrent
dans le graphe.

### 7.1 Threat model

```mermaid
flowchart LR
    A["auteur d'une Application (dépôt weebo-si)"] -- "annotation" --> O["opérateur"]
    O -- "Resource.spec.relations, bornées" --> K["apiserver"]
    K -- "jeton de la personne" --> P["portail"]
    W["DevWorkspace, ConfigMap (namespace de la personne)"] -- "jeton de la personne" --> P
    P -- "JSON" --> U["navigateur"]
```

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Divulgation : le graphe d'une personne montre les workspaces d'une autre | `/me/workspaces` | la liste est lue avec le jeton de la personne dans son namespace (RFC 0009) ; aucune autre route ne rend un workspace ; test `workspace_edges_are_the_viewers_only` | aucun |
| T2 | Falsification : annotation hostile (taille, contrôle, balisage) | `brick()` | `entity_ref` (alphabet, 63 caractères, 32 références) ; schéma CRD ; rendu en texte ; tests `hostile_brick_annotation_is_bounded`, fuzz `descriptor` étendu à l'annotation | aucun |
| T3 | Divulgation : une brique cite un projet privé, et son nom s'affiche à tous ceux qui lisent la brique | annotation | même règle que la RFC 0014 décision 9 : le nom écrit est visible, la cible jamais (résolution côté navigateur) | le nom écrit dans l'annotation, accepté comme pour un projet public |
| T4 | Déni de service : un namespace de workspace à des milliers de ConfigMap | `dashboard.rs` | sélecteur de label côté serveur, `limit=1`, un appel par namespace et non par workspace ; test `mirror_reads_one_configmap_at_most` | aucun |
| T5 | Usurpation : une ConfigMap posée à la main par la personne avec le label de `registry-config` | `dashboard.rs` | le lien n'ouvre aucun droit : il dit « miroir » dans le graphe de cette personne seulement | la personne se ment à elle-même (accepté) |
| T6 | Injection : une image hostile dans le devfile | `dashboard.rs` | 512 caractères, sans contrôle, rendue en texte, jamais de lien construit depuis elle | aucun |

### 7.2 Authentication and authorisation

Aucun droit nouveau pour l'opérateur. Le portail lit les ConfigMap du
namespace de workspace avec le jeton de la personne : si elle n'en a pas le
droit, le lien « miroir » est omis (§6.P.7), jamais lu avec un autre
compte.

### 7.3 Input handling and injection

Entrées nouvelles : l'annotation (bornée par `entity_ref`), l'image du
devfile (bornée, texte), la présence d'une ConfigMap (un booléen).

### 7.4 Secrets and cryptography

Aucun secret : seule la présence de la ConfigMap est lue, jamais son
contenu, et jamais un Secret (`registry-config` en écrit aussi).

### 7.5 Abuse and resource exhaustion

Voir T4 : un appel de liste de plus par namespace de workspace, borné.

### 7.6 Existing defences that still hold

Résolution sans requête (RFC 0014 T1), noms en texte (T7), bornes des vues
(RFC 0015 T5), workspaces personnels (RFC 0009).

---

## 8. Supply chain

Aucune dépendance nouvelle : `entity_ref` et le client Kubernetes
existent. `task audit` est inchangé.

---

## 9. Data and privacy

| Data | Personal? | Where stored | Retention | Who can read it | Leaves the instance? |
| --- | --- | --- | --- | --- | --- |
| `Resource.spec.relations` | non | etcd, avec la `Resource` | tant que l'Application existe | qui lit la brique | non |
| image et miroir d'un workspace | oui : les outils d'une personne | nulle part : calculés à la lecture | — | la personne seulement | non |

---

## 10. Operability

### 10.1 Observability

Aucune métrique nouvelle ; la passe journalise le nombre de références
écartées par brique, comme les avertissements d'aujourd'hui.

### 10.2 Failure modes

| Failure | Detected by | Behaviour | Recovery |
| --- | --- | --- | --- |
| annotation invalide | condition `RelationInvalid` | référence écartée | l'équipe plateforme corrige |
| ConfigMap illisible (403) | réponse de l'apiserver | lien « miroir » omis, rien d'autre | RBAC, §6.P.7 |
| tableau de bord éteint | `me.dashboard` | aucun workspace dans le graphe | — |
| `host_brick` absent du catalogue | résolution | « non résolue » | configuration |

### 10.3 Performance and capacity

Un appel de liste de ConfigMap par namespace de workspace à chaque
`/me/workspaces` (une personne a un namespace). `Resource` : 32 relations
de plus au plus par brique, ~5 Ko pour les 62 briques de weebo-si.

---

## 11. Other concerns

- **Accessibility** : la nature « workspace » est dite dans le nom
  accessible des nœuds ; le tableau garde chaque lien en mots.
- **Internationalisation** : le portail n'a que le français.
- **Compliance** : aucun contrôle touché.
- **Licensing** : inchangé.
- **Documentation** : `docs/relations.md` ; le guide de weebo-si gagne
  l'annotation des Applications.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Ne rien faire | motivations 1 à 3 |
| Déclarer les briques comme des projets d'une team « plateforme » | chaque brique en double (brique et projet), deux états à tenir |
| Un `catalog-info.yaml` par Application dans weebo-si | un fichier par brique et une lecture de forge de plus ; l'annotation est à côté de ce qu'elle décrit |
| Déduire les liens par namespace (une CR CNPG dans le namespace d'une Application) | droits de lecture sur quatre opérateurs, déductions fausses sans le dire |
| Lire `WeeboSiConfig` pour savoir si `registry-config` est actif | une CR d'un autre produit, lisible par l'admin seulement ; la ConfigMap dit la même chose, dans le namespace de la personne |

---

## 13. Rollout and compatibility

- **Défaut** : sans annotation et sans `host_brick`/`mirror_brick`, le
  graphe est celui d'aujourd'hui.
- **CRD** : `Resource` gagne `spec.relations` ; à appliquer avant le chart
  (Helm n'applique pas `crds/`).
- **Retour arrière** : les relations disparaissent avec le champ ; aucune
  donnée à migrer.

---

## 14. Test plan

- **Unit** (`domain`) : annotation → relations (défaut `resource`,
  `component`, bornes, erreurs).
- **Integration** (`application`, `portal-http`) : `Resource` écrite avec
  ses relations ; `Brick.relations` ; `Workspace.image`, `mirror` (ConfigMap
  présente, absente, 403).
- **UI** (vitest) : `resolve()` à trois déclarants ; vue centrée sur Che et
  sur un workspace ; groupe « Mes workspaces » ; tableau de bord éteint.
- **Security** : `workspace_edges_are_the_viewers_only` (T1),
  `hostile_brick_annotation_is_bounded` (T2), `mirror_reads_one_configmap_at_most`
  (T4) ; T3, T5 acceptés ; T6 dans le test de T2 côté UI.
- **Proof** : §6.P.

---

## 15. Decisions and open questions

### Resolved

1. *Où une brique déclare-t-elle ses liens ?* — **Une annotation sur son
   Application Argo CD**, lue par l'opérateur qui la lit déjà. Demandé par
   l'exploitant (« vraie fonctionnalité ») le 2026-11-30 [R4].

2. *Une seule clé (`depends-on`) ou aussi des clés d'API pour une
   brique ?* — **Une seule clé** : les API de plateforme sont rares et la
   RFC 0014 dit déjà qu'aucun projet ne les fournit. Recommandé par le
   brouillon, retenu par l'exploitant [R5].
3. *Le lien « miroir » par les ConfigMap montées par le durcissement, lues
   avec le jeton de la personne ?* — **Oui**, détecté par la paire de
   labels (`managed-by: weebo-si-operator`, `mount-to-devworkspace`) [R3],
   omis sans bruit quand le droit manque ; §6.P.7 le vérifie, et un label
   `hardening.weebo.io/feature: registry-config` sera demandé au
   durcissement. Recommandé par le brouillon, retenu par l'exploitant [R5].
4. *Les instances de bases de données comme nœuds ?* — **Non dans cette
   RFC** : il faudrait lire les CR de quatre opérateurs ; une RFC à part si
   le besoin se confirme. Recommandé par le brouillon, retenu par
   l'exploitant [R5].

### Still open

Aucune.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | Relations des briques : annotation, `ResourceSpec.relations`, `Brick.relations`, résolution à deux déclarants, fiche de brique ; tests de T2. Utile seule. |
| 2 | Workspaces : `host_brick`, `mirror_brick`, `Workspace.image`, `mirror`, nature et groupe « workspace », vue centrée sur un workspace ; tests de T1, T4. |

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | weebo-portail : `crates/domain/src/lib.rs` (`ApplicationView`, `brick()`), `crates/catalog-api/src/lib.rs` (`ResourceSpec`), `crates/portal-http/src/dashboard.rs` (`DevWorkspaceSpec.template`, `Requested`), `crates/adapters-outbound/src/lib.rs` (`ArgoApplications`) | weebo-portail `dc14ccc` | §2, §6 |
| R2 | `git grep -h -A4 "^kind: Application$" -- 2.argo` sur weebo-si : 61 Applications | weebo-si `51f3c2b`, 2026-11-30 | §2 |
| R3 | weebo-si-hardening `docs/bricks/registry-config.md` (« … copied into every workspace namespace of a team », miroir BatleHub) ; `crates/weebo-si-registry-config-adapters/tests/registry_envtest.rs:262-271` (la copie porte `controller.devfile.io/mount-to-devworkspace: "true"` et `hardening.weebo.io/managed-by: weebo-si-operator`) | weebo-si-hardening `20615b2` | §1, §2, §4.2, §15 |
| R4 | Choix de l'exploitant, session du 2026-11-30 (« Vraie fonctionnalité (RFC) ») | 2026-11-30 | §15 |
| R5 | Décisions de l'exploitant, session du 2026-11-30 (« on prend tes reco ») | 2026-11-30 | §15 |

---

## 18. Revision against the tree (2026-11-30)

Phase 1 `da2388f`, phase 2 dans le commit qui ajoute cette section.

**Écarts avec le texte**

- **Avertissements d'une brique (§4.3)** : pas de condition
  `RelationInvalid` sur la `Resource` ; les références écartées vont dans
  `ResourceSpec.relationWarnings` (8 au plus, 256 caractères). La status
  d'une brique est écrite par la passe Build, qui la remplace entière : deux
  écrivains se seraient effacés. La fiche de la brique les montre parmi ses
  avertissements, comme prévu.
- **`host_brick`, `mirror_brick` (§6.3)** : rendus par
  `GET /api/v1/me/workspaces` (`WorkspaceList`), pas par `GET /api/v1/me` :
  le graphe lit cette liste de toute façon. Le chart les expose
  (`portal.dashboard.hostBrick`, `mirrorBrick`, vides par défaut).
- **Le lien « miroir »** : la ConfigMap est lue par
  `list_metadata` (métadonnées seules, jamais le contenu), décision 3.
- **Revue RGAA** : le groupe « Mes workspaces » se dit en workspaces
  (« 3 workspaces · 1 à traiter ») et son lien « ouvrir vos workspaces ».
- **Facette `angos`** : le lien « image » compare le chemin de l'image sans
  l'hôte du registre (`registry.internal:5000/weebo/x` → `weebo/x`) au nom
  de la facette, sans casse.

**Preuve (§6.P)** : observée par les suites automatisées et le stub
(Che → workspaces, workspace → image, BatleHub). **Pas encore observée** sur
un cluster : la §6.P.7 (le jeton d'une personne liste les ConfigMap de son
namespace, et aucune autre feature du durcissement ne pose la même paire de
labels) reste à faire au premier déploiement.

**Menaces (§7.1)** : T1 `workspace_edges_are_the_viewers_only`
(`ui/src/ProjectsPage.test.ts`) et la lecture dans le seul namespace du
jeton (`portal-http/tests/workspaces_reads.rs`) ; T2
`hostile_brick_annotation_is_bounded` (`domain/src/lib.rs`) et la cible de
fuzz `descriptor` étendue à l'annotation ; T4 la requête bornée
(`limit=1`, sélecteur) dans `workspaces_reads.rs` ; T6
`the_image_is_a_bounded_repository` (`portal-http/src/dashboard/tests.rs`) ;
T3 et T5 acceptés.

**Supply chain (§8)** : aucune dépendance ajoutée.

**Revue du 2026-12-03** : le test `mirror_reads_one_configmap_at_most` du
§14 n'existe pas sous ce nom ; sa preuve (un seul ConfigMap lu, `limit=1`,
sélecteur de label) est dans
`the_workspace_routes_send_gets_in_the_viewers_namespace_only`
(`crates/portal-http/tests/workspaces_reads.rs`).
