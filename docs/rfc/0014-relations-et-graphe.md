# RFC 0014 — Relations entre composants, graphe et détection en profondeur

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Accepted (2026-11-30 ; rouverte par la revue finale puis réacceptée le même jour, décisions 8 et 9) |
| Short       | Relations et graphe                                           |
| Settles     | Qui utilise qui et par quelle interface, comment le voir d'un coup d'œil, et où l'opérateur cherche les technologies d'un dépôt |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5                                               |
| Created     | 2026-11-30                                                    |
| Supersedes  | —                                                             |
| Revised by  | RFC 0015 pour la page Graphe (§4.2 « Graphe », §5.3)            |
| Touches     | `crates/domain` (`descriptor`, `technologies`, arbre), `crates/catalog-api` (CRD `Component`), `crates/application` (`Forge`, passe des composants), `crates/adapters-outbound` (trois forges), `crates/portal-http` (`ProjectSummary`), `deploy/charts/weebo-portail/crds`, `ui` (route, baie, fiche, graphe, fixtures), `fuzz`, docs (ce dépôt et le User Guide de weebo-si) |
| Risk        | medium                                                        |

> Document de référence (~7 700 mots, tableaux et code compris) : le §1 et le §15
> suffisent pour décider ; le reste sert à construire et à relire.

---

## 1. Summary

Un `catalog-info.yaml` peut dire de quoi un composant dépend
(`spec.dependsOn`) et quelles API il fournit ou consomme
(`spec.providesApis`, `spec.consumesApis`) [R1] ; l'opérateur ne lit
aucun des trois [R2]. Cette RFC les lit, les garde telles qu'écrites dans
le statut du `Component`, et le portail les montre à deux endroits : la
colonne « Objets liés » de la fiche, dont les emplacements « Utilise » et
« Utilisé par » attendent ces données depuis la RFC 0013 [R3], et une page
**Graphe** des projets que la personne lit, doublée d'une vue en tableau.
Les liens que le cluster connaît déjà sans déclaration (un projet et ses
Applications Argo CD, un projet et les briques où il a des objets [R4])
entrent dans le même graphe. Enfin, l'opérateur cherche les technologies
dans l'arbre du dépôt, à une profondeur et un nombre de fichiers bornés,
et lit deux clés de `package.json`.

### Before / after

Exemple **illustratif** (ce dépôt n'a pas encore de `catalog-info.yaml` ;
l'étape 0 du §6.P en écrit un) :

```yaml
# catalog-info.yaml de weebo-si : valide aujourd'hui, ses trois clés ignorées
metadata:
  name: weebo-si
spec:
  type: service
  owner: group:weebo
  dependsOn:
    - component:weebodevimage        # même team
    - resource:forgejo               # une brique de la plateforme
  consumesApis:
    - portal-api                     # fournie par weebo-portail
```

```text
# aujourd'hui
fiche weebodevimage   Objets liés : Team weebo · Liens 1
technologies          5 noms exacts, racine seulement

# avec cette RFC
fiche weebodevimage   Objets liés : Team weebo · Utilise 2 · Utilisé par 2 · Liens 1
graphe                weebo-si ─dépend de→ weebodevimage ─déployé par→ Argo CD
technologies          + ui/package.json (pnpm 10.33.0), + sous-dossiers jusqu'à 3 niveaux
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        D1["catalog-info.yaml"] -->|"Component : titre, liens, kind API"| O1["opérateur"]
        R1["racine : 5 noms exacts"] --> O1
    end
    subgraph W["avec cette RFC"]
        D2["catalog-info.yaml"] -->|"+ dependsOn, consumesApis, providesApis"| O2["opérateur"]
        TR["arbre du dépôt (1 à 20 pages)"] -->|"noms exacts, profondeur ≤ 3, 16 fichiers"| O2
        O2 -->|"status.relations (références brutes)"| P["portail"]
        P -->|"résolues contre ce que la personne lit"| G["fiche et graphe"]
    end
```

Le statut garde la **référence écrite par l'équipe**, jamais sa
résolution : le portail résout avec la liste que la personne lit déjà, ce
qui ne laisse d'un objet qu'elle ne lit pas que le nom tel qu'une équipe
l'a écrit.

---

## 2. Motivation

1. **Une fiche ne dit pas qui utilise le projet.** Les emplacements
   « Utilise » et « Utilisé par » de la colonne « Objets liés » ne
   s'affichent jamais : aucune donnée ne les remplit [R3]. Modifier
   `weebodevimage` sans savoir quels projets en dépendent est le cas de
   la demande « relations entre composants : qui utilise qui » [R5]. Les
   workspaces qui l'utilisent par leur devfile restent hors de cette RFC
   (§3).
2. **Les déclarations des équipes sont perdues.** `Spec` ne lit que
   `type`, `lifecycle`, `owner` et `system` (`descriptor.rs:136-144`
   [R2]) ; un `dependsOn` écrit aujourd'hui est ignoré sans
   avertissement, faute de `deny_unknown_fields`.
3. **Rien ne montre l'ensemble.** Le catalogue est une liste par team
   (RFC 0013) ; voir que trois projets reposent sur la même brique demande
   d'ouvrir chaque fiche [R5].
4. **Les technologies d'un monorepo sont invisibles.** `RootFile` est
   « cinq noms exacts : aucun listing de la racine »
   (`technologies.rs:30-31` [R6]) : le `package.json` de `ui/` de ce dépôt,
   un `Containerfile` de sous-dossier, ne sont jamais lus.

---

## 3. Goals / non-goals

**Goals**

- L'opérateur lit `dependsOn`, `consumesApis` et `providesApis` du
  `Component` et les garde, bornés, dans son statut, sans jamais refuser
  un descripteur pour elles.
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
  d'administration, tableau de bord des déploiements** : RFC 0015, qui
  s'appuiera sur ces relations.
- **Lier un workspace à un projet** : le devfile n'est pas un
  `catalog-info.yaml` ; autre lecture, autre objet, autre RFC.
- **Les entités `System`, `Domain`, `Group`, `User`** : comptées et
  ignorées comme aujourd'hui (`descriptor.rs:198-199`).
- **Valider qu'une référence existe** à la lecture du descripteur :
  l'opérateur ne lit pas les autres teams avec les droits d'une team
  (RFC 0007 §5.4), et un refus aurait l'air d'une absence.
- **Un graphe de toute la plateforme pour l'admin** : le graphe est celui
  de la personne.
- **`Cargo.toml`, `go.mod`, `pom.xml`, `requirements.txt`** : un analyseur
  par écosystème sur des fichiers hostiles est ce que la RFC 0008 a refusé
  [R7] ; `package.json` entre parce que deux clés suffisent (§6.1).
- **Lire un fichier par motif** (`Dockerfile.*`) : les noms restent
  exacts ; seul le dossier change.

---

## 4. User-facing design

### 4.1 Configuration

Aucune clé nouvelle côté portail ni côté chart. Les bornes de la détection
(§6.2) sont des constantes du code, comme `MAX_FILE` aujourd'hui : un
réglage par installation ne protège pas mieux le quota et ouvre une
valeur dangereuse. Côté équipe, rien n'est obligatoire : sans déclaration,
un projet n'a que ses liens connus du cluster, et la fiche n'affiche pas
d'emplacement vide (RFC 0013, question 6).

### 4.2 Behaviour rules

**Références.**

- Forme `[<kind>:][<namespace>/]<name>` [R1]. Alphabet accepté : celui
  de Backstage (`[A-Za-z0-9._-]`, 63 caractères au plus par partie) ;
  comparaison **sans casse** (`DevCli` = `devcli`). Le nom désigne le
  nom de l'objet `Component` **ou** le `metadata.name` de son descripteur,
  gardé dans le statut (décision 8).
- Le `namespace` Backstage est lu comme **la team** ; absent ou
  `default`, c'est la team qui déclare. Il est **ignoré** pour
  `resource:` : une brique n'appartient à aucune team.
- Kind par champ : `consumesApis`, `providesApis` → `api` par défaut [R1] ;
  `dependsOn` → `component` par défaut (Backstage n'en fixe pas [R1]).
- Les relations viennent du descripteur du **premier emplacement**,
  comme les API (`descriptor.rs:71-73` [R2]).

**Résolution** (navigateur, avec la liste que la personne lit) :

| Référence | Mène à | Sinon |
| --- | --- | --- |
| `component:<team>/<nom>` | le projet de cette team portant ce nom | « non résolue » |
| `resource:<nom>` | la brique de ce nom (`GET /api/v1/resources`, pages lues jusqu'à 5) | « non résolue » |
| `api:<team>/<nom>` | le ou les projets de cette team qui fournissent cette API (`providesApis`, ou un document `kind: API` de leur descripteur [R8]) ; plusieurs : tous listés | « non résolue » |

Une API de plateforme (Kubernetes, une brique) n'est fournie par aucun
projet : la déclarer donne une ligne « non résolue », attendue ; le User
Guide le dit.

**Ce qui s'affiche, et où.**

| Relation | Arête du graphe | Vue Tableau | Fiche, « Utilise » | Fiche de la cible, « Utilisé par » |
| --- | --- | --- | --- | --- |
| `dependsOn` | dépend de | dépend de | `<nom>` · projet (ou brique) · dépend de | `<team>/<nom>` · projet · dépend de |
| `consumesApis` | consomme | consomme l'API `<api>` | `<nom>` · projet · consomme l'API `<api>` | `<team>/<nom>` · projet · consomme l'API `<api>` |
| `providesApis` | — | — | — (ses API sont dans la section Interfaces) | — |
| facette Argo CD | déployé par (pointillé) | déployé par | Argo CD · brique · déployé par | — |
| facette d'objet | a des objets dans (pointillé) | a des objets dans | `<source>` · brique · a des objets dans | — |

- **Utilisé par** se calcule à l'envers sur la même liste : un projet y
  figure si la personne le lit et qu'il déclare la cible, directement ou
  en consommant une API qu'elle fournit. Il est nommé `team/nom` (alphabet
  borné), jamais par son titre libre (T2).
- **Non résolue** : la référence telle qu'écrite, le mot « non
  résolue », et une aide fixe, identique dans tous les cas : « vérifiez
  le nom, ou demandez à l'autre team de partager le projet ». Ni lien, ni
  cause (T1).
- **Facettes** : une facette mène à la brique dont le `name` est la source
  (`argocd`, `angos`…), si elle est lisible ; sinon à un nœud au nom de la
  source. Ce nommage des briques n'est pas vérifié (§6.P.8).

**Graphe.**

- Nœuds : les projets qui ont au moins une relation ou une facette, les
  briques et sources qu'ils touchent. Les projets sans relation ne sont
  pas dessinés ; l'en-tête les compte (« 12 projets sans relation »).
- Un nœud dit son état en mot, motif et couleur, comme les lignes du
  catalogue ; un projet d'une autre team s'écrit `team/nom`.
- Filtre Team : garde les nœuds de la team **et leurs voisins directs**,
  pour que les liens entre teams restent visibles.
- Plus de 150 nœuds : le tracé n'est pas dessiné, la vue Tableau s'ouvre
  avec une phrase qui le dit et invite à filtrer par team.
- La vue et le filtre sont dans l'adresse : `#/graphe?vue=tableau&team=weebo`.
- Liste des projets tronquée : le bandeau existant
  (`messages.projects.truncated`) et « Graphe partiel ».

**Détection.**

- Un fichier n'est lu que si son **dernier segment** est l'un des six noms
  exacts, à trois dossiers de la racine au plus, et qu'aucun de ses
  dossiers n'est exclu : `node_modules`, `vendor`, `target`, `dist`,
  `build`, `examples`, `example`, `test`, `tests`, `testdata`,
  `fixtures`, `docs`, et tout dossier commençant par un point.
- Les seize plus proches de la racine (puis par ordre alphabétique) sont
  lus ; la racine passe toujours en premier.
- `mise.toml` et `mise.lock` s'apparient **dans un même dossier** (un
  outil du `mise.toml` disparaît derrière le `mise.lock` du même dossier,
  comme aujourd'hui à la racine).
- Arbre trop grand pour être lu en entier : les six noms à la racine
  seulement, et un avertissement. Forge en panne ou hors quota : rien ne
  change, le dernier état est gardé (§10.2).

### 4.3 Validation

Le descripteur n'est jamais refusé pour une relation : la référence est
écartée et dite. Chaque avertissement est une condition du statut,
affichée avec les avertissements existants dans la section
« Avertissements » de la fiche, et gardée d'une passe à l'autre quand la
forge est sautée.

| Condition | Comportement | Texte affiché (raison) |
| --- | --- | --- |
| clé présente mais pas une liste (`null`, scalaire, objet) | clé ignorée | « dependsOn n'est pas une liste : ignoré. » (`RelationInvalid`) |
| élément hors forme, kind inconnu, partie trop longue | élément écarté | « dependsOn[2] « Component:Foo! » n'est pas une référence valide : écartée. » (`RelationInvalid`) |
| plus de 32 relations | 32 premières gardées | « 40 relations déclarées, 32 gardées. » (`RelationsTruncated`) |
| arbre trop grand (pages, octets) | racine seule | « Arbre du dépôt trop grand : seuls les fichiers de la racine sont lus. » (`TreeTruncated`) |
| plus de 16 fichiers candidats | 16 plus proches gardés | « 19 fichiers candidats, 16 lus (les plus proches de la racine). » (`TechFilesTruncated`) |
| `package.json` illisible (JSON invalide, plus de 64 Kio) | ignoré | texte des fichiers illisibles existant (`FileUnreadable`) [R6] |

### 4.4 API surface

Aucune route nouvelle. Deux réponses s'étendent :

| Method | Path | Auth | Who may call | Limit |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/components` (par projet : `relations`, `apis` ; `facets` en phase 2) | session | inchangé | inchangée (`MAX_READS` = 200 lectures [R9]) |
| GET | `/api/v1/components/{ns}/{name}` (par technologie : `path`) | session | inchangé | inchangée |

- `relations` : au plus 32 `{ type, kind, team?, name }` ; `type` et
  `kind` sont des énumérations.
- `apis` : les noms des documents `kind: API` du projet (au plus 16,
  `MAX_INTERFACES` [R8]) ; les `providesApis` sont déjà dans `relations`.
- `facets` : `{ source, name }` des facettes (au plus 32, `MAX_FACETS`).
- Les trois viennent du statut **filtré** par `Ready`, comme `title`
  (`projects.rs:449` [R9]) : un projet non prêt n'en a pas.
- Champs vides non sérialisés (`skip_serializing_if`). Handler
  `list_components` (`routes/projects.rs:702`) ; spec utoipa, client HeyApi
  et fixtures UI régénérés.

### 4.5 Mocks

Maquette HTML sur les jetons de `batlehub-design` :
[graphe, vue Tableau, colonne « Objets liés », états vide et
erreur](assets/0014-graphe.html). Les wireframes ci-dessous utilisent les
mêmes données (5 projets, 3 briques, 7 relations dont 1 non résolue).

**Graphe — nominal**

```text
VUE              │ GRAPHE   5 projets · 3 briques · 7 relations · 1 non résolue
 Mon périmètre   │ [GRAPHE|TABLEAU]  Team [Toutes ▾]
 Ce qui bloque 8 │  QUI DÉPEND         UTILISÉ            BRIQUES
 Graphe          │  weebo-si ─dépend de→ weebodevimage ┄déployé par┄▶ Argo CD
CATALOGUE        │  dev-cli  ─dépend de→      ┆        ┄a des objets dans┄▶ forgejo
 Projets       5 │  mobile/app-mobile ─consomme→ weebo-portail ┄a des objets dans┄▶ angos
                 │  NON RÉSOLUES · 1
                 │  mobile/app-mobile → mobile/app-mobile-api · consomme l'API · non résolue
                 │    vérifiez le nom, ou demandez à l'autre team de partager le projet
```

Décide : rangs de gauche à droite, déclaré en trait plein et connu du
cluster en pointillé, les références non résolues listées sous le tracé.

**Graphe — vue Tableau**

```text
[Filtrer… de, vers, relation] [TOUS|À TRAITER|SAINS] Tri [État ▾]
7 relations · 1 non résolue · triées par état de la cible
DE                  RELATION                  VERS                     ÉTAT DE LA CIBLE
weebo-si            dépend de                 weebodevimage            ▚ À FAIRE
dev-cli             dépend de                 weebodevimage            ▚ À FAIRE
mobile/app-mobile   consomme l'API portal-api weebo-portail            ▦ À SURVEILLER
mobile/app-mobile   consomme l'API            mobile/app-mobile-api    non résolue
weebodevimage       déployé par               Argo CD                  ▦ À JOUR
weebodevimage       a des objets dans         forgejo                  ▦ À JOUR
weebo-portail       a des objets dans         angos                    ▦ À JOUR
```

Décide : une ligne par relation, avec les outils de liste (`ListTools`),
lisible au lecteur d'écran sans le tracé.

**Graphe — vide, trop grand, erreur**

```text
Aucune relation : aucun projet lisible ne déclare dependsOn, consumesApis
ou providesApis, et aucun n'a d'objet dans une brique.
Voir « Décrire son projet » dans le User Guide.

183 nœuds : trop pour un tracé lisible. Vue Tableau ; filtrez par team
pour revoir le graphe.

▚ Cluster injoignable — Le cluster ne répond pas. Le catalogue n'est pas
lisible pour le moment.                                     [RÉESSAYER]
```

**Fiche de weebodevimage — Objets liés**

```text
OBJETS LIÉS
TEAM WEEBO     Ce que la team weebo a à faire
UTILISE 2      Argo CD        brique · déployé par
               forgejo        brique · a des objets dans
UTILISÉ PAR 2  weebo/weebo-si projet · dépend de
               weebo/dev-cli  projet · dépend de
LIENS 1        Documentation ↗
```

Décide : chaque ligne dit sa nature et sa relation ; « Utilisé par »
nomme `team/nom`.

**Fiche — Technologies, avec le chemin**

```text
TECHNOLOGIE   VERSION   SOURCE
rust          1.93.0    mise.lock
pnpm          10.33.0   ui/package.json
node          >=20      ui/package.json        non jugé (intervalle)
AVERTISSEMENTS
19 fichiers candidats, 16 lus (les plus proches de la racine).
```

Décide : la source devient un chemin quand le fichier n'est pas à la
racine ; un intervalle de versions est listé, pas jugé ; l'avertissement
est dans la section existante, pas sous le tableau.

---

## 5. Architecture

### 5.1 L'opérateur garde des références, le portail résout

```mermaid
sequenceDiagram
    participant F as Forge
    participant O as Opérateur
    participant K as apiserver (status du Component)
    participant P as Portail (jeton de la personne)
    participant U as Navigateur
    O->>F: catalog-info.yaml (inchangé)
    O->>K: status.relations = références écrites, bornées
    U->>P: GET /api/v1/components, /resources
    P->>K: list, avec le jeton de la personne
    K-->>P: seulement ce que la personne lit
    P-->>U: projets + relations brutes + apis ; briques
    U->>U: résout les références contre ces listes
```

**Invariant : parce que la résolution se fait sur les listes déjà rendues
à la personne, et qu'aucune requête n'est faite pour résoudre, une
relation ne peut pas révéler l'existence, l'état ou le titre d'un projet
que l'apiserver ne lui donne pas.** Ce qu'elle laisse voir : le nom tel
qu'écrit dans une référence (T1, décision 9).

### 5.2 La détection lit un arbre, pas des chemins devinés

```mermaid
flowchart TD
    H{"tête changée ?"} -->|non| C["cache (slug, commit) : 0 appel"]
    H -->|oui| T["arbre : GitHub 1 appel, Forgejo ≤ 5 pages, GitLab ≤ 20 pages"]
    T --> Q{"résultat ?"}
    Q -->|"quota, panne, refus"| K["failure() : dernier état gardé, rien en cache"]
    Q -->|"trop grand"| R["6 noms à la racine, mis en cache pour ce commit"]
    Q -->|"listé"| S["filtre (domaine) : noms exacts, profondeur ≤ 3, exclus"]
    S --> N["16 plus proches, chemins mis en cache"]
    N --> P["tech_file : RepoPath, 64 Kio chacun"]
```

Ce diagramme montre qu'une panne de forge ne change rien à ce qui est
affiché, qu'un arbre trop grand ramène au comportement d'aujourd'hui, et
que tout chemin passe par `RepoPath::parse` (`interfaces.rs:69-100` [R8])
avant d'être lu.

### 5.3 Le graphe est dessiné dans le navigateur

Le portail ne calcule pas de mise en page. Le navigateur retire les
boucles sur soi, casse les cycles par un parcours en profondeur itératif
(les arêtes retour sont dessinées à l'envers, en pointillé), range les
nœuds par l'algorithme de Kahn (12 rangs au plus, le reste dans le
dernier), ordonne chaque rang par barycentre en une passe, et dessine en
SVG. Le tout est linéaire en nœuds et arêtes, sans récursion.

---

## 6. Detailed design

### 6.1 `domain` et `catalog-api`

- `descriptor.rs` : `Spec` gagne `depends_on`, `consumes_apis`,
  `provides_apis` en `Option<serde_json::Value>`, pour qu'aucune forme
  ne rende le Component invalide (`descriptor.rs:212` refuse aujourd'hui
  toute clé connue mal typée). `entity_ref(raw, default_kind)` rend
  `EntityRef { kind, team, name }` ou une erreur dite ; au plus
  `MAX_RELATIONS = 32` ; les erreurs vont dans `Parsed.relation_errors`,
  sur le modèle de `api_errors` (`descriptor.rs:76`).
- `catalog-api` : `Descriptor` gagne `name` (le `metadata.name`, 63
  caractères, alphabet Backstage), aujourd'hui lu seulement pour le titre
  (`descriptor.rs:213-217`) ; `ProjectSummary` le rend, et la résolution
  compare une référence à ce nom comme au nom de l'objet (décision 8).
- `catalog-api` : `ComponentStatus.relations: Vec<Relation>`
  (`length(max = 32)`) ; `Relation { type_: RelationType, kind:
  RelationKind, team: Option<String>, name: String }`, chaînes bornées à
  63 caractères par `schemars` et motif `[A-Za-z0-9._-]`, pour que
  l'apiserver refuse même une valeur que l'opérateur laisserait passer.
- **Énumérations tolérantes** : `RelationType`, `RelationKind` et
  `TechSource` gagnent `#[serde(other)] Unknown` **dès la phase 1**. Un
  lecteur ne casse plus sur une valeur qu'il ne connaît pas (aujourd'hui,
  une valeur inconnue fait échouer toute la liste typée
  `Api<Component>`).
- `technologies.rs`, phase 3 :
  - `RootFile` devient `TechFile` (six noms, dont `PackageJson`) ;
    `TechSource` gagne `PackageJson` ; `Technology` gagne
    `path: Option<String>` (`length(max = 200)`, la borne de `RepoPath`),
    absent pour la racine.
  - `Files` devient une liste de `(RepoPath, TechFile, entrées)` au lieu
    d'un emplacement par sorte (`technologies.rs:257-281` écrase
    aujourd'hui un fichier par le suivant) ; l'appariement
    `mise.toml`/`mise.lock` se fait par dossier.
  - `collect` place d'abord les entrées de l'annotation
    `endoflife.date/products`, puis la racine, puis l'ordre de l'arbre,
    et seulement ensuite coupe à `MAX_TECHNOLOGIES` = 64 : l'annotation
    n'est jamais coupée.
  - `label()` des contrôles nomme le chemin (`runtime-pinned` :
    « rust latest (crates/x/Containerfile) »).
  - `package_json(bytes)` : 64 Kio ; `packageManager`
    (`pnpm@10.33.0+sha512.…` → `pnpm`, `10.33.0` : le suffixe `+…` est
    retiré avant la borne de 64 caractères) ; `engines.node` : une version
    exacte est jugée, un intervalle (`>=20`, `18 || 20`) est listé sans
    produit, donc non jugé. `FileError` gagne `Json`.
  - `tree.rs` (nouveau, pur) : `filter(entries) -> Selection` applique
    les règles du §4.2 aux entrées d'arbre, `mode` 100644 ou 100755
    seulement (un lien symbolique est un blob de mode 120000 : écarté).

### 6.2 `application` et `adapters-outbound`

- `Forge` : `root_file(slug, rev, RootFile)` devient
  `tech_file(slug, rev, &RepoPath)`, toujours plafonné à `MAX_FILE`
  (64 Kio), pour l'arbre comme pour le repli à la racine ; `repo_file`
  (1 Mio, pour les définitions d'API) ne change pas. Nouveau
  `tree(slug, rev) -> Result<TreeRead, ForgeFailure>`, `TreeRead =
  Listed(Vec<TreeEntry>) | TooLarge`. Le commentaire du trait
  (`components.rs:218-219`, « three `GET`s ») est réécrit pour décrire
  les méthodes au lieu de les compter.
- Par forge (`rev` vérifié par `branch_ok`, URL construite par
  `ReadHttp::url`, jamais reprise d'une réponse) :
  - **GitHub** : `GET /repos/{o}/{r}/git/trees/{sha}?recursive=1`, un
    appel [R12] ; corps plafonné à `MAX_TREE` = 8 Mio (§18 ; environ 30 000
    entrées), seuls `path`, `type` et `mode` désérialisés ;
    `truncated: true` ou corps trop grand → `TooLarge`.
  - **Forgejo** : `GET /repos/{o}/{r}/git/trees/{sha}?recursive=true&per_page=1000&page=N`
    (1 000 est le défaut et le plafond de `DefaultGitTreesPerPage` [R13]),
    5 pages au plus, soit 5 000 entrées ; fin quand une page est vide ou
    que `page × 1000 ≥ total_count`. Le champ `truncated` de Forgejo veut
    dire « il reste des pages » [R13] : il n'est pas lu comme une
    troncature. Au-delà de 5 pages → `TooLarge`.
  - **GitLab** : `GET /projects/:id/repository/tree?recursive=true&ref=…&per_page=100&pagination=keyset`
    [R14], 20 pages au plus, soit 2 000 entrées (dossiers compris ; ce
    dépôt en compte 489 [R15]) ; la page suivante est reconstruite avec
    le seul `page_token` de l'en-tête `Link` (≤ 256 caractères,
    `[A-Za-z0-9_=-]`), jamais en suivant son URL. Au-delà → `TooLarge`.
  - Les URL d'arbre rejoignent `pinned()` (`http.rs:26`) : un SHA dans le
    chemin, inutile d'y garder un ETag.
- `read_files` (`components.rs:1201-1230`) :
  - `tree` en `ForgeFailure` (quota, panne, refus) → `failure()` et
    `None`, comme aujourd'hui : dernier état gardé, rien en cache, nouvel
    essai à la passe suivante ;
  - `TooLarge` → six noms à la racine, résultat mis en cache pour ce
    commit, condition `TreeTruncated` ;
  - `Listed` → `tree::filter`, liste des chemins mise en cache par
    `(slug, commit)` à part des fichiers ;
  - lecture d'un fichier : `404` → absent ; quota ou panne → `failure()`
    et `None` ; autre erreur → ce fichier illisible (`FileUnreadable`),
    les autres gardés.
- Le compteur `forge_calls` (`components.rs:355`) compte chaque page.
- Les conditions `RelationInvalid`, `RelationsTruncated`,
  `TreeTruncated`, `TechFilesTruncated` rejoignent le filtre qui garde
  `FILE_UNREADABLE` quand une forge est sautée (`components.rs:1116-1121`),
  pour qu'un avertissement ne clignote pas.

### 6.3 `portal-http`

- `ProjectSummary` gagne `relations` et `apis` (phase 1), `facets`
  (phase 2), tous lus du statut filtré par `Ready` ; aucune lecture de
  plus. `ProjectTechnology` gagne `path` ; `source` reste la sorte de
  fichier (l'UI compare `source` à `"mise.lock"`, `ui/src/projects.ts:40`).
- Au démarrage, l'opérateur vérifie que le CRD installé connaît
  `status.relations` et le journalise sinon (§10.2). Il lit pour cela son
  propre CRD, `get` par son nom seulement (décision 10).

### 6.4 `ui`

- `relations.ts` (nouveau, pur) : `resolve(projects, bricks)` → arêtes ;
  `usedBy(project, edges)`. Les `href` ne viennent que d'un
  `ProjectSummary` ou d'une brique résolus, jamais d'un `Relation.name`.
- `layout.ts` (nouveau, pur) : §5.3.
- `ProjectCard.vue` : « Utilise » et « Utilisé par », depuis la liste de
  la session (`bayProjects`) et les briques ; colonne Technologies :
  `path ?? source`. `messages.tech.none` cite les six noms et la
  profondeur.
- `GraphPage.vue` (nouveau) : `#/graphe` (`route.ts`, `App.vue`),
  bascule Graphe / Tableau ; le SVG a `role="group"` et un titre, ses
  nœuds sont des `<a>` nommés ; la vue Tableau réutilise `ListTools`.
- `SheetBay.vue` : « Graphe » dans le groupe « Vue », qui sort de son
  `v-if="dashboard"` (`SheetBay.vue:62`) pour cette seule entrée.
- `messages.ts` : une clé `graph` avec le vocabulaire du §4.2.

### 6.P Proof against a real client

Client : Google Chrome 158.0.8127.88 sur `task ui:stub`, puis sur
`portal.weebo.poc` avec l'opérateur réel contre `git.weebo.poc` (Forgejo
16.0.7), GitHub et une instance GitLab ; lecteur d'écran Orca. Suites :
`crates/domain` (descripteur, `package.json`, filtre d'arbre),
`crates/application` (faux Forgejo, GitHub, GitLab), tests enregistrés de
`adapters-outbound`, vitest.

0. Préalable : écrire et déclarer le `catalog-info.yaml` de `weebo-si`
   (exemple du §1) et celui de ce dépôt.
1. Après une passe, `kubectl get component -n team-weebo weebo-si -o
   jsonpath='{.status.relations}'` rend les trois références ; la fiche de
   `weebodevimage` montre « Utilisé par : weebo/weebo-si ».
2. **Refus** : `max`, membre de `mobile` seulement, ouvre le graphe. Un
   projet de `mobile` déclare `component:weebo/weebodevimage` (non
   partagé) : la ligne dit « weebo/weebodevimage · non résolue » ; la
   réponse de `GET /api/v1/components` capturée dans l'onglet réseau ne
   contient de ce projet ni titre, ni état, ni objet lu, seulement la
   référence écrite par `mobile`.
3. `component:weebo/n-existe-pas` produit exactement le même DOM que
   l'observation 2, et aucune requête réseau de plus.
4. Détection sur ce dépôt : la fiche liste `pnpm 10.33.0`, source
   `ui/package.json` ; aucun chemin sous `ui/node_modules` ni
   `crates/domain/tests/fixtures` ; le journal de la passe montre
   `forge_calls` augmenté d'une page d'arbre et des fichiers lus, pas plus.
5. Mesure par forge : nombre d'entrées et taille de l'arbre de ce dépôt et
   du plus gros dépôt de chaque forge ; les bornes du §6.2 sont gardées si
   aucun dépôt réel ne tombe en `TooLarge`, sinon §18 les corrige.
6. Arbre trop grand (faux GitHub, `truncated: true`) : les six noms de la
   racine sont lus, l'avertissement s'affiche. Quota (fausse forge, `429`) :
   aucun appel de plus dans la passe, technologies inchangées.
7. Graphe au clavier et à Orca : Tab parcourt les nœuds par rang, chacun
   annoncé « weebodevimage, projet, à faire, lien » ; la vue Tableau
   annonce sa légende.
8. Facettes : sur le cluster, les briques s'appellent-elles `argocd`,
   `angos` ? Le relevé dit combien de facettes mènent à une brique et
   combien à un nœud de source.

**Deliberately untouched**, so reviewers do not go looking:

- `crates/domain/src/deploy.rs`, `objects.rs` — le rattachement des
  facettes ne change pas.
- Les droits du portail — aucun verbe, aucune ressource de plus ; ceux
  de l'opérateur gagnent seulement le `get` de son CRD (§6.3).
- `SelfServicePage.vue` et les offres — un dépôt créé par le
  self-service n'écrit pas de relation.

---

## 7. Security

**Rating:** medium — une entrée hostile de plus (l'arbre d'un dépôt,
chemins et pagination choisis par la forge et l'auteur), un analyseur
nouveau (`package.json`), des données d'une équipe affichées sur la fiche
d'une autre, et un calcul de mise en page dans le navigateur sur des
données hostiles.

### 7.1 Threat model

```mermaid
flowchart LR
    A["auteur d'un dépôt (non fiable)"] -- "catalog-info.yaml, arbre, fichiers" --> O["opérateur"]
    FG["forge (réponses, en-têtes Link)"] -- "pages d'arbre" --> O
    O -- "status bornés, schéma CRD" --> K["apiserver (RBAC par team)"]
    K -- "jeton de la personne" --> P["portail"]
    P -- "JSON" --> U["navigateur : résolution, mise en page, SVG"]
    T2["autre team (non fiable)"] -- "dependsOn qui vise ce projet" --> O
```

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Divulgation : une relation révèle qu'un projet illisible existe, son titre ou son état | résolution | le statut ne garde que la référence ; la résolution se fait dans le navigateur, sans requête, contre les listes rendues avec le jeton de la personne ; « non résolue » est le même texte pour absent et illisible ; test `portal-http` `list_has_nothing_of_an_unlisted_project`, vitest `unresolved_makes_no_request` | le nom écrit dans une référence est visible de qui lit le projet qui l'écrit, y compris par la copie d'un projet public, qui garde ses relations (décision 9, accepté par l'exploitant) |
| T2 | Usurpation : une team s'inscrit dans « Utilisé par » d'un projet, avec un texte trompeur | `usedBy` | la ligne nomme `team/nom` (alphabet borné), jamais un titre libre ; elle n'apparaît qu'à qui lit le déclarant ; aucun droit n'en découle ; test `used_by_names_the_declarer_by_team_and_name` | une team peut se dire utilisatrice de n'importe quoi (accepté : déclaration, pas autorisation) |
| T3 | Falsification : chemin d'arbre hostile (`../`, `%2e`, 10 000 caractères, contrôle, lien symbolique) | `tree::filter` → `tech_file` | `RepoPath::parse` (≤ 200 octets, ni `..`, ni `%`, ni schéma [R8]) ; dernier segment comparé à six noms exacts ; modes 100644/100755 seulement ; tests `hostile_tree_paths_are_dropped`, `symlink_entries_are_dropped` ; cible de fuzz `tech_tree` | un chemin légitime avec espace ou non-ASCII est écarté sans bruit (accepté) |
| T4 | Déni de service : arbre énorme | `tree` | corps GitHub ≤ 8 Mio ; Forgejo ≤ 5 pages, GitLab ≤ 20 pages ; au-delà, racine seule ; 16 fichiers de 64 Kio ; cache par commit ; tests `tree_pages_are_bounded`, `tree_answer_too_large_falls_back_to_root` | une passe coûte jusqu'à 36 appels de plus par dépôt dont la tête a bougé (§10.3) |
| T5 | Déni de service : `package.json` hostile | `package_json` | 64 Kio avant analyse (`tech_file`, jamais `repo_file`) ; deux clés, bornées après retrait du suffixe `+…` ; cible de fuzz `package_json` ; tests `hostile_package_json_is_a_bounded_error`, `oversized_package_json_is_never_downloaded` | aucun |
| T6 | Déni de service : descripteur à des milliers de relations, ou à formes hostiles | `descriptor` | 64 Kio et 16 documents [R2] ; clés lues en `Value`, 32 gardées ; CRD `maxItems: 32`, chaînes ≤ 63 et motif ; cible de fuzz `descriptor` étendue | aucun |
| T7 | Injection : nom de relation, chemin ou nom de nœud hostile dans le DOM ou le SVG | `GraphPage.vue`, fiche | rendus en texte par Vue, jamais `v-html` ; aucun `href` depuis un `Relation.name` ; test `hostile_names_are_text_in_the_graph` | aucun |
| T8 | Épuisement de quota de forge | `tree`, `tech_file` | une `ForgeFailure` passe par `failure()` (`components.rs:1232-1250` [R11]) et arrête la lecture, sans repli ni réessai dans la passe ; test `tree_quota_stops_the_read` | le quota GitHub d'une installation est partagé avec les statuts (accepté, mesuré §6.P.5) |
| T9 | Falsification ou divulgation : la pagination de l'arbre emmène le jeton ailleurs | GitLab, Forgejo | l'URL de chaque page est reconstruite par `ReadHttp::url` ; seul `page_token` est repris de l'en-tête `Link`, borné et filtré ; test `tree_next_page_never_leaves_the_configured_host` | aucun |
| T10 | Déni de service dans le navigateur : cycles, boucles et graphe complet par des projets publics | `layout.ts` | boucles retirées, cycles cassés par un parcours itératif, Kahn, 12 rangs, 150 nœuds au plus dessinés ; test `layout_of_a_complete_graph_of_200_nodes_is_fast` (≤ 100 ms) | aucun |

### 7.2 Authentication and authorisation

Inchangées. L'opérateur lit les dépôts avec ses jetons de lecture
existants ; `tree` lit le même dépôt, au même commit. Le portail lit avec
le jeton de la personne (`KubeClient::for_viewer`,
`routes/projects.rs:644-649` [R9]).

### 7.3 Input handling and injection

Entrées hostiles nouvelles : les trois clés du descripteur, les entrées
et en-têtes de pagination de l'arbre, le contenu de `package.json`.
Chacune est bornée avant d'être gardée (§6.1, §6.2, T3 à T6, T9). Aucune
URL n'est construite depuis une référence ni reprise d'une réponse : pas
de SSRF.

### 7.4 Secrets and cryptography

Aucun secret nouveau ; les jetons de forge et leur portée ne changent
pas (T9 garantit qu'ils ne partent pas ailleurs).

### 7.5 Abuse and resource exhaustion

Voir T4, T5, T6, T8 et T10. `MAX_READS` borne des lectures de
l'apiserver, pas des projets : une liste rend jusqu'à 100 projets par
namespace [R9] ; c'est pourquoi le tracé se limite à 150 nœuds.

### 7.6 Existing defences that still hold

RBAC par team, `shared_with` borné, CSP du portail, `safeHref`,
`RepoPath::parse`, bornes du descripteur, cache par commit, `quota()`.
La menace T4 de la RFC 0008 (« `RootFile` est une énumération » [R7]) est
désormais tenue par `RepoPath::parse` et le filtre de noms exacts (T3).

---

## 8. Supply chain

Aucune dépendance nouvelle : `serde_json` (déjà dans `Cargo.lock`) lit
`package.json`, et le SVG est écrit à la main (décision 4). `task audit`
est inchangé.

---

## 9. Data and privacy

Aucune donnée personnelle : des noms de composants, d'API et de chemins
de fichiers écrits par les équipes dans leurs dépôts, gardés dans le
statut du `Component` (etcd) tant qu'il existe, lus par qui lit ce
`Component` — tout le monde pour un projet public, dont la copie porte
tout le statut, relations comprises (`components.rs:835-850`, décision 9). Les chemins des
fichiers qui n'ont pas pu être lus apparaissent dans les erreurs de la
passe journalisées, comme les noms de fichiers aujourd'hui
(`components.rs:1219-1223`).

---

## 10. Operability

### 10.1 Observability

Le journal de passe garde `forge_calls` (`adapters-inbound/src/lib.rs:158-161`)
et compte les pages d'arbre. La RFC 0008 nommait une métrique
`catalog_forge_requests_total` [R7] que le code n'expose pas ; cette RFC
ne l'ajoute pas. **Alertes** : aucune nouvelle ; un quota épuisé se voit
au journal et à l'âge du catalogue (bandeau « périmé » existant).

### 10.2 Failure modes

| Failure | Detected by | Behaviour (fail open / closed) | Recovery |
| --- | --- | --- | --- |
| arbre en panne, refusé, hors quota | `failure()` | dernier état gardé, rien en cache | passe suivante |
| arbre trop grand | condition `TreeTruncated` | racine seule, en cache pour ce commit | prochain commit |
| un fichier illisible | `FileUnreadable` | ce fichier écarté, les autres gardés | prochain commit |
| forge lente (réponses juste sous 10 s) | durée de passe au journal | jusqu'à 37 × 10 s par dépôt dont la tête a bougé ; les passes suivantes attendent | accepté à 20 dépôts ; mesuré §6.P.4 |
| relation mal formée | `RelationInvalid` | écartée | l'équipe corrige |
| CRD non mis à jour (Helm ne met pas à jour `crds/`) | journal au démarrage de l'opérateur | l'apiserver retire `relations` et `path` sans erreur ; une valeur `PackageJson` fait refuser tout le statut | appliquer le CRD (§13) |
| liste des projets tronquée | bandeau existant | « Graphe partiel » | — |
| briques illisibles | page | références `resource:` non résolues, phrase « briques illisibles » | « Réessayer » |

### 10.3 Performance and capacity

- **Quand la tête d'un dépôt bouge** : aujourd'hui 5 lectures de racine
  (`read_files` [R11]) ; avec cette RFC, 1 page d'arbre (GitHub), jusqu'à
  5 (Forgejo) ou 20 (GitLab), puis au plus 16 fichiers : 17 à 36 appels
  au pire, rien sans changement de tête.
- **Au redémarrage** : les caches sont en mémoire (`ForgeEntry`,
  `components.rs:270-296`), un seul réplica sans élection
  (`operator.yaml:359-360`) : chaque mise à jour, chaque redémarrage
  relit tous les arbres. Pour 20 dépôts : jusqu'à 720 appels de
  détection sur la première passe, contre 100 aujourd'hui. Accepté à
  cette taille ; au-delà, étaler la première passe.
- **Mémoire** : un corps d'arbre de 8 Mio au plus à la fois (passe
  séquentielle).
- **Réponse de `/api/v1/components`** : par projet, au plus 32 relations
  (~150 octets), 16 API (~70) et, en phase 2, 32 facettes (jusqu'à 253
  caractères) : ~14 Kio au pire, soit ~2,8 Mo pour 200 projets ; vide
  dans le cas courant (champs vides non sérialisés). §6.P mesure la
  réponse réelle.

---

## 11. Other concerns

- **Accessibility** : la vue Tableau est la représentation complète
  (`<caption>`, `th scope`, `ListTools`) et la seule au-delà de 150
  nœuds ; le SVG est un `role="group"` titré dont les nœuds sont des
  liens nommés (nom, nature, état), atteignables au clavier par rang ;
  textes à 12 px au moins ; état en motif, mot et couleur ; « non
  résolue » écrit ; la vue choisie est dans l'adresse.
- **Internationalisation** : le portail n'a que le français.
- **Compliance** : aucun contrôle touché.
- **Licensing** : inchangé (§8).
- **Documentation** : « Décrire son projet » du User Guide
  (`0.docs/content/docs/user-guide/decrire-son-projet.mdx` de weebo-si
  [R16]) gagne les trois champs, la forme des références, le sens de
  `namespace`, les API de plateforme non résolues et ce que publie un
  projet public ; ce dépôt documente la profondeur et les dossiers
  exclus ; note de version pour les avertissements et contrôles
  nouveaux (§13).

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Ne rien faire | les motivations 1 à 4 restent ; « Utilise » et « Utilisé par » restent vides |
| L'opérateur résout les références et écrit la cible | il lirait les `Component` des autres teams avec ses droits, puis écrirait dans le statut d'une team l'état d'une autre : T1 sans remède |
| Une route `GET /api/v1/graph` calculée côté serveur | même liste, même jeton : rien de plus sûr, une route et un contrat de plus ; la fiche a de toute façon besoin des relations dans la liste |
| Tracé par elkjs ou cytoscape | une dépendance à auditer pour au plus 150 nœuds dessinés ; tailles non mesurées |
| Tracé par `@dagrejs/dagre` (mise en page en rangs) | le même principe que le tracé maison (rangs, ordre par rang) ; il garde l'avantage d'un routage des arêtes plus propre, au prix d'une dépendance, taille non mesurée ; à reconsidérer si le tracé maison est illisible à l'usage |
| mermaid dans le navigateur | construit son rendu depuis une chaîne : chaque nom hostile devient un problème d'échappement (T7) |
| Deviner des chemins (`*/Containerfile`) au lieu de lister l'arbre | un appel par chemin deviné, des dizaines par dépôt, toujours incomplet |
| GitLab sans récursion, dossier par dossier jusqu'à 3 niveaux | borné en profondeur, mais un appel par dossier : plus d'appels que 20 pages sur un dépôt réel |
| Garder la racine seule et ajouter `package.json` | ne règle pas les monorepos (motivation 4) |

---

## 13. Rollout and compatibility

- **Ordre des versions** : la phase 1 livre les énumérations tolérantes
  (`#[serde(other)]`) ; la phase 3, qui écrit `PackageJson`, part dans
  une version **ultérieure**. Ainsi, pendant une mise à jour progressive
  (opérateur neuf, portail ancien) ou après un retour arrière vers une
  version ≥ phase 1, aucun lecteur ne casse sur une valeur inconnue.
- **Retour arrière** : seulement vers une version ≥ phase 1. Vers une
  version plus ancienne, vider `status.technologies` des `Component`
  d'abord, sinon toute la liste typée échoue.
- **CRD** : Helm n'applique pas `crds/` à la mise à jour [R17] ; le CRD
  régénéré (`task crdgen`) est appliqué avant le chart. Que l'Application
  Argo CD de weebo-si applique `crds/` n'est pas vérifié.
- **Ce qui change pour tous** :
  - les relations apparaissent à la première passe de chaque forge (le
    descripteur est relu à chaque passe) ; un descripteur qui contenait
    déjà ces clés peut gagner des avertissements ;
  - les technologies sont relues à la première passe après la mise à
    jour (caches vides) ; des fichiers de sous-dossiers ajoutent des
    technologies et peuvent faire passer `runtime-eol` ou
    `runtime-pinned` en « à faire » ou « à surveiller », donc changer les
    comptes de « Ce qui bloque ». La note de version le dit.
- **Migration** : champs ajoutés, optionnels ; un statut écrit avant
  reste valide (`path` absent = racine).
- **Operator prerequisites** : un seul droit de plus, `get` sur le CRD
  `components.catalog.weebo.io` par son nom (§6.3, décision 10).
- **Feature flag** : aucun ; la phase 3 peut être retirée seule.

---

## 14. Test plan

- **Unit** (`domain`) : `entity_ref` (défauts de kind et de team,
  `default`, casse, alphabet, bornes) ; clés `null`, scalaire, objet ;
  32 relations ; `package_json` (suffixe `+sha512`, intervalle, JSON
  invalide) ; `tree::filter` (profondeur, exclus, noms exacts, modes,
  ordre, 16) ; `Files` à plusieurs fichiers d'une sorte, appariement par
  dossier, annotation jamais coupée à 64.
- **Integration** (`application`, faux Forgejo, GitHub, GitLab) : pages
  bornées, fin de pagination par forge, `TooLarge` → racine, quota →
  arrêt sans repli, 404 d'un chemin listé → absent, cache par commit
  (aucun appel sans tête nouvelle), conditions gardées quand la forge est
  sautée. Tests enregistrés de `adapters-outbound` : les trois endpoints
  d'arbre.
- **`portal-http`** : `relations` et `apis` d'un projet prêt seulement ;
  rien d'un projet non listé ; lecture d'un statut contenant une valeur
  d'énumération inconnue.
- **UI** (vitest) : `resolve`, `usedBy`, `layout` (boucle, cycle, graphe
  complet de 200 nœuds) ; fiche et graphe aux états nominal, vide, trop
  grand, erreur, non résolu.
- **Fuzz** : `descriptor` étendu ; `package_json` et `tech_tree` nouveaux.
- **Security** : un test négatif par ligne du §7.1, nommés dans la
  colonne Mitigation.
- **Proof** : §6.P.
- **Existing suites qui changent** : `components/tests/technologies.rs:98`
  et `:147` (`forge_calls == 8`) ; les faux `Forge`
  (`components/tests.rs:263`, `self_service/tests.rs:82`) et la
  délégation `adapters-outbound/src/lib.rs` gagnent `tree` et
  `tech_file` ; les fixtures `ProjectSummary` de l'UI
  (`ui/src/stub/data.ts`, `*.test.ts`) ; contrat et dérive OpenAPI
  (`openapi_contract.rs`, `openapi_drift.rs`).

---

## 15. Decisions and open questions

### Resolved

1. **Découpage** : relations, graphe et détection ici ; déploiements et
   révisions dans la RFC 0015 — proposé dans `docs/reprise.md` [R5].
2. **L'opérateur garde les références, le portail résout** (§5.1) : c'est
   ce qui rend T1 tenable sans droit nouveau.
3. **Le `namespace` Backstage est la team** ; `default` et absent valent
   la team qui déclare ; ignoré pour `resource:`.
4. *Tracé du graphe : maison ou bibliothèque ?* — **Maison** (§5.3), sans
   dépendance ; la vue Tableau porte les grands graphes. Recommandé par
   le brouillon, retenu par l'exploitant [R18]. La revue finale a ajouté
   la ligne dagre au §12 sans changer la décision.
5. *`package.json` dans cette RFC ?* — **Oui, deux clés** : elles
   suffisent à dire l'outil et le moteur, sans analyseur d'écosystème
   [R18].
6. *Bornes de la détection ?* — **Profondeur 3, 16 fichiers** ; les pages
   par forge ont été revues par la revue finale (GitHub 1, Forgejo 5 de
   1 000, GitLab 20 de 100) et seront mesurées au §6.P.5 [R18].
7. *« Graphe » sans tableau de bord ?* — **Oui** : il ne lit que le
   catalogue [R18].

8. *À quoi une référence se compare-t-elle ?* — **Au nom de l'objet
   `Component` ou au `metadata.name` de son descripteur, sans casse** ;
   `metadata.name` est gardé dans le statut (63 caractères). Le portail
   nomme un projet par son objet, Backstage par son descripteur [R1] ; les
   deux existent (le fixture `dev-cli` s'appelle `DevCli`). Recommandé par
   la revue finale, retenu par l'exploitant [R20].
9. *La copie publique garde-t-elle ses relations ?* — **Oui** : un projet
   publié publie ce qu'il déclare, y compris les noms de projets privés de
   sa team qu'il référence ; le User Guide le dit. Retirer ces références
   demanderait à l'opérateur de lire la visibilité des autres projets de
   la team. Recommandé par la revue finale, retenu par l'exploitant [R20].

10. *La vérification du CRD au démarrage vaut-elle un droit de plus ?* —
    **Oui** : `get` sur `customresourcedefinitions`, limité par
    `resourceNames` à `components.catalog.weebo.io`, comme les CRD des
    offres (RFC 0010 §7.2). Contradiction relevée à l'implémentation de
    la phase 1 entre le §6.3 et le §13, tranchée par l'exploitant le
    2026-11-30.

### Still open

Aucune.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | Énumérations tolérantes (`serde(other)`) sur `TechSource` et les nouvelles ; relations : descripteur, `status.relations`, `Descriptor.name`, CRD, fuzz ; `ProjectSummary.relations`, `apis` et le nom du descripteur ; `relations.ts` et les emplacements « Utilise » et « Utilisé par » ; tests de T1, T2, T6, T7. **Version publiée seule.** |
| 2 | La page Graphe : `ProjectSummary.facets`, `layout.ts`, `GraphPage.vue`, vue Tableau, route, entrée de la baie ; tests de T10 |
| 3 | Détection en profondeur, dans une version ultérieure à la phase 1 : `tree` et `tech_file` sur les trois forges, `tree::filter`, `Files` par chemin, `Technology.path`, `TechSource::PackageJson`, `package_json` ; fuzz `tech_tree`, `package_json` ; tests de T3, T4, T5, T8, T9 ; mesures du §6.P.5 |

Chaque phase laisse les tests verts ; chaque contrôle arrive dans la phase
de la surface qu'il protège.

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | Backstage, « Entity references » et « Descriptor format » (`dependsOn`, `providesApis`, `consumesApis`, kinds et namespace par défaut) — https://backstage.io/docs/features/software-catalog/references , https://backstage.io/docs/features/software-catalog/descriptor-format | lus le 2026-11-30, documentation v1.57.0 | §1, §4.2, décision 8 |
| R2 | `crates/domain/src/descriptor.rs:13-22` (bornes), `:71-76`, `:136-144` (`Spec`), `:181-199`, `:212-217` | weebo-portail `007d62d` | §2, §4.2, §6.1, T6 |
| R3 | `docs/rfc/0013-agencement.md` question 6 ; `ui/src/components/ProjectCard.vue` (colonne « Objets liés ») | weebo-portail `007d62d` | §1, §2 |
| R4 | `crates/domain/src/deploy.rs:30-78` ; `crates/domain/src/objects.rs:100-104` ; `catalog-api/src/lib.rs:368` | weebo-portail `007d62d` | §1, §4.2 |
| R5 | `docs/reprise.md`, « RFC 0014, à écrire » (demandes de l'exploitant du 2026-11-30) | weebo-portail `007d62d` | §2, §15 |
| R6 | `crates/domain/src/technologies.rs:17`, `:30-58`, `:257-343` | weebo-portail `007d62d` | §2, §4.3, §6.1 |
| R7 | `docs/rfc/0008-catalogue-etendu-sante.md:160-161`, `:659-661`, `:857`, `:954`, `:965-970`, `:1012` | weebo-portail `007d62d` | §3, §7.6, §10 |
| R8 | `crates/domain/src/interfaces.rs:30-31`, `:69-100`, `:167-192` ; `catalog-api/src/lib.rs:260-287` | weebo-portail `007d62d` | §4.2, §4.4, T3 |
| R9 | `crates/portal-http/src/routes/projects.rs:35-40`, `:449`, `:644-649`, `:702-790` | weebo-portail `007d62d` | §4.4, §7 |
| R10 | `crates/catalog-api/src/lib.rs:215-257`, `:300-352` | weebo-portail `007d62d` | §6.1 |
| R11 | `crates/application/src/components.rs:218-256`, `:270-296`, `:355`, `:1094-1121`, `:1201-1250` ; `crates/adapters-outbound/src/http.rs:16-31`, `:90-101`, `:225-232` | weebo-portail `007d62d` | §6.2, §10, T8 |
| R12 | GitHub REST, « Get a tree » : `recursive` ; « The limit for the tree array is 100,000 entries with a maximum size of 7 MB » — https://docs.github.com/en/rest/git/trees?apiVersion=2022-11-28 | lu le 2026-11-30 | §6.2, T4 |
| R13 | Forgejo : `routers/api/v1/repo/tree.go` (`recursive`, `page`, `per_page`), `services/repository/files/tree.go` (`Truncated` vaut « plus d'entrées que la page », `TotalCount`), `modules/setting/api.go` (`DefaultGitTreesPerPage: 1000`) — https://codeberg.org/forgejo/forgejo/raw/tag/v16.0.7/ | tag v16.0.7, lu le 2026-11-30 | §6.2 |
| R14 | GitLab, « List repository tree » : `recursive`, `per_page`, `pagination=keyset`, `page_token` — https://docs.gitlab.com/api/repositories/ | lu le 2026-11-30 | §6.2 |
| R15 | `git ls-tree -r -t HEAD \| wc -l` sur ce dépôt : 489 entrées | weebo-portail `9e90179`, 2026-11-30 | §6.2 |
| R16 | `docs/autres-briques.md:87` (emplacement du User Guide dans weebo-si) | weebo-portail `007d62d` | §11 |
| R17 | `.tasks/rust.yaml:49` (CRD générés dans `deploy/charts/weebo-portail/crds/`) ; comportement de Helm pour `crds/` (installés, jamais mis à jour) | weebo-portail `007d62d` ; comportement de Helm connu, page non relue | §13 |
| R18 | Décision de l'exploitant dans la session du 2026-11-30 (« vas y » sur les quatre recommandations), consignée par le commit `9e90179` | 2026-11-30 | §15 |
| R19 | Revue finale à six lectures (expérience, sécurité, résilience, qualité, stabilité, honnêteté) du 2026-11-30 ; ses constats sont repris dans cette version | 2026-11-30 | tout le document |
| R20 | Décisions 8 et 9 de l'exploitant, session du 2026-11-30 (« on prend tes reco ») | 2026-11-30 | §15 |

---

## 18. Mesures (§6.P.5)

Relevé du 2026-11-30, à l'implémentation de la phase 3.

| Forge | Dépôt | Entrées | Taille de l'arbre | Avec les bornes du §6.2 |
| --- | --- | --- | --- | --- |
| GitHub | `batleforc/weebo-portail` | 497 | 121 Ko | 1 appel ; 4 fichiers retenus (`Containerfile`, `mise.lock`, `mise.toml`, `ui/package.json`) |
| GitHub | `batleforc/loki` | 12 472 | 3,2 Mo | 1 appel, listé |
| GitHub | `batleforc/che-code` (plus gros dépôt du compte) | 20 971 | 5,7 Mo | **au-delà de 4 Mio** : racine seule |
| Forgejo | `git.weebo.poc` | — | — | non mesuré : injoignable depuis le poste de mesure |
| GitLab | instance de la plateforme | — | — | non mesuré : instance et jeton non disponibles |

**Correction.** Un dépôt réel tombait en `TooLarge` sur GitHub : `MAX_TREE`
passe de 4 à **8 Mio**, au-dessus de la limite propre de GitHub (7 Mo,
100 000 entrées [R12]), pour que ce soit son `truncated` qui décide. Une
passe garde un seul corps en mémoire à la fois (§10.3). Les bornes de
Forgejo (5 pages de 1 000) et de GitLab (20 pages de 100) restent à
mesurer sur ces forges ; `che-code` y tomberait en `TooLarge` (20 971
entrées), ce qui ramène à la racine, le comportement d'avant cette RFC.
