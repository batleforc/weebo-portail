---
title: "RFC 0008 — Catalogue étendu : interfaces, technologies, santé des projets et accès par onglet"
description: "L'opérateur de catalogue écrit pour chaque projet ses technologies, ses interfaces, l'état de sa CI et des contrôles de santé ; le portail les range en cinq onglets, et la team règle par le RBAC qui lit les onglets sensibles"
rfc: 0008
status: Accepted
authors: [batleforc]
created: 2026-11-28
updated: 2026-11-29
decided: 2026-11-29
brick: github.com/batleforc/weebo-portail, 2.argo/helm/portal
supersedes: []
superseded-by: []
---

# RFC 0008 — Catalogue étendu : interfaces, technologies, santé des projets et accès par onglet

| Champ      | Valeur |
| ---------- | ------ |
| Statut     | Accepted (2026-11-29) |
| Court      | Catalogue étendu et santé des projets |
| Tranche    | Ce que la fiche d'un projet montre au-delà de son état dans les briques, d'où ça vient, comment on en tire un jugement, et qui lit quel onglet |
| Auteur     | Max Batleforc |
| Co-auteur  | Claude Fable 5.2 |
| Créée      | 2026-11-28, corps réécrit le 2026-11-29 |
| Remplace   | — |
| Dépend de  | RFC 0007 (Accepted) : sa phase 2 pour commencer, sa phase 3 pour `mirror` et les onglets publics, sa phase 4 pour `objects` (§16) |
| Touche     | dépôt `weebo-portail` (opérateur de catalogue, CRD, portail), `2.argo/helm/portal`, la GitHub App de l'opérateur, `0.docs` |
| Risque     | high (§7) |

> Document de référence (~10 500 mots avec le code) : §1 à §3 et §15
> suffisent pour décider. **Revue finale le 2026-11-29** par six relecteurs :
> ses corrections sont listées en §15, « Revue finale » (V1 à V11).
> **Corps réécrit le 2026-11-29** sur la RFC 0007 réécrite : ce
> que la RFC décide n'a pas changé, mais c'est l'opérateur de catalogue qui
> lit et calcule, et le RBAC de Kubernetes qui sépare les onglets. §15 dit ce
> que cette réécriture a déplacé. Comme les RFC 0007 et 0009, celle-ci est
> transmise au futur dépôt `weebo-portail`.

> **Transmise à ce dépôt le 2026-11-29** (décision Q6 de la RFC 0007) : elle a
> été écrite dans weebo-si, et vit maintenant ici. Les chemins qui commencent
> par `0.docs/`, `0.task/`, `1.pulu-*/`, `2.argo/` ou `2.helm/` désignent le
> dépôt [weebo-si](https://github.com/batleforc/weebo-si) ; les autres
> dépôts cités sont nommés avec leur commit au §17.

---

## 1. Résumé

La RFC 0007 dit où en est un projet dans chaque brique. Celle-ci dit **dans
quel état il est**, et ce qu'il y a à faire. L'opérateur de catalogue lit
trois choses de plus et les écrit dans le cluster :

- les **technologies**, dans `mise.lock`, `mise.toml`, et le
  `Containerfile` / `Dockerfile` du dépôt ;
- la **CI et le lint**, dans les statuts du commit de tête sur la forge ;
- les **interfaces**, déclarées par le kind `API` de Backstage dans le
  `catalog-info.yaml`, et confrontées aux routes du cluster.

De ces faits (les *facettes*), il tire des jugements (les *contrôles*) : la
CI est-elle verte, le langage est-il encore maintenu, l'interface déclarée
est-elle exposée. Le portail range le tout en cinq onglets : Code, Build,
Interfaces, Déploiement, Exploitation.

Deux onglets sont sensibles, Build et Exploitation. Chacun est un **objet
Kubernetes à part**, pour que le droit de le lire se donne séparément : un
projet peut être public alors que sa CI n'est ouverte qu'à une autre team.

La santé informe, elle ne bloque rien, et elle n'a pas de note.

### Avant / après

```text
# RFC 0007
$ kubectl get component weebodevimage -n team-weebo
NAME            READY   OWNER   LOCATIONS        FACETS
weebodevimage   True    weebo   github,forgejo   angos=Ready

# avec cette RFC : trois colonnes de plus, et un objet par onglet sensible
$ kubectl get component,catalogbuild -n team-weebo
NAME                      READY   OWNER   LOCATIONS        FACETS        TODO   WATCH   OK
component/weebodevimage   True    weebo   github,forgejo   angos=Ready   1      1       4
NAME                                      HEAD      FAILED   PENDING
catalogbuild/component.weebodevimage      a1b2c3d   1        0

# et dans le portail
weebodevimage                          2 à faire · 1 à surveiller · 5 bons
  [Code] [Build 🔒] [Interfaces] [Déploiement] [Exploitation 🔒]
  À faire       rust 1.84 est en fin de vie depuis plus de 90 jours
  À faire       CI « build » en échec sur main (a1b2c3d)
  À surveiller  node demandé en « latest », absent du mise.lock
```

```mermaid
flowchart LR
    F["forges, cluster,<br/>source de fin de vie"] --> O["opérateur de catalogue"]
    O -- "technologies, interfaces,<br/>déploiement, contrôles" --> C["Component.status"]
    O -- "statuts de CI,<br/>contrôles ci et lint" --> B["CatalogBuild"]
    O -- "lien de supervision" --> X["CatalogOperations"]
    O -- "droits de lecture,<br/>d'après spec.tabs" --> R["RBAC"]
    C --> P["portail,<br/>jeton de l'utilisateur"]
    B --> P
    X --> P
    R -. "décide de ce qui est lu" .-> P
```

Le diagramme montre que chaque onglet sensible a son objet, et que le
portail n'a rien à filtrer : il affiche ce que l'apiserver lui a laissé lire.

---

## 2. Motivation

1. **Les versions dérivent sans que personne le voie.** Le gabarit
   `weebo-base` demande `rust = "latest"` dans son `mise.toml` ; la version
   réelle n'est que dans `mise.lock`. Les `Containerfile` des dépôts locaux
   partent de `rust:1.98`, de `rust:1.100` et, pour l'un, de `rust:latest`
   [R1].
2. **L'état de la CI n'est visible que sur la forge de chaque dépôt.**
3. **Des annotations existent déjà et ne servent à rien.** Le descripteur de
   `dev-cli` porte `endoflife.date/products: rust@1.84` depuis 2025 [R2].
4. **Rien ne relie une route exposée à un projet.** Le cluster a 11
   `IngressRoute` [R1], et aucun descripteur ne dit quelle interface un
   projet offre.
5. **Une team ne peut ouvrir un projet qu'en entier.** Le cas « tout le
   monde voit l'application A, seule la team B voit sa CI » n'a pas de
   réponse dans la RFC 0007.
6. **La liste de ce qu'on veut voir va grandir.** CI, contrat d'interface,
   lint, déploiement, monitoring aujourd'hui, autre chose demain.

---

## 3. Objectifs / non-objectifs

**Objectifs**

- La fiche d'un projet se lit en cinq onglets au plus, toujours dans le
  même ordre.
- Un contrôle dit un état, une raison et un geste à faire.
- Ajouter un contrôle, c'est l'ajouter à l'adaptateur de sa brique, dans
  l'opérateur.
- Les technologies et leurs versions se lisent dans le dépôt, sans saisie.
- Une interface se déclare au format Backstage, et un écart avec ce qui est
  réellement exposé se voit.
- La team propriétaire règle qui lit les onglets sensibles.
- Chaque team a une page de ce qu'elle a à faire.
- Tout cela se lit aussi sans le portail, par `kubectl`.

**Non-objectifs**

- **Une note ou un classement.**
- **Bloquer quoi que ce soit** : ce qui doit être refusé l'est par
  l'admission du cluster (règle P3).
- **Un moteur de règles configurable, ou un CRD par contrôle.**
- **Recopier les logs de CI** : un lien vers la forge, qui applique ses
  droits.
- **L'historique des runs** : seulement les statuts du commit de tête de la
  branche par défaut.
- **L'état du monitoring** : un lien vers ClickStack ; l'état réel est une
  phase à part.
- **Détecter les technologies dans `Cargo.toml`, `package.json`…** : sans
  `mise` ni `Containerfile`, « inconnues ».
- **Le contenu réel des images (SBOM)**.
- **Vérifier qu'une spécification correspond au service déployé, ou
  détecter un changement cassant.**
- **Les kinds Backstage `Domain`, `Location`, `Template`** ; `System` reste
  un champ.
- **Les workspaces Che et leur contrat de plateforme** : ils sont
  personnels, c'est la RFC 0009.
- **Régler séparément les onglets Code, Interfaces et Déploiement** : ils se
  lisent avec le projet (décision R2).

---

## 4. Conception côté utilisateur

### 4.1 Configuration

**La team**, dans l'objet `Component` de son projet :

```yaml
apiVersion: catalog.weebo.io/v1alpha1
kind: Component
metadata:
  name: app-a
  namespace: team-a
spec:
  locations: [{ forge: forgejo, slug: team-a/app-a }]
  visibility: Public
  tabs:
    build:
      visibility: Team
      sharedWith: [b]
```

Comme dans la RFC 0007, `sharedWith` et `spec.owner` portent le **nom** de
la team (`a`, `b`), pas celui de son namespace (`team-a`).

**Le projet**, dans son `catalog-info.yaml`, un second document :

```yaml
apiVersion: backstage.io/v1alpha1
kind: API
metadata:
  name: app-a-api
spec:
  type: openapi
  lifecycle: production
  owner: a
  definition:
    $text: ./docs/openapi.json
```

**L'opérateur**, des flags de plus, tous éteints par défaut :

```toml
[features.technologies]
enabled = true
eol_url = "https://endoflife.date"
eol_refresh = "24h"
eol_max_age = "7d"
eol_grace = "90d"

[features.build]
enabled = true
lint_contexts = ["lint", "clippy", "eslint", "fmt"]

[features.interfaces]
enabled = true

[catalog]
platform_owner_group = "weebo_moderator"
platform_namespace = "catalog-platform"
platform_app_projects = ["infra", "monitoring", "database", "security"]

[features.operations]
enabled = false
dashboard_url = "https://clickstack.weebo.poc/search?service={component}"
```

- `tabs` est optionnel, et n'a que deux clés : `build` et `operations`.
  Toute autre clé est refusée par le schéma.
- Un onglet sensible que la team n'a pas réglé est lu par la team
  propriétaire seule.
- `platform_app_projects` absent ou vide : aucune brique globale n'a
  d'onglet Build. Les noms donnés sont des `AppProject` de weebo-si [R13].
- `eol_url` est le seul hôte externe ajouté, pris dans la configuration.
- `eol_max_age` est l'âge au-delà duquel un relevé de fin de vie ne sert
  plus : un essai quotidien raté ne fait pas basculer tous les projets.
- Le portail n'a aucune configuration nouvelle : il affiche les objets qu'il
  trouve.

### 4.2 Règles de comportement

**Les cinq onglets, et où chacun est écrit**

| Onglet | Ce qu'il montre | Écrit dans | Qui le lit |
| --- | --- | --- | --- |
| Code | emplacements, descripteur, technologies | `Component.status` | qui lit le projet |
| Interfaces | interfaces déclarées, hôtes exposés | `Component.status` | qui lit le projet |
| Déploiement | Argo CD, angos, BatleHub, Authentik | `Component.status` | qui lit le projet |
| Build | statuts du commit de tête : CI, lint | objet `CatalogBuild` | la team propriétaire, puis ce que dit `tabs.build` |
| Exploitation | lien vers ClickStack | objet `CatalogOperations` | la team propriétaire, puis ce que dit `tabs.operations` |

- `CatalogBuild` et `CatalogOperations` désignent leur cible (`spec.target` :
  un `Component` ou une `Resource`) et portent son nom, préfixé par son
  kind (`component.app-a`, `resource.angos`). L'opérateur les crée et les
  supprime avec elle. Ceux d'un projet sont dans le namespace de sa team,
  et lui appartiennent par une référence de propriétaire. Ceux d'une brique
  et les copies publiques sont dans un autre namespace que leur cible : là,
  pas de référence, mais le label et le balayage de la RFC 0007 (§6.2,
  correction V4).
- Un onglet n'existe que si sa source est activée dans l'opérateur.
- **Un onglet n'est jamais plus ouvert que son projet.** `tabs.x.visibility:
  Public` sur un projet `Team` est refusé par le schéma. Une team citée dans
  `tabs.x.sharedWith` sans pouvoir lire le projet n'obtient rien, et l'objet
  porte l'avertissement `TabWiderThanProject`.
- **Une brique a un propriétaire, comme un projet, et c'est lui qui lit ses
  onglets sensibles** (décision R5). Le label `catalog.weebo.io/owner:
  <team>` sur son `Application` nomme la team ; ses onglets sont alors dans
  le namespace de cette team. Sans ce label, la brique est **globale** : son
  propriétaire est le groupe `weebo_moderator`, et ses onglets sont dans
  `catalog-platform`, que seul ce groupe lit.
- Le Build d'une brique est celui du dépôt de son `Application`, s'il est
  sur une forge configurée. Sinon l'onglet n'existe pas.
- **Le label ne suffit pas : le dépôt confirme** (décision V1). Le Build
  d'une brique qui nomme une team n'est lu et écrit que si le
  `catalog-info.yaml` de ce dépôt nomme la même team, par la règle de
  confirmation de la RFC 0007. Sans confirmation, aucun appel de statut
  vers ce dépôt, pas d'onglet, et l'avertissement `OwnerNotConfirmed` sur
  la `Resource`. Qui peut poser un label et un `repoURL` sur une
  `Application` ne fait donc pas lire la CI du dépôt d'un autre.
- Une brique globale n'a pas de team à confirmer : son Build n'est lu que
  si son `Application` appartient à un `AppProject` de la liste
  `platform_app_projects`, que seuls les admins écrivent.

**Facette et contrôle**

- Une **facette** est un fait : « dernier run de `build` : échec ».
- Un **contrôle** est un jugement tiré de facettes : « CI en échec sur
  `main` ».
- Un contrôle a quatre valeurs : **bon**, **à surveiller**, **à faire**,
  **inconnu**. « Inconnu » n'est pas un état de santé : c'est l'absence de
  réponse, et il ne compte jamais comme bon.
- **Un contrôle est écrit dans l'objet de son onglet**, jamais ailleurs.
  `ci` et `lint` ne sont que dans `CatalogBuild`.
- L'opérateur écrit le nom, la valeur et la raison du contrôle. La phrase et
  le geste sont du portail.
- La santé d'un projet est le compte des contrôles que l'on a pu lire.

**Les contrôles de départ**

| Contrôle | Onglet | À faire quand | À surveiller quand |
| --- | --- | --- | --- |
| `mirror` | Code | — | deux emplacements ne sont pas au même commit |
| `runtime-eol` | Code | une version est en fin de vie depuis plus de `eol_grace` | depuis moins de `eol_grace` |
| `runtime-pinned` | Code | — | un outil en `latest` absent du `mise.lock`, ou `FROM …:latest` |
| `api-spec` | Interfaces | une interface déclarée n'a pas de définition lisible | — |
| `api-exposure` | Interfaces | — | le projet déclare une interface et n'expose aucun hôte, ou expose un hôte sans déclarer d'interface |
| `objects` | Déploiement | un objet du projet est `Failed` | un objet est `Unknown` |
| `argocd` | Déploiement | `Degraded` | `OutOfSync` |
| `ci` | Build | un statut est en échec | un statut est en attente |
| `lint` | Build | un statut de lint est en échec | — |

- La liste s'étend avec les adaptateurs (§5.1). Elle n'est pas configurable.
- `api-exposure` juge le projet, pas chaque hôte : une déclaration `API` ne
  nomme aucun hôte, rien ne permet donc de les apparier un à un.
- `runtime-eol` compte le délai **après** la fin de vie. Pour Rust, une
  version sort de maintenance dès que la suivante paraît, toutes les six
  semaines [R8] : sans ce délai, tout projet qui n'est pas sur la dernière
  version serait « à faire » en permanence.
- Un projet sans CI n'a pas de contrôle `ci`. La ligne n'existe pas.
- Un projet non déclaré, ou dont la propriété n'est pas confirmée, n'a aucun
  contrôle : c'est la condition `Ready` de la RFC 0007 qui le dit.

**Technologies**

- Sources, **toutes lues** (correction V4) : `mise.lock` (versions exactes),
  `mise.toml` ou `.mise.toml` (versions demandées, table `[tools]`) [R4], et
  les lignes `FROM` du `Containerfile` et du `Dockerfile` de la racine, sous
  ces deux noms exacts. Chaque technologie est listée avec sa source : la
  version de l'outil de développement et celle de l'image de build sont
  deux faits, qui peuvent diverger (motivation 1).
- Un outil présent dans `mise.lock` et dans `mise.toml` n'apparaît qu'une
  fois, à sa version exacte.
- D'un `FROM`, on garde l'image et son tag (`rust:1.98-slim-bookworm` →
  rust 1.98). On ignore les alias d'étape, `scratch`, et les images sans
  langage connu [R1].
- L'annotation `endoflife.date/products` du descripteur s'ajoute, et
  l'emporte pour le produit qu'elle nomme.
- Seuls les outils qui correspondent à un produit suivi ont un contrôle de
  fin de vie. Les autres sont listés, sans jugement.
- Rien de tout cela : « technologies inconnues ».

**Interfaces**

- Chaque document `kind: API` du descripteur devient une entrée de
  `Component.status.interfaces`, que le portail affiche comme une page
  (décision R1). `spec.type`, `spec.lifecycle` et `spec.owner` sont requis ;
  les types connus sont `openapi`, `asyncapi`, `graphql`, `grpc` [R5].
- `spec.definition` est du texte en ligne, ou `$text` suivi d'un **chemin
  relatif** dans le même dépôt. Un `$text` qui pointe une URL n'est jamais
  téléchargé : il est gardé comme lien, et `api-spec` vaut « inconnu ».
- « Lisible », pour `openapi` : du YAML ou du JSON de moins de 1 Mio, avec
  `openapi`, `info.title` et `paths`. Le contenu de la définition n'est pas
  recopié dans le cluster.
- Observé : les hôtes des `IngressRoute` rattachées au projet par le label
  `catalog.weebo.io/component` (règle de rattachement de la RFC 0007).

**Build**

- Les statuts du commit de tête de la branche par défaut, sur l'emplacement
  qui fait foi : nom, état, date, lien vers le run.
- Sur GitHub, deux lectures : les statuts de commit et les *check runs*, où
  GitHub Actions écrit ses résultats [R6].
- Un statut dont le nom contient un mot de `lint_contexts` est rangé comme
  lint.
- Le lien mène à la forge. Aucun log n'est lu.

**Page « à faire » d'une team**

- Les contrôles « à faire » et « à surveiller » des projets du namespace de
  la team. Seuls ses membres peuvent lister ce namespace : la page n'existe
  pas pour les autres.

### 4.3 Validation

Refusé à l'écriture, par le schéma du CRD (visible dans Argo CD) :

| Condition | Raison |
| --- | --- |
| clé de `tabs` autre que `build` ou `operations` (`tabs` est une table à clés libres dans le schéma, bornée par une règle CEL : un champ inconnu d'un objet typé serait retiré en silence, pas refusé) | une faute de frappe ne doit pas laisser un onglet au défaut |
| `tabs.x.visibility: Public` avec `visibility: Team` | un onglet plus ouvert que son projet |
| plus de 16 teams dans un `sharedWith` | la borne de la RFC 0007 |

Refusé au démarrage de l'opérateur :

| Condition | Raison |
| --- | --- |
| `eol_url` hors `https://` | pas de donnée de fin de vie lue en clair |
| `build` ou `technologies` activé sans aucune forge | la source n'aurait rien à lire |
| `lint_contexts` vide avec `build` activé | le contrôle `lint` ne reconnaîtrait rien, en silence |

Dit par l'état des objets :

| Condition | Comportement | Où |
| --- | --- | --- |
| source de fin de vie injoignable, ou schéma inattendu | `runtime-eol` vaut « inconnu » | le contrôle ; `catalog_eol_up` |
| `mise.toml`, `mise.lock` ou `Containerfile` illisible ou trop gros | ce fichier est ignoré | avertissement `FileUnreadable` sur le `Component` |
| `kind: API` invalide | l'entrée n'est pas créée | avertissement `InterfaceInvalid` |
| `$text` vers une URL, ou hors du dépôt | non téléchargé | `api-spec` « inconnu » |
| `tabs.x.sharedWith` cite une team qui ne lit pas le projet | aucun droit créé pour elle | avertissement `TabWiderThanProject` |
| permission manquante sur la GitHub App (`403` hors quota épuisé, RFC 0007 §4.3) | `CatalogBuild` sans statut | avertissement `ForgePermissionMissing` |
| brique dont le dépôt ne confirme pas la team du label | pas d'onglet Build, aucun appel de statut | avertissement `OwnerNotConfirmed` sur la `Resource` |

Un avertissement est une condition de plus sur l'objet, `Ready` reste vrai,
et son message est en anglais (RFC 0007, §4.2 et §11).

### 4.4 Surface d'API

Le portail relaie, avec le jeton de l'appelant (RFC 0007). En plus :

| Méthode | Chemin | Ce qui est lu | Si l'apiserver refuse |
| --- | --- | --- | --- |
| GET | `/api/v1/components/{namespace}/{name}` | le `Component`, puis une tentative sur son `CatalogBuild` et son `CatalogOperations` | l'onglet est absent de la réponse |
| GET | `/api/v1/components/{namespace}/{name}/build` | le `CatalogBuild` | `404` |
| GET | `/api/v1/teams/{team}/todo` | les `Component` et `CatalogBuild` du namespace de la team | `404` |
| GET | `/api/v1/resources/{namespace}/{name}` | la `Resource`, puis une tentative sur ses `CatalogBuild` et `CatalogOperations`, dans le namespace de sa team ou dans `catalog-platform` | l'onglet est absent de la réponse |

Conformément à H13, le front ne lit rien d'autre.

### 4.5 Maquettes

**Fiche projet — onglet Code, vue par la team propriétaire**

```text
┌ weebodevimage ────────────── Component · service · production ┐
│ Team : weebo   Visibilité : public                            │
│ Santé : 2 à faire · 1 à surveiller · 5 bons                   │
│                                                               │
│ [Code] [Build 🔒] [Interfaces] [Déploiement] [Exploitation 🔒] │
├───────────────────────────────────────────────────────────────┤
│ Technologies                          source                  │
│   rust   1.84.0   fin de vie          mise.lock               │
│   node   latest   non épinglé         mise.toml               │
│   rust   1.98     maintenu            Containerfile           │
│                                                               │
│ Contrôles                                                     │
│   À faire       runtime-eol   rust 1.84 est en fin de vie     │
│                               depuis plus de 90 jours         │
│                               → passer à une version suivie ↗ │
│   À surveiller  runtime-pinned  node en « latest », absent du │
│                               mise.lock → lancer `mise lock`  │
│   Bon           mirror                                        │
│                                         lu par l'opérateur à 21:58 │
└───────────────────────────────────────────────────────────────┘
```

Décide : le compte en tête, les onglets toujours dans le même ordre, un
cadenas sur ceux qui ne sont pas ouverts à tous, la source de chaque
version, un geste par contrôle.

**La même fiche, vue par une autre team**

```text
│ Santé : 1 à faire · 1 à surveiller · 4 bons                   │
│ [Code] [Interfaces] [Déploiement]                             │
```

Décide : un onglet qu'on ne peut pas lire est absent, pas grisé, et le
compte ne contient que ce qu'on a lu.

**Onglet Build**

```text
│ main · a1b2c3d · il y a 2 h                                   │
│   build        échec     4 min   voir sur github ↗            │
│   clippy       succès    1 min   voir sur github ↗    (lint)  │
│   audit        succès    30 s    voir sur github ↗            │
│                                                               │
│ Les journaux s'ouvrent sur la forge, avec vos droits sur le   │
│ dépôt.                                                        │
```

**Onglet Interfaces — un écart**

```text
│ Aucune interface déclarée.                                    │
│ Exposé : app-a.weebo.poc, admin.app-a.weebo.poc               │
│ À surveiller  api-exposure : ce projet expose des hôtes sans  │
│   déclarer d'interface → ajouter un `kind: API` au            │
│   catalog-info.yaml                                           │
```

**Onglet Interfaces — nominal**

```text
│ app-a-api             openapi · production · spécification    │
│                       lisible                                 │
│ Exposé : app-a.weebo.poc                                      │
│ Bon           api-spec, api-exposure                          │
```

**Un contrôle sans réponse, et des technologies inconnues**

```text
│ Technologies   inconnues : ni mise.toml, ni Containerfile     │
│ Inconnu        runtime-eol   la source de fin de vie ne       │
│                              répond pas                       │
```

Décide : « inconnu » est écrit en mots, à part des trois autres valeurs, et
n'entre pas dans le compte des bons.

**Onglet Build — projet sans CI**

```text
│ Aucun statut sur le dernier commit de main.                   │
```

**Onglet Build — permission manquante sur la forge**

```text
│ L'opérateur n'a pas le droit de lire les statuts de ce dépôt  │
│ (ForgePermissionMissing). Prévenez un admin.                  │
```

Décide : une permission manquante ne ressemble pas à un projet sans CI.

**Fiche d'une brique, vue par son propriétaire**

```text
┌ angos ──────────────────────────── Resource · Synced · Healthy ┐
│ Propriétaire : weebo_moderator (brique globale)                │
│ [Déploiement] [Build 🔒] [Exploitation 🔒]                      │
```

Décide : une brique a la même fiche qu'un projet, réduite aux onglets
qu'elle a. Pour qui n'est pas son propriétaire, il ne reste que Déploiement.

**Page « à faire » de la team weebo**

```text
┌ À faire — team weebo ─────────────────────── 2 projets ───────┐
│ weebodevimage                                                 │
│   À faire       ci           « build » en échec sur main ↗    │
│   À faire       runtime-eol  rust 1.84 est en fin de vie      │
│ dev-cli                                                       │
│   À surveiller  mirror       forgejo en retard sur github     │
└───────────────────────────────────────────────────────────────┘
```

**Page « à faire » — vide**

```text
│ Rien à faire pour la team « weebo ».                          │
```

**Ce que voit la team dans Argo CD pour un réglage sans effet**

```text
Component team-a/app-a        Ready=True
  TabWiderThanProject=True: tabs.build.sharedWith names "c", which
  cannot read this project. No access granted to it.
```

**Refus — onglet fermé, demandé par son URL**

```text
│ 404 — Cette page n'existe pas, ou vous n'y avez pas accès.    │
```

---

## 5. Architecture

### 5.1 Un contrôle vient avec son adaptateur

Dans l'opérateur, chaque feature fournit ses facettes et ses contrôles. Le
calcul d'un contrôle est une fonction pure, dans la crate de domaine :

```rust
pub trait CheckProvider: Send + Sync {
    /// L'onglet de cette feature : il dit dans quel objet tout est écrit.
    fn tab(&self) -> Tab;
    /// Des jugements tirés des facettes déjà observées. Aucune E/S.
    fn checks(&self, component: &ComponentView, facets: &[Facet]) -> Vec<Check>;
}
```

```mermaid
graph TD
    subgraph OUT["adaptateurs de l'opérateur (E/S)"]
        A1["forge : fichiers, statuts"]
        A2["kube : IngressRoute, briques"]
        A3["eol : une fois par jour"]
    end
    subgraph DOM["features (sans E/S)"]
        T["technologies → Code"]
        I["interfaces → Interfaces"]
        D["déploiement → Déploiement"]
        B["build → Build"]
    end
    A1 --> T
    A3 --> T
    A1 --> I
    A2 --> I
    A2 --> D
    A1 --> B
    T --> W1["Component.status"]
    I --> W1
    D --> W1
    B --> W2["CatalogBuild.status"]
```

Le diagramme montre que la feature Build n'a aucun chemin vers
`Component.status`.

**Invariant.** Le seul moyen d'écrire un contrôle est
`StatusWriter::for_tab(tab)`, qui renvoie l'écrivain de l'objet de cet
onglet. Un contrôle de Build ne peut donc pas se retrouver dans le
`Component`, que des gens sans accès à Build peuvent lire.

### 5.2 Qui lit un onglet sensible

```mermaid
flowchart TD
    S["tabs.build du Component"] --> V{"visibility"}
    V -->|absent| O["lecture de CatalogBuild :<br/>membres de la team propriétaire"]
    V -->|Team| O
    V -->|Public| P{"le projet est-il Public ?"}
    P -->|non| X["refusé par le schéma"]
    P -->|oui| C["copie de CatalogBuild dans catalog-public,<br/>nommée component.team-a.app-a"]
    S --> H{"sharedWith ?"}
    H -->|"team b"| L{"b lit-elle le projet ?"}
    L -->|non| W["aucun droit,<br/>TabWiderThanProject"]
    L -->|oui| G["droit nommé sur<br/>ce CatalogBuild pour b"]
```

Le diagramme montre que l'onglet tombe du côté fermé quand rien n'est réglé,
et qu'il ne peut pas dépasser le projet.

### 5.3 Les clients de forge s'élargissent

```rust
pub trait Forge: Send + Sync {
    // … RFC 0007 : repository(), descriptor()
    /// Un fichier de la racine, parmi une liste fermée de noms.
    async fn root_file(&self, slug: &Slug, rev: &Rev, name: RootFile)
        -> Result<Option<Bytes>, ForgeError>;
    /// Un fichier du dépôt, pour un `$text` relatif. Chemin validé.
    async fn repo_file(&self, slug: &Slug, rev: &Rev, path: &RepoPath)
        -> Result<Option<Bytes>, ForgeError>;
    /// Les statuts du commit, normalisés.
    async fn commit_statuses(&self, slug: &Slug, rev: &Rev)
        -> Result<Vec<CommitStatus>, ForgeError>;
}
```

- `RootFile` est une énumération (`MiseToml`, `DotMiseToml`, `MiseLock`,
  `Containerfile`, `Dockerfile`) : cinq noms exacts, aucun motif, donc aucun
  appel pour lister la racine.
- `RepoPath::parse` refuse les chemins absolus, `..`, et plus de 200
  caractères.
- `CommitStatus` a un état normalisé : `success`, `failure`, `pending`,
  `other`.

### 5.4 Le portail

Il n'a pas de logique nouvelle. Pour une fiche, il lit le `Component`, tente
`CatalogBuild` et `CatalogOperations`, et additionne les contrôles de ce
qu'il a obtenu. Un refus de l'apiserver retire l'onglet.

---

## 6. Conception détaillée

### 6.1 CRD

- `Component` : `spec.tabs` (deux clés au plus), et dans `status` les blocs
  `technologies`, `interfaces`, `exposedHosts`, `checks`. Les tableaux sont
  bornés (64 technologies, 16 interfaces, 32 hôtes, 32 contrôles) pour que
  l'objet reste petit.
- `CatalogBuild` : `status.head` (branche, commit, date), `status.statuses`
  (64 au plus), `status.checks`.
- `CatalogOperations` : `status.dashboardUrl`.
- Colonnes d'impression pour `kubectl get` : `TODO`, `WATCH`, `OK` à la
  suite de celles de la RFC 0007 sur `Component` ; `HEAD`, `FAILED`,
  `PENDING` sur `CatalogBuild`.
- La règle « pas plus ouvert que le projet » et la liste fermée des clés de
  `tabs` sont des validations CEL du schéma.
- La copie publique d'un `CatalogBuild` porte le nom de la copie de son
  projet, préfixé : `component.<namespace>.<nom>`.

### 6.2 Droits

- Deux `ClusterRole` de lecture de plus : `catalog-build-reader`
  (`catalogbuilds`) et `catalog-operations-reader`
  (`catalogoperations`).
- Par namespace de team, l'opérateur lie ces deux rôles aux membres de la
  team. Par partage d'onglet, un `Role` restreint au nom de l'objet et son
  `RoleBinding`, comme pour un projet (RFC 0007, §6.2).
- Dans `catalog-platform`, les deux rôles sont liés au **groupe**
  `labsso:weebo_moderator`, tel que l'apiserver le lit dans le jeton [R12],
  par une liaison **statique du chart**, pas par l'opérateur. Avec celle de
  `catalog-public` (RFC 0007, V1), ce sont les seuls droits du catalogue
  donnés à un groupe : un retrait du groupe attend donc l'expiration du
  jeton.
- Le compte de l'opérateur gagne la lecture et l'écriture de ces deux
  kinds. La politique d'admission `catalog-operator-grants` de la RFC 0007
  (§5.1, V2) s'étend aux deux nouveaux rôles de lecture, et à eux seuls :
  c'est elle, et non le RBAC, qui l'empêche de distribuer autre chose [R9].

### 6.3 Technologies et fin de vie

- Analyse de `mise.toml` (table `[tools]` : chaîne, `latest`, tableau) et de
  `mise.lock` (`[[tools.<nom>]]`, champ `version`) [R4][R1].
- Analyse des lignes `FROM` : une douzaine de lignes de code, pas une
  dépendance. Une ligne non comprise est ignorée.
- Fin de vie : une fois par `eol_refresh`,
  `GET {eol_url}/api/v1/products/{produit}` pour les produits réellement
  rencontrés. L'opérateur lit `isEol`, `eolFrom`, `isMaintained` et
  `latest.name` [R8]. Une réponse dont le `schema_version` n'a pas `1` pour
  version majeure est refusée.
- Un essai raté garde le dernier relevé réussi, et réessaie en espaçant.
  Le relevé ne devient « inconnu » qu'au-delà de `eol_max_age`. Il est en
  mémoire : après un redémarrage de l'opérateur, il est relu avant la
  première écriture de `runtime-eol`.

### 6.4 Build

| Forge | Lecture | État |
| --- | --- | --- |
| GitHub | `GET /repos/{owner}/{repo}/commits/{ref}/status` et `…/check-runs` | chemins et états lus [R6] |
| GitLab | `GET /projects/:id/repository/commits/:sha/statuses` | chemin lu [R7] ; valeurs de `status` à relever |
| Forgejo | `GET /repos/{owner}/{repo}/commits/{ref}/status` et `/statuses` | vérifié [R10] |

- La GitHub App gagne « Commit statuses » et « Checks » en lecture [R11],
  ajoutées en phase 3, quand le code s'en sert (décision O2).
- Les clients de forge sont ceux de l'opérateur, en lecture seule ;
  `forgejo-client` n'entre pas dans les dépendances (décision O3).

### 6.5 Interfaces

- Source Kubernetes `ingressroutes.traefik.io` : les hôtes sont extraits de
  `spec.routes[].match` par un motif strict sur ``Host(`…`)`` ; une règle
  non comprise est ignorée.
- Le compte de l'opérateur gagne `get`, `list`, `watch` sur les
  `ingressroutes`.

### 6.6 Écritures

- L'opérateur n'écrit un `status` que lorsque son contenu change. Sonder une
  forge toutes les 15 min ne doit pas réécrire 20 objets toutes les 15 min.
- L'heure de la dernière passe de chaque forge est écrite une fois, dans le
  battement de l'index `catalog-index` (RFC 0007, §5.4). C'est elle que le
  portail affiche comme « lu à ».
- Un flag éteint ne laisse rien derrière lui : au démarrage, l'opérateur
  balaie par label les objets et les droits des features éteintes.

### 6.7 `2.argo/helm/portal`

- Dans le chart de ce dépôt (RFC 0007, V8) : les deux CRD de plus, les deux
  `ClusterRole` de lecture, leur liaison dans `catalog-platform`, les règles
  du compte de l'opérateur, la politique d'admission étendue, et une sortie
  FQDN de plus vers l'hôte de `eol_url`.
- Dans weebo-si : le namespace `catalog-platform`, et son entrée dans
  l'`AppProject`.

### 6.P Preuve face à un vrai client

Clients : Firefox, `kubectl` avec le kubeconfig OIDC d'un utilisateur,
`git.weebo.poc` et `github.com`. Observations **attendues**, §18 dira ce qui
a été vu.

1. `kubectl get component weebodevimage -o yaml` → une entrée par outil de
   son `mise.lock`, avec la version exacte, et une par image de son
   `Containerfile`. La fiche du portail montre les mêmes.
2. Un dépôt dont le `Containerfile` commence par `FROM rust:latest` →
   `runtime-pinned` « à surveiller ».
3. Un commit qui casse la CI, poussé sur la branche par défaut → après une
   passe, `kubectl get catalogbuild` montre `FAILED 1`, et le lien du
   portail ouvre le run sur la forge.
4. Le descripteur de `dev-cli`, dont seul `spec.owner` a été corrigé (RFC
   0007, V7), avec `endoflife.date/products: rust@1.84` [R2] → une
   technologie rust 1.84 et un contrôle `runtime-eol` autre qu'« inconnu ».
5. `tabs.build: {visibility: Team, sharedWith: [b]}` sur un projet public →
   un utilisateur de la team B lit le `CatalogBuild` avec son kubeconfig ;
   un utilisateur de la team C lit le `Component` et reçoit `Forbidden` sur
   le `CatalogBuild`.
6. **Refus.** Le même utilisateur de C, dans le portail : la fiche sans
   onglet Build, un compte de santé sans `ci`, et
   `/api/v1/components/team-a/app-a/build` → `404`.
7. **Refus.** `kubectl get component app-a -o yaml` par l'utilisateur de C :
   aucun nom de statut, aucun contrôle `ci` ni `lint` dans le document.
8. **Refus.** `kubectl apply` d'un `Component` `visibility: Team` avec
   `tabs.build.visibility: Public` → refusé par l'apiserver.
9. **Refus.** Un descripteur avec
   `definition: {$text: "https://169.254.169.254/latest/meta-data"}` →
   aucune requête sortante vers cet hôte (Hubble), `api-spec` « inconnu ».
10. **Refus.** Un descripteur avec `$text: ../../autre-depot/secret` → aucun
    appel à la forge pour ce chemin.
11. **Refus.** Un utilisateur de la team B clique « voir sur github » pour
    un dépôt privé auquel il n'a pas accès → `404` de GitHub.
12. Source de fin de vie coupée par une règle réseau → `runtime-eol` passe à
    « inconnu » à l'expiration du cache, jamais à « bon ».
13. Une heure sans changement sur les forges → la `resourceVersion` des
    `Component` n'a pas bougé.
14. **Refus.** Une `Application` labellisée `catalog.weebo.io/owner: b`,
    dont le `repoURL` est un dépôt que son descripteur attribue à `a` →
    aucun `CatalogBuild` dans `team-b`, aucun appel de statut vers ce dépôt
    dans le log de l'opérateur, `OwnerNotConfirmed` sur la `Resource`.
15. `features.build` éteint puis l'opérateur relancé → plus aucun
    `CatalogBuild`, ni droit d'onglet, dans le cluster.

**Volontairement intact** :

- la visibilité des projets, réglée par la RFC 0007 ;
- le portail : aucune logique d'autorisation n'y entre ;
- Renovate : il reste seul à proposer les montées de version ;
- les pipelines des projets : l'opérateur n'écrit aucun statut sur une
  forge.

---

## 7. Sécurité

**Niveau :** high — le pod unique de l'opérateur, qui crée des droits de
lecture, gagne quatre analyseurs de fichiers écrits par des contributeurs et
un hôte externe de plus. Et la séparation des onglets repose sur la justesse
des droits qu'il crée.

### 7.1 Modèle de menace

Biens nouveaux : l'état de la CI d'un projet, la liste de ses technologies
et de leurs versions (une carte de ce qui est vulnérable), les hôtes qu'il
expose. Acteurs : ceux de la RFC 0007. Entrées nouvelles contrôlées par un
attaquant : `mise.toml`, `mise.lock`, `Containerfile`, la définition d'une
`API`, les noms et liens des statuts de commit, les règles `match` des
`IngressRoute`, la réponse de la source de fin de vie, et le label
`catalog.weebo.io/owner` et le `repoURL` d'une `Application`.

```mermaid
flowchart LR
    D["non fiable :<br/>contributeurs"] -- "F6 : mise, Containerfile,<br/>API, statuts de CI" --> F["forges"]
    O["opérateur<br/>(un pod, crée des droits)"] -- "F5 : lecture, noms<br/>de fichiers fermés" --> F
    O -- "F8 : lecture, hôte fixe" --> E["source de fin de vie"]
    O -- "F4 : status, CatalogBuild,<br/>droits de lecture" --> K["kube-apiserver"]
    T["semi-fiable :<br/>dépôt « team »"] -- "F3 : spec.tabs" --> K
    P["portail"] -- "F2 : jeton de l'utilisateur" --> K
```

| # | Menace (STRIDE) | Où | Parade | Risque résiduel |
| --- | --- | --- | --- | --- |
| T1 | Divulgation : une information de Build écrite dans le `Component`, que plus de gens lisent | F4 | `StatusWriter::for_tab` : un contrôle n'est écrit que dans l'objet de son onglet ; test qui cherche tout nom de statut dans le `Component` | aucun connu |
| T2 | Élévation : l'opérateur crée un droit d'onglet trop large | F4 | droits calculés par une fonction pure, testée pour chaque combinaison ; un onglet ne dépasse pas son projet ; la politique d'admission de la RFC 0007 (V2) borne ce que son compte peut lier | un bogue ouvre un onglet à la mauvaise team (RFC 0007, T6) |
| T3 | Élévation : une team règle l'onglet d'un projet qui n'est pas le sien | F3 | `tabs` vit dans le `Component`, donc sous la confirmation de propriété de la RFC 0007 | aucun connu |
| T4 | Falsification : SSRF par `$text` ou par un chemin | F6, F5 | une URL n'est jamais téléchargée ; `RepoPath::parse` ; `RootFile` est une énumération | aucun connu |
| T5 | Divulgation : `$text` relatif vers un fichier sensible du dépôt, recopié dans le cluster | F6 | la définition n'est jamais recopiée : seul « lisible ou non » est écrit | le contributeur a déjà accès à ce fichier |
| T6 | Élévation : un fichier piégé prend la main sur l'opérateur, qui crée des droits | F6, F4 | 64 Kio pour `mise.*` et `Containerfile`, 1 Mio pour une définition, profondeur bornée, analyseurs stricts, une cible de fuzz par analyseur | **c'est le risque T7 de la RFC 0007, avec quatre analyseurs de plus dans le même pod.** Accepté avec la décision Q33 de la 0007 |
| T7 | Falsification : HTML ou lien hostile dans le nom ou le lien d'un statut | F6 | l'opérateur ne garde un lien que vers l'hôte de sa forge ; le portail échappe | un statut au nom trompeur, écrit par qui peut écrire des statuts |
| T8 | Falsification : la source de fin de vie ment | F8 | TLS vérifié, hôte fixe, `schema_version` vérifié, réponse bornée ; aucune décision automatique n'en dépend | un « maintenu » faux retarde une montée de version |
| T9 | Divulgation : la carte des versions vulnérables | F2 | elle suit la visibilité du projet ; la page « à faire » est le namespace de la team | un projet public montre ses versions à tout utilisateur : c'est le choix de sa team (décision R2) |
| T10 | Divulgation : les logs de CI lus avec les droits de l'opérateur | F5 | aucun appel de lecture de log dans les clients de forge, vérifié par test | aucun |
| T11 | Élévation : les permissions ajoutées à la GitHub App servent à écrire | F5 | permissions en lecture ; clients à `GET` seulement | une App mal configurée |
| T12 | Usurpation : une `IngressRoute` d'une autre team se rattache au projet | F4 | la règle de rattachement par label de la RFC 0007 | un CR de plateforme mal labellisé |
| T13 | Déni de service : un `status` qui gonfle, ou qui change à chaque passe | F4 | tableaux bornés ; écriture seulement sur changement | aucun connu |
| T14 | Divulgation : une `Application` labellisée pour une team, avec le `repoURL` du dépôt d'une autre, fait écrire sa CI chez la première | F4, F5 | le Build d'une brique exige la confirmation du dépôt par son descripteur ; une brique globale exige un `AppProject` de `platform_app_projects` (décision V1) | un admin qui range une `Application` dans un `AppProject` de plateforme ouvre son Build à `weebo_moderator` |

### 7.2 Authentification et autorisation

- Aucune autorisation dans le portail : c'est le RBAC qui sépare les
  onglets.
- Refus par défaut : un onglet sensible non réglé est à la team
  propriétaire ; un contrôle sans onglet ne compile pas.
- Contourner la séparation demande de lire un objet que l'apiserver refuse :
  ce n'est plus une question de code du portail.

### 7.3 Entrées et injection

- Quatre analyseurs nouveaux dans l'opérateur (TOML de `mise`, lignes
  `FROM`, expression `match` de Traefik, en-tête d'une définition d'API),
  chacun vers un type strict, chacun avec sa cible de fuzz.
- Les versions et les noms de statut sont des chaînes bornées, jamais
  interprétées.
- `{component}` de `dashboard_url` est encodé dans l'URL.

### 7.4 Secrets et cryptographie

Aucun secret nouveau. La source de fin de vie se lit sans identifiant.

### 7.5 Abus et épuisement de ressources

- Jusqu'à 11 appels de forge par dépôt et par passe (§10.3), déclenchés par
  le sondage, jamais par un utilisateur.
- Un appel par produit rencontré et par jour vers la source de fin de vie.

### 7.6 Défenses existantes qui tiennent toujours

- Tout le §7 de la RFC 0007, en particulier la confirmation de propriété et
  la règle de création des droits.

---

## 8. Chaîne d'approvisionnement

| Dépendance / image / outil | Version | Pourquoi celle-ci | Licence | CVE (`task audit`) | Maintenance |
| --- | --- | --- | --- | --- | --- |
| analyseur TOML : `toml` | 1.2.3 (lot 6) | lire `mise.toml` et `mise.lock` ; déjà dans l'arbre (configurations de l'opérateur et du portail), profondeur bornée par l'analyseur | MIT OR Apache-2.0 | aucune (`task audit`, 2026-11-29) | active (toml-rs) |
| analyseur de `Containerfile` | aucun | une douzaine de lignes pour `FROM` | — | — | — |
| données de fin de vie (endoflife.date) | API v1, schéma `1.2.1` le 2026-11-28 | seule source ouverte qui couvre tous les langages ; en bêta, « breaking changes can happen » [R8] | à confirmer avant d'afficher les données (§15) | — | active |

- **Build et release** : inchangés.
- **Mises à jour** : Dependabot et `update.yml` (RFC 0007, §8). Le
  garde-fou de l'API en bêta est la
  vérification de `schema_version` ; le repli est d'embarquer les fichiers
  `products/*.md` dans l'image (décision O1).

---

## 9. Données et vie privée

| Donnée | Personnelle ? | Stockée où | Durée | Qui la lit | Sort de l'instance ? |
| --- | --- | --- | --- | --- | --- |
| statuts de commit (nom, état, date, lien) | non : l'auteur du commit n'est pas gardé | `CatalogBuild` | vie de l'objet | selon son RBAC | non |
| technologies et versions | non | `Component.status` | vie de l'objet | qui lit le projet | non |
| hôtes exposés | non | `Component.status` | vie de l'objet | qui lit le projet | non |
| requêtes vers la source de fin de vie | non | — | — | l'hôte externe | oui : le nom des produits (« rust »), jamais un projet ni une version |

- Aucune donnée personnelle nouvelle. Les lectures sont dans l'audit de
  l'apiserver, au nom de l'utilisateur.
- Sans accès à la source de fin de vie, tout fonctionne sauf `runtime-eol`.

---

## 10. Exploitation

### 10.1 Observabilité

- **Métriques de l'opérateur** : `catalog_checks{check,value}` (contrôles ×
  4), `catalog_eol_up`, `catalog_eol_last_sync_seconds`,
  `catalog_file_errors_total{forge,file}`, `catalog_status_writes_total`.
  Aucun nom de projet en label.
- **État** : les colonnes de `kubectl get`, les avertissements dans Argo CD.
- **Alertes** : aucune. `catalog_checks` donne à ClickStack l'évolution du
  nombre de « à faire », sans cible.

### 10.2 Modes de défaillance

| Panne | Détectée par | Comportement | Reprise |
| --- | --- | --- | --- |
| source de fin de vie injoignable, ou schéma changé | `catalog_eol_up` | le dernier relevé sert jusqu'à `eol_max_age`, puis « inconnu » | essai suivant, ou corriger l'adaptateur |
| forge injoignable | `catalog_forge_up` (RFC 0007) | dernier état gardé ; l'heure de passe de la forge ne bouge plus | passe suivante |
| permission manquante sur la GitHub App | `403` sur les statuts, hors quota épuisé | `CatalogBuild` vide, `ForgePermissionMissing` | accepter la permission |
| quota de forge épuisé (`403` ou `429`) | `catalog_forge_requests_total` | dernier état gardé, attente (RFC 0007, §4.3) | passe suivante |
| binaire en retard sur le chart (CRD avec `tabs`, opérateur sans) | — | fermé : `tabs` ignoré, aucun `CatalogBuild` | mettre l'opérateur à jour |
| opérateur arrêté | heures de passe qui vieillissent | tout reste lisible et daté ; **les droits d'onglet ne changent plus** (RFC 0007, §10.2) | relancer l'opérateur |
| CRD sans `tabs` (chart en retard) | — | fermé : onglets sensibles à la team propriétaire | mettre le chart à jour |
| fichier invalide | `catalog_file_errors_total`, `FileUnreadable` | ce fichier ignoré | corriger le fichier |

Un contrôle qui ne peut pas répondre dit « inconnu ». Un droit qui ne peut
pas être calculé n'est pas créé.

### 10.3 Performances et capacité

- **Forges** : les 2 appels de la RFC 0007 sur chacun des deux
  emplacements, plus, sur le seul emplacement qui fait foi, 5 fichiers de
  racine et 2 lectures de statuts : jusqu'à 11 appels par dépôt et par
  passe. Pour 20 dépôts toutes les 15 min : 880 appels par heure au plus,
  moins avec les requêtes conditionnelles. S'y ajoutent une lecture par
  `$text` relatif et le Build des briques confirmées, non comptés ici.
- **Objets** : jusqu'à trois par projet, plus leurs copies publiques. Une
  soixantaine pour 20 projets.
- **Écritures** : seulement sur changement (§6.6).
- **Opérateur** : le budget de 64 Mio de la RFC 0007 est à remesurer avec
  les nouvelles sources.

---

## 11. Autres sujets

- **Accessibilité** : un vrai motif d'onglets au clavier ; les quatre
  valeurs écrites en mots ; le cadenas a un texte.
- **Internationalisation** : français. Les noms des contrôles et leurs
  raisons sont des identifiants ; leurs phrases sont dans le fichier de
  messages du portail.
- **Écoconception** : un onglet sensible n'est lu qu'à l'ouverture de la
  fiche ; la source de fin de vie une fois par jour ; pas d'écriture sans
  changement.
- **Conformité** : aucun contrôle touché.
- **Licence** : la licence des données de fin de vie est à confirmer avant
  de les afficher.
- **Documentation** : « Décrire son projet » gagne le kind `API` et `tabs` ;
  une page par contrôle (règle H10) ; la référence des CRD générée.

---

## 12. Alternatives écartées

| Alternative | Pourquoi écartée |
| --- | --- |
| Une note sur 100 | on optimise le chiffre |
| Un moteur de règles, ou un CRD par contrôle | une syntaxe à inventer et à sécuriser pour une dizaine de contrôles |
| Une liste de contrôles fermée | écartée par l'exploitant : la liste suit les composants connexes |
| **Le premier texte de cette RFC** : le portail calcule les contrôles et filtre les onglets (`tab_visible_to`) | incompatible avec la décision Q13 de la RFC 0007 : le portail n'a ni source ni autorisation |
| Un objet par onglet, pour les cinq | chaque onglet réglable séparément, au prix de trois CRD et de trois objets de plus par projet (décision R2) |
| Aucun onglet sensible pour une brique de plateforme | recommandé par les auteurs. Écarté par la décision R5 : une brique a un propriétaire, qui en est l'admin |
| Tout dans `Component.status`, sans objet à part | le RBAC ne sépare pas les parties d'un même objet : l'accès par onglet serait impossible |
| Régler l'accès par facette ou par contrôle | des dizaines de cases par projet |
| Tous les onglets ouverts par défaut | la CI d'un projet public exposée sans décision |
| Servir les logs de CI | le contenu d'un dépôt que la forge refuse, et des secrets |
| Les technologies en `tags` du descripteur | saisis à la main, ils dérivent |
| Détecter par `Cargo.toml`, `package.json`… | un analyseur par écosystème sur des fichiers non fiables |
| Embarquer les données de fin de vie dans l'image | des données vieilles d'une release ; reste la solution de repli |
| Compter le délai avant la fin de vie | pour Rust, tout projet serait « à faire » en permanence |
| Télécharger un `$text` qui pointe une URL | une requête vers un hôte choisi par un contributeur |
| Un objet Kubernetes par interface déclarée | un CRD de plus pour une donnée qui se lit avec le projet (décision R1) |
| Réutiliser le client généré `forgejo-client` | il expose chaque appel d'écriture |
| Réécrire le `status` à chaque passe pour dater la lecture | des écritures sans changement, qui réveillent tous les observateurs |

---

## 13. Déploiement et compatibilité

- **Sans configuration** : rien ne change. Chaque feature est éteinte.
- **`Component`** : `tabs` est additif. À l'activation de `build`, le
  `CatalogBuild` n'est lu que par la team propriétaire : rien de neuf
  n'est exposé sans un commit de la team.
- **Descripteurs** : un `kind: API` est déjà toléré par la RFC 0007.
- **Prérequis** : la RFC 0007 jusqu'à sa phase 2, et ses phases 3 et 4 pour
  ce que §16 leur rattache ; deux permissions de plus sur la GitHub App ;
  une sortie FQDN vers l'hôte de `eol_url` ; le namespace
  `catalog-platform`.
- **Retour arrière** : éteindre les flags et relancer l'opérateur. Les
  objets `CatalogBuild` et `CatalogOperations` et leurs droits sont
  supprimés par le balayage de démarrage (§6.6).

---

## 14. Plan de test

- **Unitaire** : chaque `CheckProvider` pour chaque valeur de sa table ;
  analyse de `mise.toml` et `mise.lock` (ceux de `weebo-base` en fixtures
  [R1]) ; lignes `FROM` (les formes relevées localement [R1]) ; le calcul
  des droits d'onglet pour chaque branche de §5.2.
- **Intégration** (envtest) : les trois lectures de statuts contre des
  réponses enregistrées ; la source `IngressRoute` ; le CRD avec `tabs` ;
  **le RBAC réel** : une identité par team lit ou se voit refuser chaque
  objet.
- **Preuve** : §6.P.
- **Sécurité**, un test négatif par ligne de §7.1 :
  - T1 : après une passe complète, le `Component` ne contient aucun nom de
    statut ni contrôle de Build ;
  - T2 : pour chaque combinaison, les droits créés sont ceux attendus ;
    retrait → supprimés ;
  - T3 : `tabs` dans un `Component` non confirmé → aucun objet, aucun droit ;
  - T4 : `$text` vers une URL, `..`, chemin absolu → aucun appel ; fuzz sur
    `RepoPath::parse` ;
  - T5 : aucun octet d'une définition dans le `status` ;
  - T6 : fichiers au-delà des bornes → erreur bornée ; fuzz sur les quatre
    analyseurs ;
  - T7 : statut au nom `<script>` et lien hors forge → texte, lien retiré ;
  - T8 : réponse de fin de vie invalide, géante, ou de schéma `2.x` →
    « inconnu » ;
  - T9 : `/teams/{team}/todo` par un non-membre → `404` ;
  - T10 : les clients de forge n'exposent aucune lecture de log ;
  - T11 : ils n'exposent que `get` ;
  - T12 : `IngressRoute` labellisée depuis le namespace d'une autre team →
    non rattachée ;
  - T13 : 65 technologies → bornées à 64 ; deux passes identiques → une
    seule écriture ;
  - T14 : `Application` labellisée pour `b` vers un dépôt confirmé pour `a`
    → aucun `CatalogBuild`, aucun appel de statut ; brique globale hors de
    `platform_app_projects` → pas d'onglet Build.
- **Cycle de vie** : flag éteint puis redémarrage → objets et droits de la
  feature supprimés ; clé inconnue dans `tabs` → refus de l'apiserver ; un
  essai de fin de vie raté → aucune écriture avant `eol_max_age`.
- Les limites d'envtest sont celles de la RFC 0007 (§14, V10), comme
  l'usurpation d'identité, réservée aux tests.
- **Audit** : `task audit` vert.
- **Suites existantes** : celles de la RFC 0007, inchangées.

---

## 15. Décisions et questions ouvertes

### Tranchées

Par l'exploitant, le 2026-11-28 sauf mention.

| # | Question | Décision |
| --- | --- | --- |
| 1 | Où vit ce sujet ? | **Une RFC 0008, après la phase 2 de la 0007** |
| 2 | Qu'est une brique déployée ? | **Une brique de plateforme reste une `Resource`** ; l'`Application` d'un projet connu est une facette |
| 3 | Interfaces déclarées ou observées ? | **Les deux**, et l'écart est signalé |
| 4 | D'où viennent les technologies ? | **Du dépôt : `mise.toml`, ou le `Containerfile` / `Dockerfile`** |
| 5 | Quelle forme pour la santé ? | **Des contrôles nommés, étendus au besoin selon les composants connexes** |
| 6 | La santé bloque-t-elle ? | **Non, elle informe** |
| 7 | Comment la liste s'étend-elle ? | **Un contrôle vient avec l'adaptateur de sa brique** |
| 8 | État ou jugement, note ou pas ? | **Facettes par onglet, contrôles en trois valeurs, pas de note.** S'y ajoute « inconnu », qui n'est pas une valeur de santé mais l'absence de réponse (§4.2) |
| 9 | D'où viennent la CI et le lint ? | **Des statuts du commit de tête sur la forge** |
| 10 | Le « contrat d'interface » pour commencer ? | **La spécification déclarée, présente et lisible** |
| 11 | Le monitoring ? | **Un lien d'abord** |
| 12 | La fin de vie ? | **endoflife.date, une fois par jour** ; injoignable → « inconnu » |
| 13 | Qui voit la santé ? | **Qui voit le projet**, avec une page « à faire » par team, **et un accès réglé par onglet** |
| 14 | Quelle unité de réglage ? | **L'onglet** : cinq, vocabulaire fixe. **Précisée par R2** : deux seulement se règlent à part |
| 15 | Défaut d'un onglet ? | **Code, Interfaces, Déploiement suivent le projet ; Build et Exploitation sont à la team propriétaire.** Jamais plus ouvert que le projet |
| 16 | Les comptes ? | **Calculés pour celui qui regarde** : le portail compte ce qu'il a pu lire |
| 17 | Les logs de CI ? | **Un lien vers la forge** |
| 18 | La RFC 0007 change-t-elle ? | Non, sauf une ligne. **Dépassée** : la 0007 a été réécrite le 2026-11-29, et `tabs` est un champ de son `Component` |
| 19 | Quels kinds Backstage de plus ? | **`API` seulement** ; `System` reste un champ |
| 20 | Les onglets d'une brique de plateforme ? | Réglés par les admins. **Précisée par R5** : l'admin d'une brique est son propriétaire |
| 21 | Sans `mise.toml` ? | **Le `Containerfile` / `Dockerfile`**, sinon « inconnues » |
| 22 | Dans quel ordre ? | **Celui de §16** |
| O1 | L'API d'endoflife.date, en bêta ? | **En direct, une fois par jour, en vérifiant `schema_version`** |
| O2 | Quelles permissions pour la GitHub App, et quand ? | **« Commit statuses » et « Checks » en lecture, en phase 3** |
| O3 | Le chemin des statuts sur Forgejo ? | **Relevé** [R10] ; un client de lecture propre, sans `forgejo-client` |
| O4 | « Parent épinglé », contrôle à part ? | Une raison de `platform-contract`. **Sans objet ici** : ce contrôle est parti dans la RFC 0009 avec les workspaces |
| O5 | Le seuil de la fin de vie ? | **90 jours comptés après la fin de vie** |
| O6 | Rattacher une `IngressRoute` ? | **Par le seul label**, posé dans les charts en phase 4 |
| O7 | Les workspaces Che ? | Dans l'onglet Code. **Annulée le 2026-11-29** : un workspace est personnel, l'opérateur ne le recopie pas (RFC 0009) |
| R1 | Une interface déclarée, objet ou entrée ? | **Une entrée dans l'état du projet**, affichée comme une page. Pas de CRD de plus (2026-11-29) |
| R2 | Combien d'onglets réglables ? | **Deux, Build et Exploitation.** Les trois autres se lisent avec le projet : le RBAC ne sépare pas les parties d'un même objet (2026-11-29) |
| R3 | Un onglet sensible rendu public ? | **Recopié dans le namespace commun**, comme le projet (2026-11-29) |
| R4 | L'heure de lecture ? | **Par forge**, pas par projet : les objets ne sont écrits que sur changement (2026-11-29) |
| R5 | Les onglets sensibles d'une brique ? | **L'admin d'une brique est son propriétaire.** Pour une brique globale, c'est le compte qui a le rôle `weebo_moderator`. Contre la recommandation des auteurs (ne pas créer ces onglets pour une brique) (2026-11-29) |

### Ce que la réécriture a déplacé

- **Qui calcule** : l'opérateur, plus le portail.
- **Qui sépare les onglets** : le RBAC, plus un filtre.
- **Trois contrôles ont disparu** : `descriptor` et `owner`, que la
  condition `Ready` de la RFC 0007 remplace, et `platform-contract`, parti
  dans la RFC 0009. Il en reste neuf.
- **Le risque passe de medium à high** : les analyseurs sont maintenant dans
  le pod qui crée des droits.

### Revue finale (2026-11-29)

La revue des trois RFC par six relecteurs est décrite dans la RFC 0007
(§15). V1 est une décision de l'exploitant ; les autres sont des corrections
qui ne changent aucune décision antérieure, sauf V4 qui précise les
décisions 4 et 21.

| # | Constat | Décision ou correction |
| --- | --- | --- |
| V1 | Le Build d'une brique suivait un label d'`Application`, sans confirmation : qui pose le label et un `repoURL` faisait lire la CI du dépôt d'un autre | **Confirmation par le descripteur du dépôt** ; pour une brique globale, un `AppProject` de plateforme. Décision de l'exploitant. §4.2, T14 |
| V2 | Les objets d'onglet d'une brique et les copies publiques s'appuyaient sur une référence de propriétaire entre namespaces | **Label et balayage** de la RFC 0007 (V4). §4.2 |
| V3 | La dépendance « RFC 0007 phase 2 » était fausse : `mirror` demande sa phase 3, `objects` sa phase 4 | **En-tête et §16 corrigés** |
| V4 | Le texte disait le `Containerfile` lu « à défaut », la maquette et la preuve le montraient lu en plus | **Toutes les sources sont lues**, chacune listée. Précise les décisions 4 et 21. §4.2 |
| V5 | Une clé inconnue de `tabs` aurait été retirée en silence, pas refusée | **Table à clés libres bornée par CEL.** §4.3 |
| V6 | La maquette `kubectl` contredisait le nom des objets et leurs colonnes ; les messages d'avertissement étaient en français | **§1, §4.5 et §6.1 corrigés** |
| V7 | Une brique avait des onglets sensibles sans page ni route | **Route `/resources/{namespace}/{name}` et maquette.** §4.4, §4.5 |
| V8 | `api-exposure` était maquetté hôte par hôte, ce que les règles ne savent pas faire | **Jugé par projet.** §4.2 |
| V9 | Un essai quotidien raté de la source de fin de vie faisait passer tous les projets à « inconnu », et les réécrivait | **`eol_max_age`.** §6.3 |
| V10 | Le compte d'appels de forge oubliait un emplacement et un fichier ; `Containerfile*` demandait de lister la racine | **11 appels, 880 par heure, noms exacts.** §10.3 |
| V11 | « Les objets sont supprimés » à l'extinction d'un flag, sans mécanisme ni test ; `catalog-platform` n'était créé nulle part | **Balayage au démarrage, test, namespace dans §6.7** |

### Encore ouvertes

Aucune. Un point à surveiller, qui n'est pas une décision de cette RFC :
dans les values de weebo-si, l'application Authentik derrière Dex n'est
ouverte qu'au groupe `weebo_moderator` [R12]. Toute personne capable de se
connecter au portail serait donc dans ce groupe, et lirait les onglets
sensibles des briques globales. C'est sans effet tant qu'un seul compte est
dans ce groupe ; c'est la décision O7 de la RFC 0007, à reprendre avant
d'accueillir un second développeur.

### À confirmer à l'implémentation

1. La licence des données d'endoflife.date, avant de les afficher (§8,
   §11).
2. Les permissions « Commit statuses » et « Checks » de la GitHub App, lues
   par un résumé [R11] : à confirmer dans la console de l'App.
3. Les valeurs de `status` de GitLab [R7].
4. La validation CEL d'un CRD et la syntaxe `match` de Traefik, qui n'ont
   pas d'entrée en §17.

---

## 16. Phases d'implémentation

Chaque phase laisse l'arbre vert, et l'accès à un onglet sensible arrive
avec son objet.

| Phase | Contenu |
| --- | --- |
| 1 | `checks` dans `Component.status`, le contrôle `argocd` (RFC 0007, phase 2), la fiche en onglets (Code, Déploiement), la page « à faire ». `mirror` s'ajoute quand la phase 3 de la 0007 est livrée, `objects` avec sa phase 4. Contrôle T13. **Utile seule** |
| 2 | Technologies : `mise.lock`, `mise.toml`, `Containerfile`, source de fin de vie, `runtime-eol`, `runtime-pinned`. Contrôles T6, T8, T9 |
| 3 | CRD `CatalogBuild`, statuts de commit, `ci`, `lint` ; `spec.tabs`, les rôles de lecture et les droits d'onglet, la politique d'admission étendue ; le Build des briques et sa confirmation, `catalog-platform`, la fiche d'une brique ; les deux permissions de la GitHub App. L'onglet rendu public demande la phase 3 de la 0007. Contrôles T1 à T3, T7, T10, T11, T14 |
| 4 | Interfaces : kind `API`, `$text` relatif, `IngressRoute`, `api-spec`, `api-exposure`. Contrôles T4, T5, T12 |
| 5 | CRD `CatalogOperations` : le lien ClickStack. L'état réel du monitoring est une RFC à part |

---

## 17. Références et sources

| # | Source | Épinglé à | Appuie |
| --- | --- | --- | --- |
| R1 | `weebo-base/mise.toml` (`[tools]`, `rust = "latest"`, `node = "26"`) et `mise.lock` (`[[tools.<nom>]]`, `version`) ; lignes `FROM` des `Containerfile*` et `Dockerfile*` des dépôts locaux (`rust:1.98-slim-bookworm`, `rust:1.100-slim-trixie`, `rust:latest`, `node:24-slim`, alias d'étape, `scratch`) ; `task k -- get ingressroutes.traefik.io -A` : 11 | weebo-base `4d190e8`, copies locales et sonde du 2026-11-28 | §2, §4.2, §6.3, §14 |
| R2 | `catalog-info.yaml` de `dev-cli` (`endoflife.date/products: rust@1.84`) | copie locale datée du 2025-01-13, lue le 2026-11-28 | §2.3, §6.P |
| R4 | mise, « Configuration » (`[tools]`, chaîne, tableau, `latest`) et « mise.lock » (versions exactes résolues) | `mise.jdx.dev`, lus le 2026-11-28 | §4.2, §6.3 |
| R5 | Backstage, `descriptor-format.md` : kind `API` (requis `spec.type`, `spec.lifecycle`, `spec.owner` ; types `openapi`, `asyncapi`, `graphql`, `grpc` ; `definition` en ligne ou `$text`) | branche `master`, lu le 2026-11-28 | §4.1, §4.2 |
| R6 | GitHub REST : `GET /repos/{owner}/{repo}/commits/{ref}/status` (état combiné `failure`, `pending`, `success`) ; `…/check-runs` (`conclusion` : `success`, `failure`, `neutral`, `cancelled`, `skipped`, `timed_out`, `action_required`) | `docs.github.com`, lus le 2026-11-28 | §4.2, §6.4 |
| R7 | GitLab REST : `GET /projects/:id/repository/commits/:sha/statuses` | `docs.gitlab.com/api/commits/`, lu le 2026-11-28 ; valeurs de `status` non listées | §6.4 |
| R8 | endoflife.date : `GET /api/v1/products/rust` (`schema_version` = `1.2.1`, `releases[]` avec `isEol`, `eolFrom`, `isMaintained`, `latest.name`) ; `README.md` (« currently in Beta, and breaking changes can happen ») ; `products/rust.md` (commentaire `eol(x) = releaseDate(x+1)`) | API lue le 2026-11-28 ; dépôt `endoflife-date/endoflife.date`, branche `master` | §4.2, §6.3, §8 |
| R9 | Kubernetes, « Using RBAC Authorization » : un `RoleBinding` ne se crée que si l'on détient déjà les permissions du rôle ; `list` restreint par nom exige un sélecteur `metadata.name` | `kubernetes/website`, `rbac.md`, branche `main`, lu le 2026-11-29 | §6.2, §7 |
| R10 | `crates/forgejo-client/src/apis/repository_api.rs:9640`, `:12764` (chemins des statuts) ; `models/create_status_option.rs:21` (états) | weebo-forgejo `5f9b486` (v0.11.0) | §6.4 |
| R11 | GitHub, « Permissions required for GitHub Apps » : « Commit statuses » et « Checks » en lecture | `docs.github.com`, lu le 2026-11-28 **par un résumé de la page** : à confirmer dans la console de l'App | §6.4 |
| R12 | `2.argo/helm/auth/sub/values.yaml:645-664` (application `che-cluster`, `accessGroup: weebo_moderator`) ; `0.docs/content/docs/security/authentication/kubernetes.mdx` (groupes du jeton Dex préfixés `labsso:`, `weebo_admin` retiré) ; `groupes.mdx` (`weebo_admin` ⊂ `weebo_moderator` ⊂ `weebo_user`) | weebo-si `8fb775dc` | §4.2, §6.2, §15 |
| R13 | `2.argo/app/values.yaml:91-411` : les `AppProject` de weebo-si (`bootstrap`, `infra`, `monitoring`, `database`, `dev-base`, `dev`, `security`) ; lesquels sont réservés aux admins reste à relever | weebo-si `8fb775dc`, lu le 2026-11-29 | §4.1, §4.2 |
| R14 | `0.docs/content/docs/platform/index.mdx:32-245` : les règles citées par leur nom (P3, H10, H13) | weebo-si `8fb775dc` | §3, §4.4, §11 |

Sans entrée ici, une affirmation est le raisonnement des auteurs. C'est le
cas de la validation CEL d'un CRD, de la syntaxe `match` de Traefik, et de
toutes les observations de §6.P, qui sont des prévisions.
