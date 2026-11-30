# RFC 0014 — Relations entre composants, graphe et détection en profondeur

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Accepted (2026-11-30)                                         |
| Short       | Relations et graphe                                           |
| Settles     | Qui utilise qui et par quelle interface, comment le voir d'un coup d'œil, et où l'opérateur cherche les technologies d'un dépôt |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5                                               |
| Created     | 2026-11-30                                                    |
| Supersedes  | —                                                             |
| Touches     | `crates/domain` (`descriptor`, `technologies`), `crates/catalog-api` (CRD `Component`), `crates/application` (`Forge`), `crates/adapters-outbound` (trois forges), `crates/portal-http` (`ProjectSummary`), `ui`, `fuzz`, docs |
| Risk        | medium                                                        |

---

## 1. Summary

Un `catalog-info.yaml` peut déjà dire de quoi un composant dépend
(`spec.dependsOn`) et quelles API il fournit ou consomme
(`spec.providesApis`, `spec.consumesApis`) [R1] ; l'opérateur ne lit
aucun des trois [R2]. Cette RFC les lit, les garde dans le statut du
`Component`, et le portail les montre à deux endroits : la colonne
« Objets liés » de la fiche, dont les emplacements « Utilise » et
« Utilisé par » attendent ces données depuis la RFC 0013 [R3], et une page
**Graphe** de toutes les applications que la personne lit, doublée d'une
vue en tableau. Les liens que le cluster connaît déjà sans déclaration
(un projet et ses Applications Argo CD, un projet et les briques où il a
des objets [R4]) entrent dans le même graphe. Enfin, l'opérateur cherche
les technologies au-delà de la racine du dépôt, à une profondeur et un
nombre de fichiers bornés, et lit aussi `package.json`.

### Before / after

```yaml
# catalog-info.yaml de weebo-portail : déjà valide, ignoré aujourd'hui
spec:
  type: service
  owner: group:weebo
  dependsOn:
    - component:weebodevimage        # même team
    - resource:forgejo               # une brique de la plateforme
  consumesApis:
    - kubernetes-api
  providesApis:
    - portal-api
```

```text
# aujourd'hui
fiche weebo-portail   Objets liés : Team weebo · Liens 1
technologies          mise.lock, mise.toml, Containerfile (racine seulement)

# avec cette RFC
fiche weebo-portail   Objets liés : Team weebo · Utilise 3 · Utilisé par 1 · Liens 1
graphe                weebo-portail ─dépend de→ weebodevimage
                      weebo-portail ─consomme kubernetes-api→ (non résolue)
technologies          + ui/package.json (pnpm 10.33.0)
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        D1["catalog-info.yaml"] -->|"Component : titre, liens, kind API"| O1["opérateur"]
        R1["racine : 5 noms exacts"] --> O1
    end
    subgraph W["avec cette RFC"]
        D2["catalog-info.yaml"] -->|"+ dependsOn, consumesApis, providesApis"| O2["opérateur"]
        TR["arbre du dépôt (1 à 5 appels)"] -->|"noms exacts, profondeur ≤ 3, 16 fichiers"| O2
        O2 -->|"status.relations (références brutes)"| P["portail"]
        P -->|"résolues contre ce que la personne lit"| G["fiche et graphe"]
    end
```

Le statut garde la **référence écrite par l'équipe**, jamais sa
résolution : c'est le portail qui résout, avec la liste que la personne
lit déjà, ce qui ne laisse pas d'un objet qu'elle ne lit pas plus que son
nom tel que l'autre équipe l'a écrit.

---

## 2. Motivation

1. **Une fiche ne dit pas qui utilise le projet.** Les emplacements
   « Utilise » et « Utilisé par » de la colonne « Objets liés » ne
   s'affichent jamais : aucune donnée ne les remplit [R3]. Changer
   `weebodevimage` sans savoir que deux devfiles en dépendent est le cas
   qui a fait demander la fonction (exploitant, 2026-11-30 [R5]).
2. **Les déclarations des équipes sont perdues.** `Spec` ne lit que
   `type`, `lifecycle`, `owner` et `system` (`descriptor.rs:138-144`
   [R2]) ; un `dependsOn` écrit aujourd'hui est accepté puis ignoré sans
   avertissement, faute de `deny_unknown_fields`.
3. **Rien ne montre l'ensemble.** Le catalogue est une liste par team
   (RFC 0013) ; voir que trois projets reposent sur la même brique demande
   d'ouvrir chaque fiche.
4. **Les technologies d'un monorepo sont invisibles.** `RootFile` est
   « cinq noms exacts : aucun listing de la racine »
   (`technologies.rs:30-31` [R6]) : le `package.json` de `ui/` de ce dépôt,
   le `Containerfile` d'un sous-dossier, ne sont jamais lus ; le projet
   paraît « technologies inconnues » ou incomplet.

---

## 3. Goals / non-goals

**Goals**

- L'opérateur lit `dependsOn`, `consumesApis` et `providesApis` du
  `Component` et les garde, bornés, dans son statut.
- La fiche d'un projet montre ce qu'il utilise et qui l'utilise, parmi ce
  que la personne lit.
- Une page Graphe montre les projets lisibles, leurs relations déclarées
  et les liens connus du cluster, avec une vue en tableau des mêmes
  relations.
- L'opérateur trouve `Containerfile`, `Dockerfile`, `mise.toml`,
  `.mise.toml`, `mise.lock` et `package.json` jusqu'à trois dossiers de
  profondeur, seize fichiers au plus, et dit d'où vient chaque technologie.

**Non-goals**

- **Révision déployée contre dernier commit, weebo-si comme composant
  d'administration, tableau de bord des déploiements** : RFC suivante
  (0015), qui s'appuiera sur ces relations.
- **Lier un workspace à un projet** : le devfile n'est pas un
  `catalog-info.yaml` ; c'est une autre lecture, sur un autre objet
  (namespace du workspace), à argumenter à part.
- **Les entités `System`, `Domain`, `Group`, `User`** : comptées et
  ignorées comme aujourd'hui (`descriptor.rs:198-199`) ; aucun écran ne
  les demande.
- **Valider qu'une référence existe** au moment de lire le descripteur :
  l'opérateur ne lit pas les autres teams avec les droits d'une team
  (RFC 0007 §5.4), et un refus aurait l'air d'une absence.
- **Un graphe de toute la plateforme pour l'admin** : le graphe est celui
  de la personne ; un compte admin lit plus, il voit donc plus.
- **`Cargo.toml`, `go.mod`, `pom.xml`, `requirements.txt`** : un analyseur
  par écosystème sur des fichiers hostiles est ce que la RFC 0008 a refusé
  [R7] ; `package.json` entre parce que deux clés suffisent (§6.3), les
  autres attendront une demande.
- **Lire un fichier par motif** (`*.Containerfile`, `Dockerfile.*`) : les
  noms restent exacts ; seul le dossier change.

---

## 4. User-facing design

### 4.1 Configuration

Aucune clé nouvelle côté portail ni côté chart. Les bornes de la détection
(profondeur 3, 16 fichiers, pages d'arbre) sont des constantes du code,
comme `MAX_FILE` aujourd'hui : un réglage par installation ne protège pas
mieux le quota et ouvre une valeur dangereuse.

Côté équipe, rien n'est obligatoire : sans `dependsOn` ni API déclarée,
le projet n'a que ses liens connus du cluster, et la fiche n'affiche pas
d'emplacement vide (RFC 0013, question 6).

### 4.2 Behaviour rules

- **Forme d'une référence** : `[<kind>:][<namespace>/]<name>` [R1]. Le
  `namespace` Backstage est lu comme le **nom de la team** ; absent ou
  `default`, c'est la team du composant qui déclare.
- **Kind par champ** : `consumesApis` et `providesApis` → `api` par
  défaut [R1] ; `dependsOn` → `component` par défaut. Backstage ne fixe
  pas de défaut pour `dependsOn` [R1] ; `component` est le cas courant
  d'ici, et une référence `resource:` reste possible.
- **Résolution** (portail, avec la liste que la personne lit) :
  `component:<team>/<nom>` → le projet de cette team portant ce nom ;
  `resource:<nom>` → la brique de ce nom ; `api:<team>/<nom>` → le projet
  de cette team qui fournit cette API (par `providesApis` ou par un
  document `kind: API` de son descripteur [R8]).
- **Non résolue** : une référence qui ne mène à rien de lisible est
  affichée telle qu'écrite, avec « non résolue ». Le portail ne distingue
  pas « n'existe pas » de « vous ne le lisez pas » (T1).
- **Utilisé par** se calcule à l'envers sur la même liste : un projet
  apparaît dans « Utilisé par » de X seulement si la personne lit ce
  projet et qu'il déclare X.
- **Liens connus du cluster** : chaque facette d'un projet (Application
  Argo CD, objet dans une brique [R4]) devient un lien « déployé par » ou
  « a des objets dans » vers la brique de la source (`argocd`, `angos`…),
  quand une brique de ce nom est lisible ; sinon vers un nœud au nom de la
  source.
- **Détection** : un fichier n'est lu que si son **dernier segment** est
  l'un des six noms exacts, à trois dossiers de la racine au plus, hors
  `node_modules`, `vendor`, `target`, `dist`, `build`, `.git` et tout
  dossier commençant par un point ; les seize plus proches de la racine
  (puis par ordre alphabétique) sont lus. La racine passe toujours en
  premier : le comportement d'aujourd'hui est un cas particulier.
- **Arbre illisible ou tronqué** : retour aux cinq noms de la racine,
  comme aujourd'hui, et un avertissement sur le statut.

### 4.3 Validation

Le descripteur n'est pas refusé pour une relation mal formée : la
référence est écartée et dite.

| Condition | Behaviour | Surfaced in |
| --- | --- | --- |
| référence hors de la forme [R1], kind inconnu, nom ou team hors des bornes (63 / 63 caractères, alphabet DNS) | écartée | avertissement du statut, affiché sur la fiche (« Avertissements ») |
| plus de 32 relations | les 32 premières gardées | même avertissement |
| arbre tronqué par la forge, ou plus de pages que la borne | racine seule | même avertissement |
| plus de 16 fichiers candidats | les 16 plus proches gardés | même avertissement, avec le compte |
| `package.json` illisible (JSON invalide, plus de 64 Kio) | ignoré | même avertissement que les fichiers de mise aujourd'hui [R6] |

### 4.4 API surface

Aucune route nouvelle. Une réponse s'étend :

| Method | Path | Auth | Who may call | Limit |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/components` (par projet : `relations`, `apis`, `facets`) | session | inchangé | inchangée (`MAX_READS` = 200 [R9]) |
| GET | `/api/v1/components/{ns}/{name}` (par technologie : `path`) | session | inchangé | inchangée |

`relations` : au plus 32 `{ type: dependsOn|consumesApi|providesApi,
kind: component|resource|api, team?, name }`. `apis` : les noms des API
que le projet fournit (au plus 16, `MAX_INTERFACES` [R8]). `facets` :
`{ source, name }` des facettes déjà lues (au plus 32, `MAX_FACETS`).
Handler `list_components` (`routes/projects.rs:691`) ; spec utoipa et
client HeyApi régénérés.

### 4.5 Mocks

Wireframes sur l'agencement de la RFC 0013, et une maquette HTML
construite sur les jetons de `batlehub-design` : [le graphe, sa vue
Tableau, la colonne « Objets liés » et l'état vide](assets/0014-graphe.html).

**Graphe — nominal**

```text
VUE              │ GRAPHE                     [GRAPHE|TABLEAU]  [Team ▾ toutes]
 Mon périmètre   │ 5 projets · 3 briques · 7 relations · 2 non résolues
 Ce qui bloque 8 │
 Graphe          │  TEAM WEEBO                      BRIQUES
CATALOGUE        │  ┌─────────────┐ dépend de ┌──────────────┐
 Projets       5 │  │weebo-portail├──────────▶│weebodevimage │
 …               │  └─────┬───────┘           └──────┬───────┘
                 │        │ a des objets dans        │ déployé par
                 │        ▼                          ▼
                 │  ┌─────────┐               ┌──────────┐
                 │  │ angos   │               │ Argo CD  │
                 │  └─────────┘               └──────────┘
                 │  ▚ consomme kubernetes-api — non résolue
```

Décide : rangs de gauche à droite (qui dépend à gauche), une couleur
d'état par nœud reprise des marques du catalogue, les références non
résolues listées sous le tracé plutôt que dessinées.

**Graphe — vue Tableau (même données)**

```text
DE              RELATION              VERS                ÉTAT DE LA CIBLE
weebo-portail   dépend de             weebodevimage       ▚ À FAIRE
weebo-portail   consomme l'API        kubernetes-api      non résolue
weebo-portail   a des objets dans     angos               ▦ À VOIR
weebodevimage   déployé par           Argo CD             ▦ À JOUR
```

Décide : une ligne par relation, triable comme les autres listes
(`ListTools`), lisible au lecteur d'écran sans le tracé.

**Graphe — vide et erreur**

```text
GRAPHE
Aucune relation : aucun projet lisible ne déclare dependsOn, consumesApis
ou providesApis, et aucun n'a d'objet dans une brique.
Voir « Décrire son projet » dans le User Guide.

GRAPHE
▚ Cluster injoignable — Le cluster ne répond pas. Le catalogue n'est pas
lisible pour le moment.                                     [RÉESSAYER]
```

**Fiche — Objets liés, avec une référence non lisible (refus du §6.P)**

```text
OBJETS LIÉS
TEAM WEEBO   Ce que la team weebo a à faire
UTILISE 3    weebodevimage            projet · dépendance
             forgejo                  brique · dépendance
             mobile/app-mobile-api    API · non résolue
UTILISÉ PAR 1  weebo-si               projet · dépendance
LIENS 1      Documentation ↗
```

Décide : chaque ligne dit sa nature et sa relation ; une référence non
résolue n'est pas un lien et ne dit pas pourquoi (T1).

**Fiche — Technologies, avec le chemin**

```text
TECHNOLOGIE   VERSION   SOURCE
rust          1.93.0    mise.lock
pnpm          10.33.0   ui/package.json
rust          1.93      crates/operator/Containerfile
⚠ 19 fichiers candidats, 16 lus (les plus proches de la racine)
```

Décide : la source devient un chemin ; l'avertissement dit ce qui n'a pas
été lu.

---

## 5. Architecture

### 5.1 L'opérateur garde des références, le portail résout

```mermaid
sequenceDiagram
    participant F as Forge
    participant O as Opérateur (jeton de lecture des dépôts)
    participant K as apiserver (status du Component)
    participant P as Portail (jeton de la personne)
    participant U as Navigateur
    O->>F: catalog-info.yaml (inchangé)
    O->>K: status.relations = références écrites, bornées
    U->>P: GET /api/v1/components
    P->>K: list, avec le jeton de la personne
    K-->>P: seulement ce que la personne lit
    P-->>U: projets + relations brutes + apis + facettes
    U->>U: résout les références contre cette liste
```

Ce diagramme montre que l'opérateur n'écrit jamais ce que « vaut » une
référence. **Invariant : parce que la résolution se fait sur la liste
déjà rendue à la personne, une relation ne peut pas révéler l'existence,
l'état ou le titre d'un projet que l'apiserver ne lui donne pas.**

### 5.2 La détection lit un arbre, pas des chemins devinés

```mermaid
flowchart TD
    H{"tête du dépôt changée ?"} -->|non| C["cache (slug, commit) : 0 appel"]
    H -->|oui| T["arbre récursif, 1 à 5 appels"]
    T --> V{"tronqué ou en échec ?"}
    V -->|oui| R["5 noms de la racine (comportement 0008)"]
    V -->|non| S["noms exacts, profondeur ≤ 3, hors dossiers exclus"]
    S --> N["16 plus proches de la racine"]
    N --> P["RepoPath::parse puis repo_file, 64 Kio chacun"]
```

Ce diagramme montre qu'un arbre refusé ne fait pas perdre la détection
d'aujourd'hui, et qu'aucun chemin n'est lu sans passer par le contrôle
existant des chemins (`RepoPath::parse`, `interfaces.rs:69-100` [R8]).

### 5.3 Le graphe est dessiné dans le navigateur

Le portail ne calcule pas de mise en page : il rend les mêmes données
que la liste. Le navigateur range les nœuds par rangs (plus long chemin),
ordonne chaque rang par barycentre en une passe, et dessine en SVG avec
des nœuds `<a>` focalisables. La vue Tableau lit les mêmes arêtes.

---

## 6. Detailed design

### 6.1 `domain` et `catalog-api`

- `descriptor.rs` : `Spec` gagne `depends_on`, `consumes_apis`,
  `provides_apis` (`Vec<String>`, `#[serde(default)]`). Une fonction
  `entity_ref(raw, default_kind)` rend `EntityRef { kind, team, name }` ou
  une erreur dite ; noms et teams bornés à 63 caractères (`MAX_WORD`) et à
  l'alphabet DNS ; au plus `MAX_RELATIONS = 32` gardées.
- `catalog-api` : `ComponentStatus.relations: Vec<Relation>`,
  `#[schemars(length(max = 32))]`, à la manière de `facets` et `checks`
  [R10]. `Relation { type_, kind, team: Option<String>, name }`.
- `Technology` gagne `path: Option<String>` (`length(max = 200)`, la
  borne de `RepoPath`) ; absent, c'est un fichier de la racine, ce qui
  garde la lecture des statuts écrits avant cette RFC.
- `technologies.rs` : `RootFile` devient `TechFile` (six noms, dont
  `PackageJson`), et un `package_json(bytes)` qui ne lit que
  `engines.node` et `packageManager` (`pnpm@10.33.0` → `pnpm`,
  `10.33.0`), 64 Kio au plus.

### 6.2 `application` et `adapters-outbound`

- `Forge` gagne `tree(slug, rev) -> Result<Tree, ForgeFailure>` :
  `Tree { paths: Vec<RepoPath>, truncated: bool }`, blobs seulement (ni
  lien symbolique, ni sous-module). Le commentaire « three `GET`s,
  nothing else » (`components.rs:218-219` [R11]) devient « quatre `GET` ».
  - **GitHub** : `GET /repos/{o}/{r}/git/trees/{sha}?recursive=1`, un
    appel ; `truncated` au-delà de 100 000 entrées ou 7 Mo [R12].
  - **Forgejo** : `GET /repos/{o}/{r}/git/trees/{sha}?recursive=true&page=N`,
    au plus 5 pages ; la taille de page est plafonnée par
    `setting.API.DefaultGitTreesPerPage` [R13], valeur à mesurer (§6.P.5).
  - **GitLab** : `GET /projects/:id/repository/tree?recursive=true&ref=…
    &pagination=keyset&per_page=100`, au plus 5 pages [R14].
- `read_files` (`components.rs:1201-1230`) devient : un `tree` quand la
  tête bouge, le filtre du §4.2, puis `repo_file` (déjà utilisé pour les
  définitions d'API) sur chaque chemin retenu. Le cache par
  `(slug, commit)` (`components.rs:282-284`) est gardé : sans changement de
  tête, aucun appel.
- Le compteur `forge_calls` (`components.rs:355`) compte chaque page
  d'arbre.

### 6.3 `portal-http`

- `ProjectSummary` gagne `relations`, `apis` (noms de `status.interfaces`
  et de `providesApis`, dédoublonnés) et `facets` (`source`, `name`), tous
  lus du `Component` déjà listé ; aucune lecture de plus.
- `ProjectTechnology` gagne `path`.

### 6.4 `ui`

- `relations.ts` (nouveau, pur) : `resolve(projects, bricks)` → arêtes
  `{ from, to | unresolved, type }` ; `usedBy(project, edges)`.
- `ProjectCard.vue` : emplacements « Utilise » et « Utilisé par » de la
  colonne « Objets liés », depuis la liste de la session (`bayProjects`),
  lue une fois (RFC 0013 §10.3).
- `GraphPage.vue` (nouveau) : `#/graphe`, bascule Graphe / Tableau, filtre
  par team ; `layout.ts` (nouveau, pur) pour les rangs et l'ordre.
- `SheetBay.vue` : « Graphe » dans le groupe « Vue », visible même sans
  tableau de bord.

### 6.P Proof against a real client

Client : Chrome stable sur `task ui:stub`, puis sur `portal.weebo.poc`
avec l'opérateur réel contre `git.weebo.poc` (Forgejo 16.0.7) et GitHub.
Suites : `crates/domain` (descripteur, `package.json`), `crates/application`
(faux Forgejo, GitHub, GitLab), vitest pour `relations.ts`, `layout.ts`
et les pages.

1. `weebo-portail` déclare `dependsOn: [component:weebodevimage]` : après
   une passe, `kubectl get component -n team-weebo weebo-portail -o
   jsonpath='{.status.relations}'` rend la référence ; la fiche de
   `weebodevimage` montre « Utilisé par : weebo-portail ».
2. **Refus** : `max`, membre de `mobile` seulement, ouvre le graphe. Un
   projet de `mobile` qui déclare `component:weebo/weebodevimage` (non
   partagé) affiche « weebo/weebodevimage · non résolue » ; la réponse de
   `GET /api/v1/components` capturée dans l'onglet réseau ne contient ni
   le titre, ni l'état, ni le namespace `team-weebo`.
3. Une référence `component:weebo/n-existe-pas` produit exactement le
   même texte que l'observation 2 : même DOM, aucune différence de délai
   mesurable, puisque rien n'est demandé pour résoudre.
4. Détection sur ce dépôt : la fiche liste `pnpm 10.33.0` avec la source
   `ui/package.json` (son seul champ lu : `packageManager`, il n'a pas
   d'`engines`) ; aucun chemin sous `ui/node_modules` n'apparaît ;
   le journal de la passe montre `forge_calls` augmenté du nombre de
   pages d'arbre et de fichiers lus, pas plus.
5. Forgejo : la taille de page réelle de `git/trees` est mesurée
   (`curl -s "…/git/trees/<sha>?recursive=true&per_page=10000" | jq
   '.tree | length, .truncated, .total_count'`) et inscrite en §17 ; la
   borne de 5 pages est ajustée si elle couvre moins de 2 000 entrées.
6. Arbre tronqué (faux GitHub des tests, `truncated: true`) : les cinq
   fichiers de la racine sont lus comme avant, et la fiche montre
   l'avertissement.
7. Graphe au clavier : Tab parcourt les nœuds par rang ; la vue Tableau
   annonce « 7 relations » dans sa légende.

**Deliberately untouched**, so reviewers do not go looking:

- `crates/domain/src/deploy.rs`, `objects.rs` — les facettes sont lues
  telles quelles ; leur rattachement ne change pas.
- Les droits de l'opérateur et du portail — aucun verbe, aucune
  ressource de plus.
- `SelfServicePage.vue` et les offres — un dépôt créé par le
  self-service n'écrit pas de relation.

---

## 7. Security

**Rating:** medium — une entrée hostile de plus (l'arbre d'un dépôt,
chemins choisis par son auteur), un analyseur nouveau (`package.json`),
et des données d'une équipe affichées sur la fiche d'une autre.

### 7.1 Threat model

```mermaid
flowchart LR
    A["auteur d'un dépôt (non fiable)"] -- "catalog-info.yaml, arbre, fichiers" --> O["opérateur"]
    O -- "status bornés" --> K["apiserver (RBAC par team)"]
    K -- "jeton de la personne" --> P["portail"]
    P -- "JSON" --> U["navigateur : résolution, SVG"]
    T2["autre team (non fiable)"] -- "dependsOn qui vise ce projet" --> O
```

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Divulgation : une relation révèle qu'un projet illisible existe, son titre ou son état | résolution | le statut ne garde que la référence écrite (§5.1) ; la résolution se fait dans le navigateur contre la liste rendue avec le jeton de la personne ; « non résolue » est le même texte pour absent et illisible ; test `unresolved_is_the_same_for_absent_and_unreadable` (vitest) | le nom écrit par l'autre équipe est visible : c'est son texte, pas une lecture (accepté, exploitant) |
| T2 | Usurpation : une team s'inscrit dans « Utilisé par » d'un projet qui n'est pas le sien | `usedBy` | la ligne dit le projet qui déclare, lien vers sa fiche ; elle n'apparaît qu'à qui lit ce projet ; aucun droit n'en découle ; test `used_by_only_lists_readable_declarers` | une team peut se dire utilisatrice de n'importe quoi (accepté : c'est une déclaration, pas une autorisation) |
| T3 | Falsification : un chemin d'arbre hostile (`../`, `%2e`, 10 000 caractères, octets de contrôle) | `tree` → `repo_file` | chaque chemin passe par `RepoPath::parse` (≤ 200 octets, ni `..`, ni `%`, ni schéma [R8]) ; dernier segment comparé à six noms exacts ; test `hostile_tree_paths_are_dropped` | aucun |
| T4 | Déni de service : un arbre énorme (monorepo, `node_modules` commité) | `tree` | GitHub : un appel, `truncated` [R12] ; Forgejo et GitLab : 5 pages au plus ; 16 fichiers de 64 Kio au plus ; profondeur 3 ; cache par commit ; test `tree_pages_are_bounded` | une passe peut coûter 5 appels de plus par dépôt dont la tête a bougé (§10.3) |
| T5 | Déni de service : `package.json` hostile (imbrication, chaînes géantes) | `package_json` | 64 Kio avant analyse ; deux clés lues, bornées à 64 caractères ; cible de fuzz `package_json` ; test `hostile_package_json_is_a_bounded_error` | aucun |
| T6 | Déni de service : un descripteur qui déclare des milliers de relations | `descriptor` | 64 Kio et 16 documents déjà [R2] ; 32 relations gardées ; CRD `maxItems: 32` ; cible de fuzz `descriptor` étendue | aucun |
| T7 | Injection : nom de relation, chemin ou nom de nœud hostile dans le DOM ou le SVG | `GraphPage.vue`, fiche | rendus en texte par Vue (`{{ }}`), jamais `v-html` ni `innerHTML` ; aucun `href` construit depuis une référence non résolue ; test `hostile_names_are_text_in_the_graph` | aucun |
| T8 | Épuisement de quota de forge | `tree` | gestion de quota existante (`quota()`, `http.rs:90-101`, attente jusqu'à `Retry-After` [R11]) ; un arbre en échec ramène à la racine seule, sans réessai dans la passe | le quota GitHub d'une installation est partagé avec les statuts (accepté, à mesurer §10.3) |

### 7.2 Authentication and authorisation

Inchangées. L'opérateur lit les dépôts avec ses jetons de lecture
existants ; le nouvel appel `tree` est une lecture du même dépôt, au même
commit. Le portail lit avec le jeton de la personne
(`KubeClient::for_viewer`, `routes/projects.rs:644-649` [R9]).

### 7.3 Input handling and injection

Entrées hostiles nouvelles : les trois listes de références du
descripteur, les chemins de l'arbre, le contenu de `package.json`.
Chacune est bornée avant d'être gardée (§6.1, T3, T5, T6). Aucune URL
n'est construite depuis une référence : pas de SSRF, les hôtes de forge
restent ceux de la configuration.

### 7.4 Secrets and cryptography

Aucun secret nouveau ; les jetons de forge et leur portée ne changent pas.

### 7.5 Abuse and resource exhaustion

Voir T4, T5, T6 et T8. Côté navigateur, le graphe est borné par la liste
(`MAX_READS` = 200 lectures [R9]) : au pire quelques centaines de nœuds,
rangés en une passe linéaire en arêtes.

### 7.6 Existing defences that still hold

RBAC par team, copie publique, `shared_with` borné, CSP du portail,
`safeHref`, `RepoPath::parse`, bornes du descripteur, cache par commit.

---

## 8. Supply chain

Aucune dépendance nouvelle, le tracé étant maison (décision 4) :
`serde_json` (déjà dans `Cargo.lock`) lit `package.json`, et le SVG est
écrit à la main. `task audit` est inchangé. Les alternatives du §12
(elkjs, cytoscape) seraient à passer à `pnpm audit` et à la politique de
licences avant d'être retenues.

---

## 9. Data and privacy

Aucune donnée personnelle : des noms de composants, d'API et de chemins
de fichiers écrits par les équipes dans leurs dépôts, gardés dans le
statut du `Component` (etcd) tant que le `Component` existe, lus par qui
lit ce `Component`. Rien n'est journalisé hors du compteur de la passe.

---

## 10. Operability

### 10.1 Observability

Le journal de passe garde `forge_calls` (`adapters-inbound/src/lib.rs:158-161`)
et compte les pages d'arbre. La RFC 0008 nommait une métrique
`catalog_forge_requests_total` [R7] que le code n'expose pas aujourd'hui ;
cette RFC ne l'ajoute pas, mais la signale.

### 10.2 Failure modes

| Failure | Detected by | Behaviour (fail open / closed) | Recovery |
| --- | --- | --- | --- |
| arbre en échec, tronqué ou trop long | avertissement du statut | racine seule, comme avant (la détection se replie, rien ne s'ouvre) | passe suivante |
| quota de forge épuisé | `quota()` existant | dernier état gardé, attente [R11] | `Retry-After` |
| relation mal formée | avertissement du statut | écartée | l'équipe corrige son descripteur |
| liste des projets tronquée | bandeau existant | le graphe dit qu'il est partiel | — |

### 10.3 Performance and capacity

Aujourd'hui, quand la tête d'un dépôt bouge : 5 lectures de racine
(`read_files`, `components.rs:1201-1230` [R11]). Avec cette RFC : 1 à 5
pages d'arbre et au plus 16 fichiers, soit 21 appels au pire, seulement
quand la tête bouge (cache par commit). Pour 20 dépôts dont toutes les
têtes bougeraient à chaque passe de 15 minutes [R7], cela fait au plus
420 appels de détection par passe, contre 100 ; le cas réel est bien
plus bas, une tête bougeant quelques fois par jour. L'observation 4 du
§6.P mesure le coût réel sur ce dépôt.

La réponse de `/api/v1/components` gagne au plus 32 relations, 16 API
et 32 facettes par projet, des chaînes de 63 caractères au plus.

---

## 11. Other concerns

- **Accessibility** : la vue Tableau est la représentation complète des
  relations (`<caption>`, `th scope`), atteignable par la bascule ; le
  SVG a `role="img"` et un titre qui résume les comptes, ses nœuds sont
  des liens nommés atteignables au clavier par rang ; la couleur d'état
  garde son motif et son mot (Three Channel) ; « non résolue » est écrit,
  pas seulement grisé.
- **Internationalisation** : le portail n'a que le français.
- **Compliance** : aucun contrôle touché.
- **Licensing** : inchangé sans dépendance (§8).
- **Documentation** : « Décrire son projet » du User Guide gagne les trois
  champs, la forme des références et le sens de `namespace` ; la page des
  technologies dit la profondeur et les dossiers exclus.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Ne rien faire | les motivations 1 à 4 restent ; « Utilise » et « Utilisé par » restent vides pour toujours |
| L'opérateur résout les références et écrit la cible | il faudrait lire les `Component` des autres teams avec les droits de l'opérateur, puis écrire dans le statut d'une team l'état d'une autre : T1 sans remède |
| Une route `GET /api/v1/graph` calculée côté serveur | même liste, même jeton : rien de plus sûr, une route et un contrat de plus ; le tableau et la fiche ont de toute façon besoin des relations dans la liste |
| Tracé par elkjs ou cytoscape | une dépendance de plusieurs centaines de Kio à auditer pour quelques dizaines de nœuds (décision 4) |
| mermaid dans le navigateur | construit son rendu depuis une chaîne : chaque nom hostile devient un problème d'échappement (T7) |
| Deviner des chemins (`*/Containerfile` à profondeur fixe) au lieu de lister l'arbre | un appel par chemin deviné, des dizaines par dépôt, et toujours incomplet |
| Garder la racine seule et ajouter `package.json` | ne règle pas les monorepos (motivation 4) |

---

## 13. Rollout and compatibility

- **Default behaviour** : à la mise à jour, l'opérateur lit les relations
  et l'arbre à la prochaine tête qui bouge ; un projet sans déclaration
  ne change pas d'apparence hors de ses technologies.
- **Migration** : CRD avec deux champs ajoutés, optionnels ; un statut
  écrit avant reste valide (`path` absent = racine).
- **Operator prerequisites** : aucun droit de plus ; les jetons de forge
  lisent déjà le contenu des dépôts.
- **Rollback** : revenir au chart précédent ; les champs en trop d'un
  statut écrit par la nouvelle version sont ignorés par l'ancienne
  (pas de `deny_unknown_fields` côté statut).
- **Feature flag** : aucun ; la phase 3 (arbre) peut être retirée seule.

---

## 14. Test plan

- **Unit** (`domain`) : `entity_ref` (défauts de kind et de team,
  `default`, bornes, alphabet) ; 32 relations au plus ; `package_json`
  (deux clés, `packageManager` sans version, JSON invalide) ; filtre de
  l'arbre (profondeur, dossiers exclus, noms exacts, ordre, 16 au plus).
- **Integration** (`application`, faux Forgejo, GitHub, GitLab) : pages
  d'arbre bornées, arbre tronqué → racine, quota → attente, cache par
  commit (aucun appel sans tête nouvelle) ; `portal-http` : les trois
  champs de `ProjectSummary`, et rien d'un projet non listé.
- **UI** (vitest) : `resolve` et `usedBy` ; `layout` (rangs, cycle
  `a → b → a` rangé sans boucle infinie) ; la fiche et le graphe aux états
  nominal, vide, erreur, non résolu.
- **Fuzz** : `descriptor` étendu aux relations ; `package_json` nouveau ;
  filtre de chemins d'arbre.
- **Security** : un test négatif par ligne du §7.1, nommés dans la
  colonne Mitigation.
- **Proof** : §6.P.
- **Existing suites** : contrat OpenAPI (`openapi_contract.rs`,
  `openapi_drift.rs`) ; `the_real_mise_files_parse` et les tests de
  `RootFile`, renommés sans changer leurs attentes pour la racine.

---

## 15. Decisions and open questions

### Resolved

1. **Découpage** : relations, graphe et détection ici ; déploiements et
   révisions dans la RFC 0015 — proposé dans `docs/reprise.md`, repris
   tel quel.
2. **L'opérateur garde les références, le portail résout** (§5.1) : c'est
   ce qui rend T1 tenable sans droit nouveau.
3. **Le `namespace` Backstage est la team** ; `default` et absent valent
   la team qui déclare.

4. **Tracé du graphe : maison** (rangs par plus long chemin, une passe
   de barycentre, SVG), sans dépendance ; la vue Tableau porte les grands
   graphes. Maquette : [0014-graphe.html](assets/0014-graphe.html).
5. **`package.json` dans cette RFC, deux clés seulement** (`engines.node`,
   `packageManager`).
6. **Bornes de la détection : profondeur 3, 16 fichiers, 5 pages
   d'arbre**, revues avec l'observation 5 du §6.P.
7. **« Graphe » apparaît aussi sans tableau de bord** : il ne lit que le
   catalogue.

L'exploitant a retenu les quatre recommandations le 2026-11-30.

### Still open

Aucune.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | Relations : lecture du descripteur, `status.relations`, CRD, fuzz ; `ProjectSummary.relations`, `apis`, `facets` ; `relations.ts` et les emplacements « Utilise » et « Utilisé par » de la fiche, avec les tests de T1, T2, T6, T7 |
| 2 | La page Graphe : `layout.ts`, `GraphPage.vue`, vue Tableau, entrée de la baie |
| 3 | Détection en profondeur : `Forge::tree` sur les trois forges, filtre, `Technology.path`, `package.json` et sa cible de fuzz, avec les tests de T3, T4, T5, T8 ; mesure du §6.P.5 |

Chaque phase laisse les tests verts ; chaque contrôle arrive dans la phase
de la surface qu'il protège.

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | Backstage, « Entity references » et « Descriptor format » (Component : `dependsOn`, `providesApis`, `consumesApis`, kinds et namespace par défaut ; Resource) — https://backstage.io/docs/features/software-catalog/references , https://backstage.io/docs/features/software-catalog/descriptor-format | lus le 2026-11-30, documentation v1.57.0 | §1, §4.2 |
| R2 | `crates/domain/src/descriptor.rs:13-22` (bornes), `:138-144` (`Spec`), `:181-199` (un seul Component, autres kinds comptés) | weebo-portail `007d62d` | §2, §3, T6 |
| R3 | `docs/rfc/0013-agencement.md` question 6 ; `ui/src/components/ProjectCard.vue` (colonne « Objets liés ») | weebo-portail `007d62d` | §1, §2 |
| R4 | `crates/domain/src/deploy.rs:30-78` (`argocd_facets`) ; `crates/domain/src/objects.rs:100-104` (`object_facets`) ; `catalog-api/src/lib.rs:368` (`LABEL_COMPONENT`) | weebo-portail `007d62d` | §1, §4.2 |
| R5 | `docs/reprise.md`, « RFC 0014, à écrire » (demandes de l'exploitant du 2026-11-30) | weebo-portail `007d62d` | §2, §15 |
| R6 | `crates/domain/src/technologies.rs:17` (`MAX_FILE`), `:30-58` (`RootFile`) | weebo-portail `007d62d` | §2, §4.3 |
| R7 | `docs/rfc/0008-catalogue-etendu-sante.md:160-161`, `:659-661`, `:954`, `:965-970`, `:1012` | weebo-portail `007d62d` | §3, §10 |
| R8 | `crates/domain/src/interfaces.rs:31`, `:69-100` (`RepoPath::parse`), `:167-192` (`api`) ; `catalog-api/src/lib.rs:260-287` (`MAX_INTERFACES`, `Interface`) | weebo-portail `007d62d` | §4.2, §4.4, T3 |
| R9 | `crates/portal-http/src/routes/projects.rs:35-40` (`MAX_SHARED`, `MAX_READS`), `:644-649` (`for_viewer`), `:691-790` (`list_components`) | weebo-portail `007d62d` | §4.4, §7 |
| R10 | `crates/catalog-api/src/lib.rs:215-257` (`ComponentStatus` et ses bornes), `:300-352` (`Technology`, `TechSource`) | weebo-portail `007d62d` | §6.1 |
| R11 | `crates/application/src/components.rs:218-236` (`Forge`), `:282-284` (cache par commit), `:355` (`forge_calls`), `:1201-1250` (`read_files`, `failure`) ; `crates/adapters-outbound/src/http.rs:16`, `:90-101` (`quota`) | weebo-portail `007d62d` | §6.2, §10, T8 |
| R12 | GitHub REST, « Get a tree » : `recursive`, « The limit for the tree array is 100,000 entries with a maximum size of 7 MB » — https://docs.github.com/en/rest/git/trees?apiVersion=2022-11-28 | lu le 2026-11-30 | §6.2, T4 |
| R13 | Forgejo `routers/api/v1/repo/tree.go` (paramètres `recursive`, `page`, `per_page`) et `services/repository/files/tree.go` (`Truncated`, `TotalCount`, plafond `DefaultGitTreesPerPage`) — https://codeberg.org/forgejo/forgejo/raw/tag/v16.0.7/ | tag v16.0.7, lu le 2026-11-30 ; valeur du plafond non confirmée | §6.2, §6.P.5 |
| R14 | GitLab, « List repository tree » : `recursive`, `per_page` (défaut 20), `pagination=keyset`, `page_token` — https://docs.gitlab.com/api/repositories/ | lu le 2026-11-30 | §6.2 |
