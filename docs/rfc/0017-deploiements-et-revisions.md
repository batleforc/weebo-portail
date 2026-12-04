# RFC 0017 — Ce qui est déployé, ce qui a changé

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Draft (revue intégrée ; phases 0 à 4 faites le 2026-12-03, §18) |
| Short       | Déploiements et révisions                                    |
| Settles     | Comment le portail dit, pour chaque Application Argo CD d'un projet ou d'une brique, **quelle version tourne**, si elle est **en retard** sur le dépôt, **depuis quand**, et **ce qui a changé** (changelog) ; comment weebo-si entre au catalogue comme composant d'administration ; et une page qui rassemble tous les déploiements lisibles par la personne |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5                                               |
| Created     | 2026-12-03                                                    |
| Supersedes  | —                                                             |
| Touches     | `crates/domain` (`deploy.rs` : version déployée, état, lien de comparaison, choix des facettes ; `changes.rs` nouveau : sections d'un changelog), `crates/application` (`ApplicationView`, port `Forge` : `tags`, `release` ; boucle par projet de `components.rs`), `crates/adapters-outbound` (`ArgoApplications`, GitHub, Forgejo, GitLab, `crd_knows`), `crates/catalog-api` (`Facet`, `ComponentStatus`, `ResourceSpec`, `CatalogOperationsStatus`), `crates/portal-http` (`ProjectSummary`), `ui` (section Déploiement de `ProjectCard.vue`, `OperationsTab.vue`, page Déploiements, fiche de brique, `route.ts`), CRD `Component`, `Resource`, `CatalogOperations`, docs ; weebo-si (forge, `Component`, label) |
| Risk        | medium                                                        |

> Lot C du plan d'exploitation (`docs/reprise.md`), annoncé par la RFC 0014
> puis la RFC 0018 (§3, non-goals). Le §1, le §7 et le §15 suffisent pour
> décider.

---

## 1. Summary

Aujourd'hui la section Déploiement d'un projet liste ses Applications Argo
CD avec leur `sync` et leur `health` [R1] ; rien ne dit **quelle version**
tourne, ni si elle est la dernière, ni ce qu'elle a apporté. Un SRE devant
un composant ne sait pas « ce qui a changé ».

Cette RFC fait lire par l'opérateur, dans les Applications qu'il liste
déjà, la révision du dernier déploiement, sa date, la révision comparée et
les images ; il en tire **la version déployée** de chaque Application et la
compare au dépôt du projet. Deux chemins, dans cet ordre (décision 1) :

1. **Par commit** : l'Application lit le dépôt du projet lui-même (cas de
   weebo-si et de ses briques) ; sa révision est un commit du projet,
   comparé à la tête de la branche suivie.
2. **Par artefact** : sinon, le tag d'une **image** du projet
   (`status.summary.images`) ou la version de **son chart** (cas de
   weebo-portail, déployé par `oci://ghcr.io/batleforc/charts/weebo-portail`
   [R2]), retrouvé parmi les tags semver du dépôt du projet.
3. Sinon : **« non comparable »**, en mots, jamais « à jour ».

Le **changelog** (`CHANGELOG.md` à la révision déployée, la release de la
forge à défaut ; décision 4 de l'exploitant [R3]) va dans le
`CatalogOperations`, sous les droits de l'onglet Exploitation (décision 3).
weebo-si devient un **composant** déclaré par la team weebo ; ses briques
disent « déployée par weebo-si ». Une page **Déploiements** rassemble une
ligne par Application lisible.

Rien de cela ne marche sur le cluster tel qu'il est : weebo-si est lu sur
une forge que le portail ne connaît pas, et weebo-portail n'a ni `Component`
ni label [R2]. La **phase 0** (§16) les pose avant toute ligne de code.

### Before / after

```text
# aujourd'hui (après la phase 0), section Déploiement de weebo-portail
DÉPLOIEMENT
weebo-portail     Synced · Healthy     Argo CD ↗

# avec cette RFC
DÉPLOIEMENT
weebo-portail     Synced · Healthy     v0.6.0 (chart)     en retard : 1 version plus récente (v0.7.0)
                  déployée le 30/11 à 19:40              Comparer v0.6.0…main sur la forge ↗   Argo CD ↗

# onglet Exploitation, nouvelle section
CE QUI A CHANGÉ
Déployé · [v0.6.0] - 2026-11-30
  #### Features
  - (catalog) technologies found in the tree, package.json read (RFC 0014 phase 3) - (1e313a5) - Max Batleforc, Claude Opus 5.5
Pas encore déployé · 1 version
  [v0.7.0] - 2026-11-30
  #### Features
  - (auth) come back to the asked page after signing in (RFC 0015 phase 3) - (dc14ccc) - Max Batleforc, Claude Opus 5.5
  …
Lu dans CHANGELOG.md.
```

```mermaid
flowchart LR
    A["Applications Argo CD<br/>(déjà listées)"] -->|"history, sync, images, chart"| O["passe des projets"]
    F["forge du projet"] -->|"têtes, tags, CHANGELOG.md, release"| O
    O -->|"version, état, date"| C["Component.status.facets"]
    O -->|"changes (boucle par projet)"| X["CatalogOperations (sweep_operations)"]
    C & X -->|"jeton de la personne"| P["portail : onglets, page Déploiements"]
```

Le portail n'appelle rien de nouveau ; l'opérateur ne gagne aucun droit
sur l'apiserver. Sur les forges : deux lectures de plus (tags, release),
en `GET`, au rythme de la forge.

---

## 2. Motivation

1. **La version qui tourne est invisible.** `Facet` porte `sync` et
   `health`, pas la révision [R1] ; il faut ouvrir Argo CD.
2. **« En retard » ne se voit pas.** Une Application `Synced` sur un chart
   vieux de trois releases est verte aujourd'hui.
3. **Ce qui a changé** (lot C, [R3]) : au premier incident après un
   déploiement, la question est « qu'est-ce qui est parti ? ». weebo-portail
   et les opérateurs tiennent un `CHANGELOG.md` (cocogitto, [R4]) ;
   personne ne le montre. weebo-si n'en a pas [R2].
4. **weebo-si n'est pas au catalogue.** Son `catalog-info.yaml` existe
   depuis la RFC 0014, mais aucune team ne le déclare [R2] ; ses
   Applications sont des briques sans parent.
5. **Pas de vue d'ensemble.** Savoir ce qui est en retard sur toute la
   plateforme demande d'ouvrir chaque fiche.

---

## 3. Goals / non-goals

**Goals**

- Pour chaque Application d'un projet : version déployée, état, date du
  dernier déploiement, lien de comparaison sur la forge.
- Le changelog du déployé et de ce qui attend, sous les droits de l'onglet
  Exploitation.
- weebo-si au catalogue, ses briques reliées à lui.
- Une page Déploiements, bornée à ce que la personne lit.
- Un cas qu'on ne sait pas juger se dit « non comparable » ou « état
  inconnu », jamais « à jour ».

**Non-goals**

- **Déclencher, promouvoir ou annuler un déploiement** : lecture seule.
- **Le nombre de commits de retard** : un lien de comparaison suffit
  (décision 6).
- **Un jugement « à faire »** pour un retard (décision 8).
- **Le changelog d'une brique** : celui de son dépôt de déploiement, montré
  sur la fiche de ce dépôt (weebo-si n'en a pas aujourd'hui).
- **L'historique des déploiements** : Argo CD le garde ; le portail reste
  sans état.
- **Les charts tiers** (un chart dont le nom n'est pas celui du projet) :
  leur version n'est pas une version du projet.
- **Les tags non semver** (`latest`, `main`, `stable`…) : jamais une
  version (décision 12).

---

## 4. User-facing design

### 4.1 Configuration

Aucune clé nouvelle côté opérateur, une seule borne :

```toml
[features.operations]
changelog = true     # défaut ; false : aucune lecture de CHANGELOG.md ni de release
```

Les versions suivent `[features.argocd]` ; le changelog suit
`[features.operations]`.

Côté **weebo-si**, en phase 0 (§16), données seulement :

- `git.batleforc.fr`, seconde forge `forgejo` du portail
  (`allowedOwners: [batleforc]`, `external: true`, jeton en lecture ;
  décision 14). `external` est une clé du chart de weebo-portail (phase 0) :
  la sortie de l'opérateur vers cet hôte passe par FQDN sur 443, pas par
  Traefik ;
- un miroir Forgejo `batleforc-org/weebo-portail` de GitHub (liste
  `mirrors` de `2.argo/helm/forgejo`, comme WeeboDevImage), lu par la forge
  `forgejo` existante : ni App GitHub ni secret (décision 16) ;
- dans `weebo/platform` (dépôt de déclaration de la team weebo [R2]) :
  `Component weebo-si` (location : `batleforc:batleforc/weebo-si`) et
  `Component weebo-portail` (location : `forgejo:batleforc-org/weebo-portail`) ;
- le label `catalog.weebo.io/component: team-weebo.weebo-portail` sur
  l'Application `weebo-portail` (`2.argo/helm/portal/templates/weebo-portail.yaml`).

### 4.2 Behaviour rules

**Qui écrit une Application** : les auteurs de weebo-si (revue) et qui a
le droit de créer une Application dans Argo CD. Une team ne le peut pas par
son dépôt de déclaration : son `AppProject` ne laisse passer que
`Component`, `WeeboSiProject` et les objets Forgejo [R2]. Tout champ
d'Application reste une entrée non fiable (§7).

**Ce que l'opérateur lit d'une Application** (aucun appel de plus : la
liste existe [R1]) :

| Champ Argo CD | Sert à | Borne |
| --- | --- | --- |
| dernier `status.history[]` : `revision` ou `revisions[i]`, `deployedAt` ; pour une source Helm, `source(s).targetRevision` de cet élément | **version montrée** et date (le même élément, décision 5) | commit `^[0-9a-f]{40}$` ou `^[0-9a-f]{64}$` ; pour un chart OCI, `revision` est un condensat `sha256:…`, jamais montré : la version est le `targetRevision` de l'élément, semver (§6.P.0) ; date RFC 3339 ≤ 64 |
| `status.sync.status`, `status.sync.revision(s)` | **état** (« à jour » ou non) | `revision` comme ci-dessus |
| `spec.source(s)` : `repoURL`, `chart`, `targetRevision` de la source retenue | chemin, ref suivie | `targetRevision` passé par `branch_ok` [R7] ou hexadécimal, sinon `NotComparable` |
| `status.summary.images[]` | chemin par artefact | 16 lus, ≤ 256 chacun |

`status.reconciledAt` et `operationState` ne sont **jamais** gardés : ils
bougent toutes les trois minutes et feraient réécrire chaque `Component`.
`status.sync.revision` n'est jamais montré comme « déployé » : c'est la
révision **comparée**, déjà la nouvelle tête sur une Application
`OutOfSync` [R9].

**Chemin 1, par commit** : une source de l'Application a pour `repoURL`
une location confirmée du projet (`repo_key`, [R1]).

- **Version montrée** : la révision de cette source dans le dernier
  `history`.
- **Ref suivie** : `targetRevision` vide ou `HEAD` → branche par défaut
  (déjà lue) ; hexadécimal → commit épinglé ; sinon une branche, lue par
  `head(slug, branche)`. Un `404` sur cette lecture **n'est pas** une
  panne de forge : la ref est un tag, dite « épinglée sur <ref> » et
  comparée à la branche par défaut. Au plus **4 refs suivies** par projet
  et par passe ; au-delà, `NotComparable` (`TooManyRefs`). Ces lectures
  suivent le rythme de la forge (`poll.due`, `blocked_until`, [R6]) et son
  cache par `(dépôt, branche)`.
- **État** : `UpToDate` ⇔ `sync.status == Synced` **et** la révision
  comparée (`sync.revision`) est la tête de la ref suivie. Sinon `Behind`.
  Une Application `Synced` dont le commit poussé ne touche pas ses
  chemins (`manifest-generate-paths`, [R2]) reste ainsi « à jour » sans
  nouvelle entrée d'historique.

**Chemin 2, par artefact** : sinon, candidats `(nom, tag)` :

- chaque image `nom:tag` de `summary.images` (les images par `@sha256:`
  seul sont ignorées) ;
- la source Helm de l'Application (`chart`, et le `source.targetRevision`
  du dernier `history` : la version effectivement déployée, pas celle que
  `spec` demande).

Un candidat est **du projet** si le dernier segment de son nom est le nom
du dépôt, du projet ou `metadata.name` de son descripteur (décision 9), et
son tag **une version semver** (`1.2.3`, `v1.2.3`, préversion permise) au
motif `^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$` (décision 12). On le cherche
(`tag`, puis `v<tag>`) parmi la **première page** de tags du dépôt (100
chez GitHub et GitLab, 50 chez Forgejo : la borne du serveur). Trouvé →
`deployed = {tag, commit}`, état `UpToDate` si aucun tag semver
**stable** plus haut n'est dans la page, sinon `Behind` et `newerTags` (les
préversions ne comptent pas). Plusieurs tags différents → le plus haut et
`mixed: true`.

**Sinon** `NotComparable`, avec la cause : `NoProjectSource`,
`TagNotFound` (candidat du projet, tag absent de la page), `NotSemver`,
`TooManyRefs`, `TagsForbidden` (la forge refuse la liste).

**`Unknown`** : forge muette ce tour ; la valeur précédente est gardée
(comme le Build, [R5]) et dite « état inconnu ».

« En retard » est une **information**, pas un contrôle : il n'entre ni dans
`checks`, ni dans « Ce qui bloque » (décision 8).

**Lien de comparaison** : construit, jamais appelé, depuis l'URL web **de
la forge configurée** (jamais `LocationStatus.url`, qui vient de la forge)
et le `Slug` de la location : GitHub et Forgejo `…/compare/<a>...<b>`,
GitLab `…/-/compare/<a>...<b>`. `a` et `b` : un commit hexadécimal, un tag
au motif ci-dessus ou une branche passée par `branch_ok` ; **sinon pas de
lien** (jamais une ref réécrite). Chaque segment est ajouté par
`path_segments_mut().push`, donc encodé ; l'hôte est comparé à celui de la
forge, `@` refusé (comme `keep_link`, RFC 0019 [R10]). Absent quand
`UpToDate` ou `NotComparable`.

**Choix des 32 facettes** (`MAX_FACETS`, T13 de la RFC 0008) :

1. le contrôle `argocd` est calculé sur **toutes** les Applications
   rattachées, avant tout choix : son résultat ne dépend pas de la
   sélection ;
2. ordre total : `value_of` (Todo, Watch, Unknown, Ok), puis état (Behind,
   Unknown, NotComparable, UpToDate), puis nom ;
3. les 32 premières sont gardées, **facettes d'objets comprises**
   (angos, BatleHub, Authentik), affichées par nom ;
4. `facetsOmitted {total, upToDate}` compte toutes les facettes écartées,
   et parmi elles les Applications `Ok` et `UpToDate`. C'est ce qui rend
   weebo-si lisible (34 Applications, §6.P.0) : « et 2 autres Applications,
   toutes à jour ».

**Changelog** (dans `CatalogOperations`, décision 3) :

- **Où il est construit** : dans la boucle par projet de la passe
  (`components.rs`, avant `public_copy`, [R6]), la valeur précédente reprise
  de `existing_operations` ; `sweep_operations` reste le seul écrivain
  [R6].
- **Quels commits** : les commits déployés distincts des facettes
  gardées, dans l'ordre ci-dessus, **4 au plus**. Pour chacun,
  `CHANGELOG.md` à la racine (décision 11), lu par `repo_file` (1 Mio
  [R6]) à ce commit, puis à la tête de sa ref suivie s'il en diffère.
- **Sections** : un titre de niveau 2 (`## …`) ouvre une section ; le
  séparateur `- - -` de cocogitto est ignoré.
  - chemin 2 (tag) : **le déployé** est la section dont le titre contient
    le tag, au commit déployé (la première à défaut) ;
  - chemin 1 (commit) : la première section au commit déployé est dite
    « **contient** <titre> et les commits qui suivent », jamais « déployé :
    <titre> » ;
  - **ce qui attend** : les sections en tête dont le titre n'existe pas au
    commit déployé, 5 au plus, de la plus récente ; une section
    `Unreleased` compte. Au chemin 1, le lien de comparaison reste affiché
    même quand rien n'attend : des commits non publiés peuvent attendre.
- **Nettoyage** (décision 13) : `[texte](url)` devient `texte`, `**` et
  `__` retirés, `#` de titre retiré ; rien d'autre n'est interprété, aucun
  lien n'est extrait. Puis : `\r\n` ramené à `\n`, **`\n` seul gardé**,
  tout autre caractère de contrôle (dont ESC, `\r`) retiré, caractères de
  format (Unicode Cf) et U+2028/2029 retirés. Titre ≤ 128 caractères,
  corps ≤ 4 Kio par section, coupé en fin de ligne sur une frontière de
  caractère, « … » ajouté. 256 Kio du fichier analysés. Rendu **en texte**
  (`white-space: pre-wrap`) ; `vue/no-v-html` est déjà une erreur [R12].
- **À défaut** de `CHANGELOG.md` au commit déployé : au chemin 2, le corps
  de la **release** du tag (nettoyé de même) ; au chemin 1, rien, et
  l'onglet le dit (cas de weebo-si).
- **Caches** : sections par `(dépôt, commit)`, release par `(dépôt, tag,
  commit)` ; on ne garde d'une passe à l'autre que les clés utilisées par la
  passe (comme les ensembles `*_used` de `Poll`, [R6]).
- **Copie publique** : le status public est construit **champ par champ**
  (liste explicite), plus par `..clone()` [R6] ; `changes` n'y entre que si
  la location qui l'a fourni a été lue **ce tour** avec `visibility ==
  public`.
- `changelog = false` ou feature Exploitation éteinte : aucun champ
  `changes`, aucune lecture.

**Briques** : chaque brique (`Resource`) gagne `revision` et `deployedAt`
(dernier `history`) et `deployedFrom` (`repo_key` de la source de son
Application, sans identifiants). `ProjectSummary` gagne `repoKeys` (les
`repo_key` de ses locations confirmées) et `deploy[]` (§4.4). Le
**navigateur** résout `deployedFrom` contre les projets qu'il liste (comme
les relations, RFC 0014 T1) : trouvé → « Déployée par weebo-si ». L'état
d'une brique est celui de la facette de même nom de ce projet ; absente,
comptée dans `facetsOmitted` avec `total == upToDate` → « à jour » ; sinon
« non comparé ».

**Page Déploiements** (`/deploiements`) : une ligne par Application,
tirée des projets (`deploy[]`) et des briques que la personne liste déjà
(aucun appel nouveau du navigateur). Une brique et une facette de même nom
font **une** ligne (celle de la brique, avec l'état de la facette). Filtre
de team (RFC 0018, « plateforme » pour les briques), case « en retard
seulement ». Tri par défaut : en retard, puis état inconnu, puis non
comparable, puis la date de déploiement la plus ancienne. Une personne qui
n'est pas admin ne liste que les briques publiques.

### 4.3 Validation

L'opérateur ne refuse rien au démarrage : `changelog` est un booléen. Ce
qui vient d'Argo CD et des forges est borné et écarté champ par champ :

| Condition | Behaviour | Surfaced in |
| --- | --- | --- |
| révision hors des motifs | pas de chemin 1 pour cette source | facette |
| `targetRevision` ni hexadécimal ni `branch_ok` | `NotComparable` | facette |
| tag d'artefact non semver ou hors motif | candidat ignoré | `NotSemver` si aucun autre |
| `deployedAt` illisible | absent | « date inconnue » |
| `CHANGELOG.md` > 1 Mio, binaire, non UTF-8 | pas de changelog, condition `ChangelogUnreadable` | onglet Exploitation |
| liste de tags refusée (`403`) | `NotComparable` (`TagsForbidden`) | facette |
| liste de tags > 2 Mio | `NotComparable` (`TagNotFound`), `warn` | facette, journal |
| CRD sans les nouveaux champs | feature de version éteinte, `error` au démarrage | journal |

Sonde du CRD (`crd_knows`, qui ne voit qu'un champ de premier niveau de
`status` [R11]) : `status.facetsOmitted` sur `Component`,
`status.changes` sur `CatalogOperations`, et une variante pour `spec` :
`spec.deployedFrom` sur `Resource`. Le drapeau est passé à la passe des
briques (`sync_bricks`), qui n'écrit rien de neuf sans lui.

### 4.4 API surface

Aucun point d'API nouveau. Champs ajoutés, sous les mêmes noms que le CRD :

- `Facet` (dans `GET /api/v1/components/{ns}/{nom}`) : `revision`,
  `deployedAt`, `deployed {commit?, tag?}`, `via` (`commit`, `image`,
  `chart`), `state`, `stateReason`, `trackedRef`, `pinned`, `newerTags`,
  `mixed`, `compareUrl`.
- `ComponentStatus` : `facetsOmitted {total, upToDate}`.
- `ProjectSummary` (`GET /api/v1/projects`) : `repoKeys[]` (≤ 8) et
  `deploy[]` (`name`, `state`, `version` court, `deployedAt`), 32 au plus.
- Brique : `revision`, `deployedAt`, `deployedFrom`.
- `ProjectOperations` : `changes[]` (`applications[]`, `source`
  `changelog|release`, `via`, `deployed {title, body}`, `pending[] {title,
  body}`, `pendingTruncated`), `changeConditions[]`.

Client HeyApi régénéré ; Spectral (`task openapi:lint`).

### 4.5 Mocks

**Section Déploiement, nominal**

```text
DÉPLOIEMENT
weebo-portail       Synced · Healthy   v0.6.0 (chart)    en retard : 1 version plus récente (v0.7.0)
                    déployée le 30/11 à 19:40            Comparer v0.6.0…main sur la forge ↗   Argo CD ↗
weebo-portail-dev   Synced · Healthy   a1b2c3d (commit)  à jour
                    déployée le 03/12 à 10:58            Argo CD ↗
```

Décide : la version et l'état en mots ; « (chart) », « (image) » ou
« (commit) » dit d'où vient la version ; le lien de comparaison n'apparaît
qu'en retard. Un commit est montré sur 7 caractères, jamais comparé sur 7.

**Non comparable, épinglée, plusieurs versions, état inconnu**

```text
weebo-notify        Synced · Healthy    non comparable : aucune source ni artefact de ce projet
cache               Synced · Healthy    3f2a9c1 (commit)  épinglée sur v2.1.0 · en retard
api                 OutOfSync · Healthy v1.4.0 (image)    plusieurs versions dans cette Application
worker              Synced · Healthy    v2.0.1 (image)    état inconnu : forge injoignable à la dernière lecture
```

**weebo-si (composant d'administration)**

```text
DÉPLOIEMENT
forgejo             OutOfSync · Healthy  3f2a9c1 (commit) en retard sur develop
                    déployée le 02/12 à 23:10            Comparer 3f2a9c1…develop sur la forge ↗   Argo CD ↗
…                   (32 Applications)
et 2 autres Applications, toutes à jour.
```

**Fiche de brique**

```text
forgejo · brique
Synced · Healthy · 3f2a9c1 déployée le 02/12 à 23:10
Déployée par weebo-si (develop) : en retard   → fiche de weebo-si
```

**Onglet Exploitation, « Ce qui a changé »** : voir §1. Variantes :

```text
CE QUI A CHANGÉ
Déployé · v0.7.0 (release de la forge : pas de CHANGELOG.md à ce commit)
  …
```

```text
CE QUI A CHANGÉ · weebo-portail-dev
Contient [v0.7.0] - 2026-11-30 et les commits qui suivent (a1b2c3d)
  …
Rien d'autre au changelog ; des commits non publiés peuvent attendre.
Comparer a1b2c3d…main sur la forge ↗
```

```text
CE QUI A CHANGÉ
Aucun changelog : pas de CHANGELOG.md à 3f2a9c1.
Comparer 3f2a9c1…develop sur la forge ↗
```

```text
CE QUI A CHANGÉ
Réservé : cette dimension n'est lisible que par l'équipe propriétaire et ceux qu'elle autorise.
```

**Page Déploiements**

```text
DÉPLOIEMENTS                 Team [toutes ▾]   [x] en retard seulement      4 en retard · 12 non comparables · 71 Applications
Application        Composant           Team         Version            État                    Déployée le
weebo-portail      weebo-portail       weebo        v0.6.0             en retard (1 version)   30/11 19:40
forgejo            forgejo · brique    plateforme   3f2a9c1            en retard sur develop   02/12 23:10
```

Décide : une ligne par Application ; l'état en mots et en tri, jamais par
la seule couleur ; les comptes en tête sont une région `status` (comme le
filtre de la RFC 0013).

---

## 5. Architecture

```mermaid
flowchart TD
    L["ArgoApplications.list()<br/>(existant, + history, sync.revision, images, chart, targetRevision)"] --> R["deploy : version, état, choix des 32"]
    H["Forge.head / tags (au rythme de la forge)"] --> R
    R -->|"facettes"| C["Component.status"]
    R -->|"commits déployés"| CH["boucle par projet : CHANGELOG.md / release"]
    CH -->|"OperationsWant"| O["sweep_operations (seul écrivain)"]
    O --> X["CatalogOperations"]
    L --> B["sync_bricks : revision, deployedAt, deployedFrom"]
    B --> RS["Resource"]
```

**Invariants**

- Chaque objet garde **un seul écrivain** : les facettes par la passe des
  projets, `changes` par `sweep_operations` (avec liens et alertes), les
  briques par `sync_bricks` [R6].
- Aucun champ par passe : deux passes sans déploiement n'écrivent rien
  (`resourceVersion` inchangé).
- Le contrôle `argocd` ne dépend pas du choix des 32 facettes.

---

## 6. Detailed design

### 6.1 `domain`

- `deploy.rs` : `deployed(app, project, tags) -> Deployed` (les deux
  chemins, pur), `state(...)`, `compare_url(forge_web, slug, a, b)`,
  `select_facets(...) -> (Vec<Facet>, FacetsOmitted)` ; `argocd_check`
  appelé sur toutes les facettes avant `select_facets`.
- `changes.rs` (nouveau) : `sections(text)`, `pending(head, deployed)`,
  `clean(text)` (§4.2, nettoyage). Cible de fuzz `changelog_sections`.
- `ApplicationView` gagne `history_revisions`, `deployed_at`,
  `sync_revisions`, `sources` (`repo_url`, `chart`, `target_revision`) et
  `images`, bornés à la lecture.
- Ordre semver : `semver` 1.0.28, déjà au `Cargo.lock` (§8).

### 6.2 `application`, `adapters-outbound`, `catalog-api`

- Port `Forge` : `tags(slug) -> TagPage` (`(tag, commit)` réduits, page
  pleine ou non) et `release(slug, tag) -> Option<String>` (64 Kio). Trois
  adaptateurs sur `ReadHttp` (10 s, sans redirection [R7]) :
  GitHub `GET /repos/{o}/{r}/tags?per_page=100`,
  `GET /repos/{o}/{r}/releases/tags/{tag}` ;
  Forgejo `GET /api/v1/repos/{o}/{r}/tags?limit=50`,
  `GET /api/v1/repos/{o}/{r}/releases/tags/{tag}` ;
  GitLab `GET /api/v4/projects/{id}/repository/tags?per_page=100`,
  `GET /api/v4/projects/{id}/releases/{tag}`.
  Le tag n'entre dans un chemin qu'après le motif du §4.2, ajouté comme
  **un segment** encodé, jamais par `format!` dans `set_path` (T9).
- **Cache des tags** : la réponse brute (35 Kio pour 100 tags chez GitHub)
  dépasse `MAX_KEPT` (16 Kio) et ne serait jamais servie par un `304`
  [R7] ; l'adaptateur garde la **liste réduite** `(tag, commit)` avec son
  ETag. Réponse lue ≤ 2 Mio (GitLab joint messages et releases).
- La boucle par projet ne lit les tags que pour un projet dont une
  Application passe au chemin 2, au rythme de sa forge (`poll.due`,
  `blocked_until`) ; nouvel ensemble `tags_used` dans `Poll`.
- `catalog-api` : champs du §4.4 avec leurs bornes `schemars` ; `task
  crdgen` ; sondes du §4.3.
- `public_copy` de `CatalogOperations` réécrit en liste explicite de
  champs.
- `sync_bricks` remplit `revision`, `deployedAt`, `deployedFrom` depuis
  `ApplicationView` quand le drapeau du CRD est vrai : aucun appel de
  forge dans la passe Argo CD.

### 6.3 `portal-http` et `ui`

- `ProjectSummary.repoKeys` et `deploy[]`, tirés du `Component` déjà lu.
- Section Déploiement de `ProjectCard.vue` : version, état, date
  (`formatDate`), lien de comparaison, « et N autres ».
- `OperationsTab.vue` : section « Ce qui a changé » après les alertes.
- Fiche de brique : ligne « Déployée par », résolue dans le navigateur.
- `DeploymentsPage.vue` (nouvelle), entrée « Déploiements » de la baie,
  route dans `route.ts` (`parseRoute`, `hrefOf`).

### 6.P Proof against a real client

Client : Google Chrome sur `portal.weebo.poc`, opérateur réel, Argo CD de
weebo-si ; comptes `max` (team weebo) et `bob` (autre team, sans partage).

0. **Portes, avant la phase 1** :
   - `kubectl get application -n argocd forgejo -o jsonpath=…` rend
     `status.history[-1].revision`, `deployedAt`, `status.sync.status`,
     `status.sync.revision`, `spec.source.repoURL` ; on note le `repoURL`
     réel de weebo-si (attendu : `https://git.batleforc.fr/batleforc/weebo-si`,
     [R2]) ;
   - pousser sur `develop` un commit hors des chemins d'une Application :
     elle reste `Synced` et son `sync.revision` avance (sinon revoir
     l'état du chemin 1) ;
   - `weebo-portail` : `history[-1].source.targetRevision` rend la version
     du chart (`history[-1].revision` est un condensat OCI) ;
   - une Application multi-source rend `revisions` alignées sur
     `spec.sources` ;
   - la première page de tags de GitHub et de Forgejo contient le tag le
     plus récent de weebo-portail ;
   - le nombre d'Applications de weebo-si (`kubectl get applications -n
     argocd --no-headers | wc -l`).
   Une porte fausse : revoir le §4.2 avant d'écrire le code.

   **Constaté le 2026-12-03** (cluster de weebo-si, lecture seule, [R14]) :

   | Porte | Résultat |
   | --- | --- |
   | `repoURL` de weebo-si | `https://git.batleforc.fr/batleforc/weebo-si`, `targetRevision: develop` (Application `forgejo`) ; Forgejo 16.0.6, dépôt public, branche par défaut `develop`, aucun tag |
   | version et date | `forgejo` : `history[-1].revision` = `sync.revision` = `5129c0c`, `deployedAt` 2026-12-03T10:52:10Z, `Synced` ; 10 éléments d'historique |
   | `sync.revision` avance sans déploiement | **vrai** : 10 Applications `Synced` dont `sync.revision` (`5129c0c`) devance `history[-1].revision` (`auth` : `c344ff9`, `che` : `8ae730c`…) ; la règle d'état du §4.2 tient, la version montrée doit venir de l'historique |
   | chart de weebo-portail | **faux tel qu'écrit** : `history[-1].revision` = `sha256:050db5e…` (condensat OCI) ; la version est `history[-1].source.targetRevision` (`0.3.0`) ; `spec` demande `0.4.0`, `OutOfSync` ; images `ghcr.io/batleforc/weebo-portail:0.3.0` et `…/weebo-portail-operator:0.3.0`. §4.2 corrigé |
   | multi-source | une seule (`weebo-si-endpoint-gateway`) : 2 sources, `sync.revisions` et `history[-1].revisions` de longueur 2 |
   | tags | GitHub, weebo-portail : 8 tags, le plus récent d'abord (`v0.7.0`, `v0.6.0`…) ; Forgejo du miroir : à constater après sa création |
   | nombre | **71** Applications, dont **34** lisent weebo-si ; les autres lisent des charts tiers, les dépôts de déclaration (`weebo/platform`, `mobile/platform`) et des dépôts GitHub ; une Application sans historique (`team-mobile`) |
1. `Component weebo-si` posé : sa fiche liste ses Applications avec
   `3f2a9c1 (commit)` ; un commit poussé sur `develop` sous les chemins
   d'une Application, sans synchronisation → « en retard sur develop » et
   un lien de comparaison qui ouvre la bonne page. Deux passes sans
   changement ne réécrivent pas le `Component`.
2. weebo-portail déployé par le chart `0.6.0` avec `v0.7.0` publiée →
   « v0.6.0 (chart), en retard : 1 version plus récente ».
3. L'onglet Exploitation de weebo-portail montre la section `v0.6.0` du
   `CHANGELOG.md` et `v0.7.0` en attente, liens réduits à leur texte.
4. La fiche de la brique `forgejo` dit « Déployée par weebo-si » pour
   `max` ; pour `bob`, qui ne liste pas weebo-si, la ligne n'apparaît pas.
5. **Refus** : `bob` ouvre l'onglet Exploitation de weebo-portail : texte
   « Réservé » ; la réponse capturée n'a aucun champ `changes`.
6. **Refus** : un projet public dont le dépôt est privé : sa copie dans
   `catalog-public` n'a pas de champ `changes`.
7. **Refus** : une section de changelog contenant `<script>`, une séquence
   ANSI, un caractère bidi et 10 Kio de texte s'affiche en texte, sans
   les caractères, coupée à 4 Kio.
8. La page Déploiements de `max` compte les Applications relevées en
   porte 0 ; « en retard seulement » ne garde que les lignes en retard ; le
   lecteur d'écran annonce le nouveau compte.

**Deliberately untouched** : les droits du portail et de l'opérateur sur
l'apiserver ; `ValidatingAdmissionPolicy catalog-operator-grants` ; la
règle de valeur du contrôle `argocd` (seul son ensemble d'entrée change :
toutes les Applications, plus les 32 gardées) ; les liens et alertes de
l'onglet Exploitation.

---

## 7. Security

**Rating:** medium — aucun droit ni surface entrante nouveaux, mais du
texte venu des dépôts et d'Argo CD est affiché, des noms venus d'eux
entrent dans des chemins de requête, et deux lectures de forge s'ajoutent.

### 7.1 Threat model

```mermaid
flowchart LR
    A["Applications Argo CD (auteurs de weebo-si, RBAC d'Argo CD)"] -- "B1 : liste existante" --> O["opérateur"]
    F["forge (CHANGELOG.md, releases, tags : auteurs du dépôt)"] -- "B2 : GET, jeton de lecture" --> O
    O -- "B3 : status bornés" --> K["apiserver"]
    K -- "B4 : jeton de la personne" --> P["portail"] --> U["navigateur"]
```

Entrées non fiables : tout champ d'Application, tout nom de tag, de
branche ou d'image, tout fichier et toute release d'un dépôt.

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Injection : changelog ou release hostile (script, ANSI, bidi, séparateurs) | B2 | nettoyage du §4.2 (`\n` seul gardé, contrôles, Cf, U+2028/2029), texte seulement (`vue/no-v-html` [R12]), bornes ; tests `changelog_is_text`, `changelog_keeps_lines_drops_ansi_and_separators`, `changelog_is_bounded`, fuzz `changelog_sections` | un texte trompeur reste lisible comme texte (accepté : c'est le dépôt du projet) |
| T2 | Divulgation : changelog d'un dépôt privé dans la copie publique | B3 | status public en liste explicite ; `changes` seulement si la location est lue **ce tour** `public` ; tests `private_changelog_never_public` (au niveau de `public_copy`), `unknown_or_kept_visibility_drops_changes` | aucun |
| T3 | Divulgation : changelog lu avec le jeton de l'opérateur, montré à qui ne lit pas le dépôt sur la forge | B4 | droits de `tabs.operations`, comme le Build (RFC 0008) ; test `changes_follow_operations_rights` | les droits du catalogue décident, pas ceux de la forge (accepté depuis la RFC 0008) |
| T4 | Falsification : une Application rattachée par URL (sans contrôle de namespace, [R1]) choisit la version montrée, les facettes gardées ou le changelog | B1 | rédacteurs d'Applications revus (weebo-si) ou admins d'Argo CD ; contrôle `argocd` sur toutes les Applications ; 4 refs suivies, 4 commits de changelog ; chemin 2 : nom lié au projet, tag semver présent dans son dépôt ; jamais « à faire » ; tests `foreign_degraded_apps_do_not_change_the_check`, `tracked_refs_are_bounded`, `foreign_image_with_same_tag_is_not_deployed` | un rédacteur d'Application peut pousser hors des 32 les facettes d'un projet qu'il cible (accepté : rédacteur de confiance, information seulement) |
| T5 | Injection : lien de comparaison détourné | B1, B2 | hôte de la **forge configurée**, `Slug`, refs aux motifs ou pas de lien, segments encodés, `@` refusé ; test `compare_url_never_leaves_the_forge` (hôte étranger, URL avec identifiants, branche avec `/`) | aucun |
| T6 | Déni de service : tags, releases, gros changelog, réécritures, caches | B2, B3 | au rythme de la forge ; liste de tags réduite sous ETag ; 2 Mio par liste ; 256 Kio analysés ; caches réduits aux clés de la passe ; ni `reconciledAt` ni `operationState` ; tests `two_passes_write_once`, `tags_page_is_conditional_after_first_read`, `changelog_cache_keeps_only_current_commits` | le premier tour après un redémarrage relit tout (comme les fichiers aujourd'hui) |
| T7 | Divulgation : `deployedFrom` et `revision` d'une brique publique nomment un dépôt de déploiement et sa révision | B3 | `repo_key` seulement, sans identifiants ; résolu dans le navigateur contre la liste de la personne ; test `deployed_from_has_no_credentials` | toute brique `visibility: public` expose le dépôt de son Application et sa révision à tout compte connecté (accepté ; à dire dans `docs/deploiements.md`) |
| T8 | Divulgation : la page Déploiements montre plus que la personne ne lit | B4 | aucune donnée nouvelle : la page assemble des listes déjà lues avec son jeton ; test `deployments_page_uses_listed_objects_only` | aucun |
| T9 | Falsification : un nom de tag ou de branche encodé (`%2e%2e/…`) fait lire un autre dépôt avec le jeton de l'opérateur | B2 | tag au motif du §4.2, branche par `branch_ok` [R7], ajoutés comme segment par `path_segments_mut().push` ; tests `encoded_dot_tag_never_reads_another_repo`, `tracked_branch_must_be_branch_ok` | aucun |
| T10 | Divulgation : la copie publique d'un `Component` public dont le dépôt est privé montre `trackedRef`, `newerTags`, `compareUrl` | B3 | même exposition que `LocationStatus.head` aujourd'hui ; `compareUrl` mène à la forge, qui refuse sans droit | accepté (déjà le cas de `head`) |

### 7.2 Authentication and authorisation

Aucun droit nouveau. Versions et dates sont dans le `Component` : qui lit le
projet les lit, comme `sync` et `health`. Le changelog suit
`tabs.operations`. Le jeton de forge de l'opérateur reste en lecture
(T11 de la RFC 0007) ; les nouvelles routes sont des `GET`, sur le dépôt
d'une location confirmée seulement (T9).

### 7.3 Input handling and injection

Champs d'Application lus par pointeur, bornés, motifs du §4.2. Tags et
release : JSON borné, champs inconnus ignorés. Le changelog subit le seul
nettoyage du §4.2 ; aucun lien n'en est extrait, aucune URL construite
depuis lui. Aucun nom venu d'une forge ou d'Argo CD n'entre dans un chemin
sans motif et encodage (T9).

### 7.4 Secrets and cryptography

Aucun secret nouveau : les jetons de forge existants.

### 7.5 Abuse and resource exhaustion

Par projet, à chaque passe où sa forge est due : une liste de tags (servie
par `304` après la première lecture, la liste réduite étant gardée), au
plus 4 têtes de refs suivies, au plus 8 lectures de `CHANGELOG.md` (4
commits × 2) et 4 releases **la première fois** ; ensuite seulement ce qui
a changé (un nouveau commit en tête relit un fichier).

---

## 8. Supply chain

Aucune dépendance nouvelle dans `Cargo.lock` : `semver` 1.0.28 y est déjà
(transitif) et devient une dépendance directe de `domain`. `task audit` à
relancer après cet ajout direct.

---

## 9. Data and privacy

| Data | Personal? | Where stored | Retention | Who can read it | Leaves the instance? |
| --- | --- | --- | --- | --- | --- |
| révision, date de déploiement, version, état | non | `Component.status.facets`, `Resource.spec` | remplacé à chaque déploiement | qui lit le projet ou la brique | non |
| changelog et release | une ligne cocogitto nomme l'auteur d'un commit | `CatalogOperations.status` | tant que le commit est déployé | qui lit l'onglet Exploitation | non |

---

## 10. Operability

### 10.1 Observability

- `catalog_deployments{state}` (jauge : `up_to_date`, `behind`,
  `not_comparable`, `unknown`).
- `catalog_changelog_reads_total{result}` (`read`, `cached`, `absent`,
  `unreadable`).
- Journal `debug` par chemin retenu ; `warn` quand une page de tags est
  pleine sans le tag cherché.

### 10.2 Failure modes

| Failure | Detected by | Behaviour | Recovery |
| --- | --- | --- | --- |
| forge muette | erreur de lecture | `Unknown`, valeur précédente gardée | la forge revient |
| `404` sur la tête d'une ref suivie | lecture | ref traitée comme tag (« épinglée ») ; **pas** une panne de forge | — |
| tag déployé au-delà de la première page | page pleine sans le tag | `NotComparable` (`TagNotFound`), `warn` (décision 10) | — |
| Application jamais synchronisée | `history` vide | `deployedAt` absent, « jamais déployée » | — |
| CRD ancien | sondes du §4.3 | feature de version éteinte, `error` | appliquer `deploy/crd` |
| changelog illisible | lecture | condition `ChangelogUnreadable` | corriger le fichier |
| un champ hors borne refusé par l'apiserver | écriture | tout le status du `CatalogOperations` refusé, liens et alertes compris | test envtest `max_size_operations_is_accepted` |

### 10.3 Performance and capacity

`Component` : ~300 octets de plus par facette, 32 au plus (≈ 10 Kio).
`CatalogOperations` : 4 changements, 2 Kio par section ; le pire mesuré
en phase 3 pèse 229 Kio (147 Kio de `changes`, échappement JSON compris),
accepté par l'apiserver (§18). Les caches de l'opérateur (refs, tags,
changelogs, releases) ne gardent que ce qu'une passe a lu, et restent tels
quels quand Argo CD n'a pas répondu.

---

## 11. Other concerns

- **Accessibility** : l'état en mots, jamais la seule couleur ; tableau de
  la page avec `scope="col"` et `aria-sort` comme `ProjectsTable.vue` ;
  comptes en région `status` ; « (nouvel onglet) » sur les liens externes.
- **Internationalisation** : le changelog reste dans sa langue.
- **Documentation** : `docs/deploiements.md` (nouveau) : les deux chemins,
  la convention de nom d'artefact et de tag semver, `CHANGELOG.md` et ses
  sections, ce que weebo-si déclare, ce qu'une brique publique expose (T7).
- **Écoconception** : rien n'est lu par le navigateur en plus.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Commit seul | weebo-portail, déployé par chart, serait « non comparable » |
| Image seule | rien pour weebo-si ni pour un projet déployé par son chart |
| `status.sync.revision` comme version déployée | c'est la révision comparée : déjà la nouvelle tête sur une Application `OutOfSync` [R9] |
| `history[-1].revision` seul pour l'état | un commit hors des chemins d'une Application (`manifest-generate-paths`) la dirait en retard à tort |
| Le portail lit les forges à l'affichage | droit et sortie nouveaux sur le portail, contre la RFC 0007 |
| Nombre de commits de retard (API compare) | une route de plus par forge ; le lien suffit (décision 6) |
| Le changelog dans le `Component` ou `CatalogBuild` | l'exploitant le veut sous `tabs.operations` (décision 3) |
| Construire le changelog dans `sweep_operations` | elle n'a ni forge, ni facettes, ni locations [R6] |
| Une annotation `catalog.weebo.io/image` | une convention de plus ; le nom suffit d'abord (décision 9) |
| `reconciledAt` comme « dernière synchro » | réécrit chaque objet toutes les trois minutes |

---

## 13. Rollout and compatibility

- **Défaut** : versions allumées avec `[features.argocd]` ; `changelog =
  true` avec `[features.operations]`.
- **Ordre** : phase 0 dans weebo-si (forge, `Component`, label) ; CRD
  (`deploy/crd`) avant l'image, **Helm n'actualise jamais `crds/`**.
- **Migration** : champs ajoutés, facultatifs ; un portail ancien les
  ignore. Le choix des 32 facettes change, pas leur forme ; le contrôle
  `argocd` peut changer pour un projet de plus de 32 Applications (il voit
  désormais toutes les siennes).
- **Rollback** : image et chart ensemble ; l'ancienne version réécrit les
  status entiers et retire les champs.

---

## 14. Test plan

- **Unit** (`deploy.rs`) : chemin 1 (branche par défaut, autre branche,
  `404` = épinglée sans panne de forge, hexadécimal, 4 refs au plus, état
  par `sync.status` et `sync.revision`) ; chemin 2 (image, chart, `tag` et
  `v<tag>`, nom étranger, digest seul, `latest` ignoré, préversion hors de
  `newerTags`, `mixed`) ; causes de `NotComparable` ; `select_facets`
  (ordre total, facettes d'objets, `facetsOmitted`) ; contrôle `argocd`
  identique quelle que soit la sélection ; `compare_url` des trois forges.
- **Unit** (`changes.rs`) : sections cocogitto et Keep a Changelog,
  `Unreleased`, `- - -`, titres en double, nettoyage, bornes.
- **Unit** (`application`) : `two_passes_write_once`,
  `changelog_read_once_per_commit`, `changelog_cache_keeps_only_current_commits`,
  release à défaut, copie publique en liste explicite.
- **Adaptateurs** : tags (réduction, ETag, 2 Mio) et release contre les
  faux de `testkit` pour les trois forges ; `ArgoApplications` contre une
  Application enregistrée (simple, multi-source, chart).
- **Integration** (envtest) : CRD ancien (sondes), feature éteinte ;
  `max_size_operations_is_accepted`.
- **UI** (Vitest) : section Déploiement, « Ce qui a changé », page
  Déploiements (filtre, tri, dédoublonnage, compte annoncé), « Déployée
  par » absent pour qui ne liste pas le projet.
- **Security** : T1 `changelog_is_text`,
  `changelog_keeps_lines_drops_ansi_and_separators`, `changelog_is_bounded`,
  fuzz `changelog_sections` ; T2 `private_changelog_never_public`,
  `unknown_or_kept_visibility_drops_changes` ; T3
  `changes_follow_operations_rights` ; T4
  `foreign_degraded_apps_do_not_change_the_check`, `tracked_refs_are_bounded`,
  `foreign_image_with_same_tag_is_not_deployed` ; T5
  `compare_url_never_leaves_the_forge` ; T6 `two_passes_write_once`,
  `tags_page_is_conditional_after_first_read`,
  `changelog_cache_keeps_only_current_commits` ; T7
  `deployed_from_has_no_credentials` ; T8
  `deployments_page_uses_listed_objects_only` ; T9
  `encoded_dot_tag_never_reads_another_repo`, `tracked_branch_must_be_branch_ok`.
- **Proof** : §6.P. **Audit** : `task audit` vert.

---

## 15. Decisions and open questions

### Resolved

| # | Question | Decision |
| --- | --- | --- |
| 1 | Que comparer comme « déployé » ? | **Commit d'abord, artefact ensuite** ; sinon « non comparable » [R8]. L'artefact comprend le chart du projet (décision 15). |
| 2 | Périmètre | **Les trois sujets** : ce qui a changé, weebo-si composant d'administration, page Déploiements [R8]. |
| 3 | Où garder le changelog | **`CatalogOperations`**, sous `tabs.operations` [R8]. Version et date dans le `Component`. |
| 4 | Source du changelog | **`CHANGELOG.md` à la révision déployée d'abord, la release sinon** [R3]. |
| 5 | Version montrée et date | **Le dernier élément de `status.history`** (révision et `deployedAt`) ; l'état vient de `sync.status` et `sync.revision` [R9]. |
| 6 | Combien de commits de retard ? | **Pas compté** : un lien construit, jamais appelé. |
| 7 | weebo-si au catalogue comment ? | **Un `Component` ordinaire**, déclaré par la team weebo ; ses briques le désignent par `deployedFrom`, résolu dans le navigateur. |
| 8 | « En retard » est-il un contrôle ? | **Non : information seulement** [R10]. |
| 9 | Quels artefacts sont du projet ? | **Dernier segment du nom = dépôt, projet ou `metadata.name`** ; annotation plus tard si trop strict [R10]. |
| 10 | Tag au-delà de la première page | **`NotComparable` (`TagNotFound`) et `warn`** [R10]. |
| 11 | Quel fichier de changelog ? | **`CHANGELOG.md` à la racine seulement** [R10]. |
| 12 | Quels tags sont des versions ? | **Les tags semver seulement** (préversions permises, hors de `newerTags`) : `latest` et consorts ne trompent pas (revue, [R11]). |
| 13 | Le changelog est-il interprété ? | **Le moins possible** : liens Markdown réduits à leur texte, `**`/`__` et `#` retirés, rien d'autre (revue, [R11]). |
| 14 | Sur quelle forge le portail lit-il weebo-si ? (question E de la revue) | **`git.batleforc.fr`, ajoutée comme seconde forge `forgejo`** du portail (`allowedOwners: [batleforc]`, jeton en lecture) : la location est celle qu'Argo CD lit, le chemin 1 marche sans miroir [R13]. |
| 15 | La version du chart du projet est-elle un artefact ? (question F de la revue) | **Oui**, même règle de nom et de tag semver que les images : seul chemin pour weebo-portail, déployé par son chart OCI [R13]. |
| 16 | weebo-portail : App GitHub ou miroir ? | **Un miroir Forgejo** `batleforc-org/weebo-portail` (liste `mirrors` de weebo-si, comme WeeboDevImage), lu par la forge `forgejo` existante : ni App GitHub ni secret ; jusqu'à 8 h de retard sur GitHub, acceptable pour des tags de release. weebo-si, lui, est lu directement sur `git.batleforc.fr` : son miroir aurait 8 h de retard sur ce qu'Argo CD déploie (phase 0, [R14]). |

### Still open

Aucune. Le §6.P.0 est une **porte** : les champs d'Argo CD et le
`repoURL` réel sont constatés sur le cluster avant la phase 1.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 0 | weebo-portail : clé `external` d'une forge `forgejo` (sortie par FQDN) dans le chart. weebo-si : forge `git.batleforc.fr` dans les valeurs du portail (décision 14, après le jeton dans Vault), miroir Forgejo de weebo-portail (décision 16), `Component weebo-si` et `Component weebo-portail` dans `weebo/platform`, label sur l'Application `weebo-portail`. Puis les portes du §6.P.0. |
| 1 | Chemin 1 : champs Argo CD, état, `Facet`, `select_facets` et contrôle sur toutes les Applications, `facetsOmitted`, refs suivies bornées, lien de comparaison, briques (`revision`, `deployedAt`, `deployedFrom`), `ProjectSummary.repoKeys` et `deploy[]`, section Déploiement, fiche de brique. Sondes du CRD. Utile seule : weebo-si et ses briques. |
| 2 | Chemin 2 : `Forge::tags` (trois forges, liste réduite sous ETag), images et chart, semver, `newerTags`, `mixed`. |
| 3 | Changelog : `changes.rs`, boucle par projet, `Forge::release`, `CatalogOperations.changes`, copie publique en liste explicite, section de l'onglet Exploitation, fuzz. |
| 4 | Page Déploiements : page, entrée de la baie, route, filtre, tri, dédoublonnage. |

Chaque phase laisse l'arbre vert ; T4, T5, T7, T9 et T10 arrivent en
phase 1 (T9 pour les branches ; pour les tags en phase 2), T1 à T3 et T6
en phase 3, T8 en phase 4.

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | `crates/domain/src/deploy.rs` (`argocd_facets` : rattachement `by_repo` sans contrôle de namespace, `repo_key`, `argocd_check`), `crates/adapters-outbound/src/lib.rs` (`ArgoApplications::list`), `crates/catalog-api/src/lib.rs` (`Facet`, `MAX_FACETS = 32`, `LocationStatus`) | weebo-portail `b8b7fd5` | §1, §2, §4.2, §7 |
| R2 | weebo-si `develop` : `1.pulu-conf/Taskfile.yaml` (`GIT_REPO: https://git.batleforc.fr/batleforc/weebo-si`, `GIT_BRANCH: develop`), `2.argo/app/templates/*.yaml` (`repoURL: '{{ .Values.repo }}'`, `manifest-generate-paths`), `2.argo/helm/portal/values.yaml` (forge `forgejo` seule, GitHub et GitLab en commentaire ; chart `oci://ghcr.io/batleforc/charts/weebo-portail`), `2.argo/helm/portal/templates/weebo-portail.yaml` (source chart, aucun label), `2.argo/helm/catalog-teams/` (dépôt de déclaration, `AppProject` sans `Application`), `catalog-info.yaml` ; pas de `CHANGELOG.md` | weebo-si `5129c0cf` | §1, §2, §4.1, §4.2, §6.P, §15 |
| R3 | `docs/reprise.md`, « Besoins d'exploitation (SRE) », décision 4 de l'exploitant du 2026-11-30 | 2026-11-30 | §1, §15 |
| R4 | `CHANGELOG.md` de weebo-portail (cocogitto : `## [vX.Y.Z](…) - date`, `- - -`, `(**scope**)`, liens de commit) ; `cog.toml` | weebo-portail `b8b7fd5` | §2, §4.2 |
| R5 | `crates/application/src/components/build.rs` (`Fresh::Kept`) | weebo-portail `b8b7fd5` | §4.2 |
| R6 | `crates/application/src/components.rs` (port `Forge` : `head`, `repo_file` 1 Mio ; `Poll` et ses ensembles `*_used`, `poll.due`, `blocked_until` ; boucle par projet et `public_copy` ; `argocd_check` sur les facettes tronquées), `crates/application/src/components/operations.rs` (`public_copy` par `..clone()`, `sweep_operations` sur `wanted` seul) | weebo-portail `b8b7fd5` | §4.2, §5, §6.2, §12 |
| R7 | `crates/adapters-outbound/src/http.rs` (`ReadHttp::url` par `set_path` et contrôle d'hôte, `branch_ok`, ETag, `MAX_KEPT = 16 Kio`, `MAX_ETAGS`, 10 s, sans redirection) | weebo-portail `b8b7fd5` | §4.2, §6.2, §7 |
| R8 | Décisions de l'exploitant, session du 2026-12-03 (commit puis image ; trois sujets ; changelog dans `CatalogOperations`) | 2026-12-03 | §15 |
| R9 | Argo CD, `Application` : `status.sync.revision` est la révision de la comparaison, `status.history[]` celle de chaque déploiement avec `deployedAt` ; à constater au §6.P.0 | non lu en ligne | §4.2, §12, §15 |
| R10 | Décisions de l'exploitant, session du 2026-12-03 (questions A à D : propositions retenues) ; `crates/domain/src/alerts.rs` (`keep_link`) | 2026-12-03 | §4.2, §15 |
| R11 | Revue du 2026-12-03 (deux relectures indépendantes, code et sécurité) ; `crates/adapters-outbound/src/components.rs` (`crd_knows`, champ de premier niveau de `status`) | 2026-12-03 | §4.3, §15, §18 |
| R12 | `ui/eslint.config.ts` (`vue/no-v-html` en erreur) | weebo-portail `b8b7fd5` | §4.2, §7 |
| R13 | Décisions de l'exploitant après la revue, session du 2026-12-03 (E : forge `git.batleforc.fr` ; F : chart du projet comme artefact) | 2026-12-03 | §15, §16 |
| R14 | Phase 0, 2026-12-03 : `kubectl get applications -n argocd -o json` (71 Applications) et `forgejorepositories -n forgejo` (`mirror-weebo-si` : `cloneAddr` GitHub, `mirrorInterval: 8h`) en lecture seule ; `GET https://git.batleforc.fr/api/v1/repos/batleforc/weebo-si` (public, `develop`, Forgejo 16.0.6) ; `gh api repos/batleforc/weebo-portail/tags` ; `deploy/charts/weebo-portail/templates/networkpolicy.yaml` (une forge `forgejo` ne sortait que par Traefik) | 2026-12-03 | §4.1, §4.2, §6.P.0, §15, §18 |

---

## 18. Revision after review (2026-12-03)

Deux relectures indépendantes (code et sécurité, [R11]) ont changé la RFC :

- **Phase 0 ajoutée** : weebo-si est lu par Argo CD sur `git.batleforc.fr`,
  que le portail ne connaît pas ; weebo-portail est déployé par son chart
  OCI, sans label ni `Component`. Sans phase 0, rien ne se rattache.
- **Version et état séparés** : la version montrée vient de
  `status.history`, l'état de `sync.status` et `sync.revision` ; la
  première version prenait la révision comparée pour la révision déployée.
- **Chart du projet** au chemin 2 (décision 15), tags **semver** seulement
  (décision 12).
- **Changelog** construit dans la boucle par projet, pas dans
  `sweep_operations` ; « contient » au chemin 1 ; nettoyage précisé
  (décision 13) ; weebo-si n'a pas de `CHANGELOG.md`.
- **Sécurité** : T9 (nom de tag encodé qui ferait lire un autre dépôt),
  T10 (copie publique d'un `Component`) ; T4 corrigé (une team n'écrit pas
  d'Application) ; lien de comparaison sur l'hôte configuré, sans
  réécriture de ref ; copie publique en liste explicite et visibilité lue
  ce tour ; coûts du §7.5 corrigés (liste de tags réduite sous ETag).
- **Facettes** : contrôle `argocd` calculé avant la sélection, ordre total,
  facettes d'objets comptées ; refs suivies bornées à 4, au rythme de la
  forge, `404` qui n'est pas une panne.
- **Détails** : sondes du CRD, `ProjectSummary.repoKeys` et `deploy[]` en
  phase 1, page dédoublonnée, « état inconnu », `route.ts`, section
  Déploiement de `ProjectCard.vue`.

**Phase 0 (2026-12-03, [R14])** : les portes du §6.P.0 ont été jouées en
lecture seule sur le cluster. Deux corrections : la version d'un chart OCI
est le `source.targetRevision` du dernier historique (sa `revision` est un
condensat), et weebo-si compte 34 Applications (71 en tout), pas 61. Une
forge `forgejo` hors du cluster ne pouvait pas sortir (règle Traefik
seule) : clé `external` ajoutée au chart. weebo-portail est lu par un
miroir Forgejo plutôt qu'une App GitHub (décision 16).

**Phase 1 (2026-12-03)** : chemin par commit, état, refs suivies, lien de
comparaison, choix des 32 facettes, champs des briques, sondes du CRD,
`ProjectSummary.repoKeys` et `deploy[]`, section Déploiement, ligne
« Déployée par », jauge `catalog_deployments`, `docs/deploiements.md`.
`task lint`, `task test` (154 tests UI), `task chart:test` et `task
openapi:lint` passent. Écarts avec le texte ci-dessus :

- **Encodage du lien** : sans dépendance nouvelle, pas de
  `path_segments_mut()` ; `/` d'une branche est encodé `%2F` à la main, et
  `@ ? # % \` refusés. Les refs ne contiennent que `[A-Za-z0-9._/-]`
  (`branch_ok`, déplacé dans `domain::slug`), donc le résultat est le même.
- **Cause `RefInvalid`** (« révision suivie illisible ») : un
  `targetRevision` ni hexadécimal ni `branch_ok` n'avait pas de cause.
- **`facetsOmitted` dans `ProjectSummary`** : la règle d'état d'une brique
  omise en a besoin dans le navigateur.
- **`pinned`** n'est envoyé que s'il est vrai.
- **`Unknown`** garde la ref suivie et `pinned` précédents ; la révision et
  la date restent celles du dernier historique.
- **Borne de 4 refs** : seules les branches lues comptent ; la branche par
  défaut et un commit épinglé n'appellent rien.
- **Couleur** : l'état est dit en mots, avec la teinte cuivre du reste de
  l'interface (précédent existant).
- **Jeux d'essai Argo CD** (`crates/testkit/fixtures/argocd/`) : écrits
  d'après les constats du §6.P.0, comparés en forme aux Applications
  réelles (`forgejo`, `weebo-portail`, `weebo-si-endpoint-gateway`).
- La cible de fuzz `descriptor` n'a pas été compilée (nightly) : seuls ses
  littéraux de structure ont suivi.

**Phase 2 (2026-12-03)** : chemin par artefact (images et chart), lecture
des tags sur les trois forges (liste réduite gardée sous ETag), semver,
`newerTags`, `mixed`. Sur le jeu d'essai tiré du cluster, weebo-portail
donne « v0.3.0 (chart), en retard : 4 versions plus récentes (v0.7.0) ».
Mêmes vérifications vertes (156 tests UI). Écarts :

- **Les phases 1 et 2 partent dans la même release** : les nouveaux champs
  imbriqués des facettes n'ont pas de sonde du CRD ; un opérateur de
  phase 2 sur un CRD de phase 1 les verrait élagués et réécrirait le
  `Component` à chaque passe.
- `tag_ok` refuse aussi `..` (git l'interdit dans un nom de ref) ;
  `newerTags` est borné à 16 (« au moins 16 ») ; une liste de tags de plus
  de 2 Mio vaut une page pleine sans tag (`TagNotFound`, `warn`).
- Noms comparés sans la casse (`WeeboDevImage` contre une image en
  minuscules) ; un `repoURL` `oci://` sans champ `chart` donne le nom du
  chart (source OCI native d'Argo CD).
- `deployed {tag, commit}` n'est rempli qu'au chemin 2 ; au chemin 1,
  `revision` reste celui de la phase 1. `trackedRef` vaut la branche par
  défaut au chemin 2 (lien « v0.3.0…main »).
- `mixed` compte tous les artefacts semver du projet, trouvés ou non dans
  la page ; les tags sont lus sur la première location confirmée.
- La ligne « Déployée par » d'une brique ne vaut que pour le chemin 1 :
  une Application du chemin 2 n'a pas de `deployedFrom`.

**Phase 3 (2026-12-03)** : changelog (`changes.rs` du domaine et de la
passe), `Forge::release` sur les trois forges (tag ajouté en un seul
segment encodé après `tag_ok` : `encoded_dot_tag_never_reads_another_repo`
montre qu'aucune requête ne part), copie publique en liste explicite,
section « Ce qui a changé », cible de fuzz `changelog_sections` (155 717
exécutions en 46 s, aucun plantage). Mêmes vérifications vertes (161 tests
UI, envtest compris). Écarts :

- **Taille** : le `CatalogOperations` le plus gros (tout au maximum,
  échappement JSON le pire) pèse 229 Kio, dont 147 Kio de `changes`,
  accepté par l'apiserver ; à 4 Kio par section le texte seul dépassait
  64 Kio : **2 Kio par section** (§10.3), pas 4 (§4.2). Le §6.P.7 vaut
  avec 2 Kio.
- `changes[]` porte aussi `commit`, `trackedRef` et `compareUrl` (les
  maquettes du §4.5 en ont besoin) ; `source` absent veut dire « aucun
  changelog ».
- Un changelog est lu dès qu'un commit déployé est nouveau (manque du
  cache), comme les fichiers de technologies, pas seulement quand la forge
  est due ; `blocked_until` est respecté.
- Une facette gardée « état inconnu », ou une lecture en échec, garde
  tout le `changes` précédent ; sa copie publique ne le reprend pas.
  `changeConditions` n'entre jamais dans la copie publique.
- Sans fichier au commit déployé, rien n'attend au chemin 1, la release
  seule au chemin 2 ; un fichier illisible en tête pose la condition mais
  garde la section déployée.
- **ANSI** : seul ESC est retiré ; le reste d'une séquence (`[31m`)
  reste du texte, sans effet.
- Une release de plus de 64 Kio, ou un `403`, vaut « pas de release ».

**Phase 4 (2026-12-03)** : page Déploiements (`DeploymentsPage.vue`,
`deployments.ts`, filtre de team partagé `TeamSelect.vue`), lien depuis la
fiche de projet et de brique. Vérifications vertes (`task lint`,
`task test`, 173 tests UI). Écarts :

- La colonne État ne dit que « en retard » (le mot), pas le nombre de
  commits ; `aria-sort` sur l'en-tête trié, une flèche sur chaque en-tête.
- Une brique sans `deployedFrom` prend l'état de la facette du même nom
  d'un projet listé, s'il y en a une.
- Une facette sans état se lit « non comparé » et se trie avec « à jour ».
- Les comptes suivent le filtre de team ; « en retard seulement » ajoute
  « · N affichées ».
- Ce que la page ne liste pas, elle le dit sans le compter : projets
  au-delà de 5 pages, briques au-delà de 5 pages, Applications au-delà
  des 32 d'un projet (`facetsOmitted`, selon le filtre de team).
- Une Application facette de deux projets listés, ou brique et facette,
  n'a qu'une ligne, au premier qui la nomme : le filtre de l'autre team
  ne la montre pas (une Application, une ligne).
- Tri décroissant sur la clé seule : « jamais » reste en bas, les noms
  de A à Z ; versions et noms triés par nombre (v0.9.0 avant v0.10.0).
- Revue accessibilité : le lien « Comparer » commence par son texte
  visible (RGAA 6.1) ; légende du tableau avec le tri courant ; zone de
  défilement nommée et atteignable au clavier ; listes `ul` pour les
  changements ; « — » doublé d'un texte masqué « aucune version ».
- Revue écoconception : les quatre caches de déploiement ne sont plus
  vidés quand Argo CD n'est pas lu (`caches_kept_while_argocd_unread`), y
  compris quand une facette « état inconnu » arrête `changes` ; les champs
  `null` de `DeploySummary` ne sont plus envoyés.
