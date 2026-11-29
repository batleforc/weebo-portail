---
title: "RFC 0007 — Le portail de plateforme : un catalogue des briques et des projets"
description: "Un portail Rust + Vue sans aucun privilège, qui agit avec le jeton de l'utilisateur, et un opérateur de catalogue qui lit les briques et les forges et écrit le catalogue en objets Kubernetes, protégés par le RBAC"
rfc: 0007
status: Accepted
authors: [batleforc]
created: 2026-11-28
updated: 2026-11-29
decided: 2026-11-29
brick: github.com/batleforc/weebo-portail (nouveau), 2.argo/helm/portal (nouveau), 2.argo/helm/auth, 2.argo/app, Dex
supersedes: []
superseded-by: []
---

# RFC 0007 — Le portail de plateforme : un catalogue des briques et des projets

| Champ      | Valeur |
| ---------- | ------ |
| Statut     | Accepted (2026-11-29) |
| Court      | Portail de plateforme, catalogue v1 |
| Tranche    | Sur quel socle on unifie les outils de weebo-si, qui lit quoi avec quelle identité, où vit le catalogue, et ce que la v1 ne fait pas |
| Auteur     | Max Batleforc |
| Co-auteur  | Claude Fable 5.2 |
| Créée      | 2026-11-28, réécrite le 2026-11-29 |
| Remplace   | — |
| Amendée    | Q26 par la [RFC 0010](0010-self-service.md), décision 24 (2026-11-29) |
| Touche     | dépôt `weebo-portail` (nouveau, issu de `weebo-base` : portail et opérateur), `2.argo/helm/portal` (nouveau), la configuration de Dex, `2.argo/app`, les namespaces de team, `0.docs` |
| Risque     | high (§7) |

> Document de référence (~14 000 mots avec le code) : §1 à §3 et §15
> suffisent pour décider. **Revue finale le 2026-11-29** par six relecteurs :
> ses corrections sont listées en §15, « Revue finale » (V1 à V16).
> **Réécrite le 2026-11-29** après la décision Q13 (« le portail
> n'emprunte aucune identité ») : l'architecture du premier texte (un compte
> de service qui lit tout, un catalogue en mémoire, un filtre dans le code)
> est abandonnée, et §12 dit pourquoi. Cette RFC est écrite dans weebo-si et
> transmise au futur dépôt, qui en devient le propriétaire (décision Q6).

> **Transmise à ce dépôt le 2026-11-29** (décision Q6 de la RFC 0007) : elle a
> été écrite dans weebo-si, et vit maintenant ici. Les chemins qui commencent
> par `0.docs/`, `0.task/`, `1.pulu-*/`, `2.argo/` ou `2.helm/` désignent le
> dépôt [weebo-si](https://github.com/batleforc/weebo-si) ; les autres
> dépôts cités sont nommés avec leur commit au §17.

---

## 1. Résumé

weebo-si a une quinzaine de briques, chacune avec son interface. Aucune page
ne dit « voici tes projets, et voici où chacun en est dans chaque brique ».
Cette RFC pose le socle du platform engineering, en deux programmes livrés
depuis un même dépôt :

- **un opérateur de catalogue**. Il lit les briques du cluster et les forges
  (Forgejo, GitHub, GitLab) avec son propre compte de service, et écrit le
  catalogue en **objets Kubernetes** : un `Component` par projet, un
  `Resource` par brique de plateforme ;
- **un portail**, service Rust et front Vue, sur `portal.weebo.poc`. Il n'a
  **aucun privilège**. Il lit ces objets avec **le jeton de l'utilisateur
  connecté**, comme le ferait `kubectl`.

Ce qui sépare les teams n'est donc pas le code du portail, c'est le RBAC de
Kubernetes. Une team déclare un projet en posant un `Component` dans son
namespace, depuis son dépôt « team » ; le dépôt du projet confirme en nommant
la team dans son `catalog-info.yaml`. Partager un projet crée un droit de
lecture pour une autre team.

La v1 ne fait que lire et montrer.

### Avant / après

```text
# aujourd'hui : « où en est weebodevimage ? »
argo.weebo.poc, git.weebo.poc, github.com, registry.pkg…, kubectl get …

# avec cette RFC, depuis le dépôt « team » de la team weebo
apiVersion: catalog.weebo.io/v1alpha1
kind: Component
metadata: { name: weebodevimage, namespace: team-weebo }
spec:
  locations: [{ forge: github, slug: batleforc/weebodevimage }]
  visibility: Team
  sharedWith: [mobile]

# ce que l'opérateur y écrit, et que le portail affiche
$ kubectl get components -n team-weebo
NAME            READY   OWNER   LOCATIONS        FACETS
weebodevimage   True    weebo   github,forgejo   angos=Ready
```

```mermaid
flowchart LR
    subgraph W["avec cette RFC"]
        T["team<br/>(dépôt « team », Argo CD)"] -- "Component.spec" --> NS["namespace team-x"]
        O["opérateur de catalogue<br/>(son compte de service)"] -- "lit" --> B["briques du cluster"]
        O -- "lit, jetons en lecture" --> F["Forgejo, GitHub, GitLab"]
        O -- "Component.status,<br/>Resource, droits de lecture" --> NS
        U["développeur"] -- "connexion Dex" --> P["portail<br/>(aucun privilège)"]
        P -- "lit avec le jeton<br/>de l'utilisateur" --> NS
    end
```

Le diagramme montre la séparation : l'opérateur écrit, le portail lit, et le
portail ne lit que ce que l'apiserver accorde à l'utilisateur. Une lecture
interdite est refusée par l'apiserver, pas par le portail.

---

## 2. Motivation

1. **L'état d'un projet est éparpillé sur cinq interfaces.** Le 2026-11-28,
   l'Application `che-user-batleforc-test` est `OutOfSync` / `Degraded`
   [R1]. Rien ne le montre sans aller le chercher.
2. **Deux phases du durcissement attendent un portail** : les phases 7 et 8
   sont marquées « Reporté : attend l'arrivée du platform engineering » [R3].
3. **Le lien projet ↔ brique n'existe que dans la tête de l'exploitant.**
   Les 20 `ForgejoRepository`, 8 `AngosRepository`, 4
   `BatleHubNamespaceClaim` et 13 `AuthentikApplication` [R2] ne se désignent
   pas entre eux.
4. **Un dépôt vit sur plusieurs forges, et rien ne dit s'ils sont d'accord.**
   Les miroirs Forgejo tirent GitHub toutes les 8 h [R6].
5. **Des descripteurs existent déjà, et personne ne les lit.** Quatre dépôts
   portent un `catalog-info.yaml` Backstage depuis 2024 [R12].
6. **Backstage coûte trop pour ce cluster** (décision 1) : Node, PostgreSQL
   et une image à reconstruire par plugin, sur un nœud unique [R4]. Les
   opérateurs Rust du cluster tiennent entre 33 et 44 Mio [R5].
7. **Un portail qui lit tout est un contournement en puissance.** Avec un
   compte de service qui voit tout le cluster, la séparation entre teams ne
   tient qu'au code du portail. Un utilisateur a aujourd'hui des droits dans
   son namespace de workspace et nulle part ailleurs [R14] : c'est ce
   périmètre que le portail doit respecter, pas élargir.

---

## 3. Objectifs / non-objectifs

**Objectifs**

- Une page liste chaque brique déployée, avec sa synchronisation et sa santé.
- Une page liste chaque projet, avec son état dans les briques qui le
  connaissent et sur chaque forge où il vit.
- Le portail ne peut rien lire que l'utilisateur ne puisse lire lui-même.
- Une team déclare ses projets, règle leur visibilité et les partage par un
  commit dans son dépôt « team », sans admin.
- Le catalogue se lit sans le portail : `kubectl get components`.
- Ajouter une brique ou une forge, c'est un adaptateur et un flag dans
  l'opérateur.
- Rien dans cette RFC ne modifie un projet, une brique ou une forge.

**Non-objectifs**

- **Créer un projet (golden path)** : c'est la RFC 0016 de
  weebo-si-hardening (`WeeboSiProject`), qui écrira le `Component` (§6.5).
- **Démarrer des outils de team**, **CI/CD interne** : RFC suivantes.
- **Les workspaces Che** : ils sont personnels. L'utilisateur les lit avec
  son propre jeton, c'est la RFC 0009. L'opérateur ne les recopie pas.
- **La santé des projets, les technologies, la CI, l'accès par onglet** :
  RFC 0008.
- **Une vue d'admin dans le portail** : pas en v1 (décision O1). Les admins
  lisent `catalog-unclaimed` par `kubectl` ou Argo CD.
- **Refuser une déclaration à l'admission** : V2. En v1 l'opérateur écrit un
  état `Ready` et sa raison, visibles dans Argo CD.
- **Regrouper tous les objets d'une team dans son namespace** (espaces
  BatleHub, dépôts angos…) : RFC à part. L'opérateur recopie leur état, ils
  peuvent rester où ils sont.
- **Balayer une organisation entière** sur une forge, **webhooks** des
  forges, **pull requests et issues**.
- **Compatibilité avec les plugins Backstage** : on garde le format du
  descripteur et le vocabulaire.
- **Une base de données** : l'état est dans l'apiserver.

---

## 4. Conception côté utilisateur

### 4.1 Configuration

**La team**, dans son dépôt « team » :

```yaml
apiVersion: catalog.weebo.io/v1alpha1
kind: Component
metadata:
  name: weebodevimage
  namespace: team-weebo
spec:
  locations:
    - forge: github
      slug: batleforc/weebodevimage
  visibility: Team          # ou Public
  sharedWith: [mobile]
```

**Le projet**, dans son dépôt, un `catalog-info.yaml` au format Backstage
[R15], dont `spec.owner` nomme la team :

```yaml
apiVersion: backstage.io/v1alpha1
kind: Component
metadata: { name: weebodevimage }
spec: { type: service, lifecycle: production, owner: weebo }
```

Les quatre descripteurs existants nomment aujourd'hui `owner: WeeboDev`
[R28] : chacun doit passer à `owner: weebo` pour être confirmé (correction
V7, prérequis de §13). L'opérateur ne connaît aucun alias de team.

**L'opérateur**, un fichier TOML sans secret :

```toml
[catalog]
resync = "10m"
public_namespace = "catalog-public"
unclaimed_namespace = "catalog-unclaimed"
public_readers_group = "labsso:weebo_user"

[[forges]]
id = "forgejo"
kind = "forgejo"
base_url = "https://git.weebo.poc"
token_file = "/run/secrets/forges/forgejo"
allowed_owners = ["batleforc-org", "weebo-si-operator", "batlehub"]
poll = "15m"

[[forges]]
id = "github"
kind = "github"
base_url = "https://github.com"
app_id = 123456
app_private_key_file = "/run/secrets/forges/github-app.pem"
allowed_owners = ["batleforc", "weebo-si-operator", "batlehub"]
poll = "15m"

[features.argocd]
enabled = true
namespace = "argocd"

[features.angos]
enabled = false
```

**Le portail** :

```toml
[server]
listen = "0.0.0.0:8080"
public_url = "https://portal.weebo.poc"

[auth]
issuer = "https://dex.weebo.poc"
client_id = "portal"
client_secret_file = "/run/secrets/oidc/client_secret"
kube_audience = "weebo-kube"
session_key_file = "/run/secrets/session/key"

[catalog]
public_namespace = "catalog-public"
```

- `visibility` absent vaut `Team` : le défaut est fermé.
- `sharedWith` absent ou vide : la team propriétaire seule.
- `public_readers_group` nomme le groupe qui lit `catalog-public` : c'est
  lui, « tout utilisateur » dans la suite. Absent, il vaut
  `labsso:weebo_user`, le groupe de toute personne connectée par Dex
  [R16][R21]. Un compte de service n'en fait pas partie (décision V1).
- Une section `[features.<nom>]` absente vaut `enabled = false`.
- `allowed_owners` est obligatoire et non vide. `base_url` ne vient que de
  ce fichier : aucun contenu de dépôt ne peut ajouter un hôte.
- GitHub s'authentifie par une GitHub App (décision Q8), Forgejo et GitLab
  par un jeton.
- Le portail n'a ni forge, ni source, ni flag de brique : il ne connaît que
  les objets du catalogue.

### 4.2 Règles de comportement

**Déclarer un projet**

- Un `Component` dans un namespace de team déclare un projet de cette team.
  Un namespace de team porte `platform.weebo.io/team: <team>` ; le label
  `weebo.io/team: <team>` dit, comme pour un namespace de workspace, à
  quelle team il appartient [R13][R22].
- Le `Component` est écrit par la team, ou pour elle : un `WeeboSiProject`
  du hardening crée le `Component` de son projet (§6.5). Dans les deux cas,
  le projet n'est déclaré qu'à un seul endroit.
- **La propriété se confirme des deux côtés, emplacement par emplacement**
  (correction V3). L'opérateur lit le `catalog-info.yaml` de **chaque**
  emplacement. Un emplacement est confirmé si `spec.owner` y nomme la team
  du namespace (`weebo`, `group:weebo` et `group:default/weebo` sont
  équivalents [R15]).
- Le premier emplacement déclaré décide du projet : s'il n'est pas confirmé,
  `Ready=False`, raison `OwnerNotConfirmed`, et **rien** d'aucun dépôt n'est
  écrit dans l'objet.
- Un autre emplacement non confirmé est listé avec `confirmed: false` et
  **aucun** champ lu sur la forge ; l'objet porte l'avertissement
  `LocationNotConfirmed`. « L'emplacement qui fait foi » est toujours un
  emplacement confirmé.
- Un emplacement hors `allowed_owners` n'est jamais demandé à la forge :
  `Ready=False`, raison `LocationNotAllowed`.
- Le nom Kubernetes de l'objet est l'identifiant du projet dans le catalogue.
  Le `metadata.name` du descripteur n'est qu'un titre.

**Ce que l'opérateur écrit dans `status`**

- `conditions` (`Ready` et sa raison, au format du kit [R7]).
- `descriptor` : titre, description, type, cycle de vie, système, tags,
  liens. Seul `kind: Component` est lu ; le reste est compté et ignoré.
- `locations` : pour chaque emplacement, visibilité sur la forge, branche
  par défaut, commit de tête, archivé, confirmé. L'heure de lecture n'y est
  pas : elle changerait à chaque passe et réécrirait chaque objet. Elle est
  dans l'index (§5.4, correction V5).
- Un avertissement (`UnknownTeam`, `LocationNotConfirmed`) est une condition
  de plus, dont le type est la raison ; `Ready` reste vrai. Le kit en fait
  un événement `Normal` [R24].
- `facets` : l'état du projet dans chaque brique.

**Un dépôt sur plusieurs forges**

- Les emplacements viennent de `spec.locations`, du miroir Forgejo
  (`spec.migrate.cloneAddr` d'un `ForgejoRepository` [R6]), de l'annotation
  Backstage `github.com/project-slug` [R15] et de
  `catalog.weebo.io/locations: "<forge>:<slug>,…"`.
- Un emplacement que la team n'a pas déclaré elle-même n'est rattaché que
  s'il est **confirmé** : son descripteur nomme la même team. Un miroir l'est
  par construction tant que les `ForgejoRepository` ne sont écrits que par
  les admins, ce qui est le cas aujourd'hui [R6]. Le jour où une team peut
  en écrire un (H3, §6.5), un miroir se confirme comme les autres.
- Deux emplacements au même commit sont « à jour ».

**Facettes**

- Une brique rattache un objet au projet par l'URL de dépôt normalisée
  (`repoURL` d'une `Application`), ou par le label
  `catalog.weebo.io/component: <namespace>.<nom>` sur son CR.
- Le rattachement par label n'est accepté que depuis un namespace de la team
  propriétaire, ou un namespace sans team (la plateforme).
- État : la condition `Ready` du kit pour les CR weebo [R7] ;
  `status.sync.status` et `status.health.status` pour Argo CD [R1].
- Un projet connu d'aucune brique a des facettes vides. Rien n'est une
  erreur.

**Briques de plateforme**

- Une `Application` Argo CD qui porte `catalog.weebo.io/visibility: public`
  devient un `Resource` dans `catalog-public`. Les autres deviennent des
  `Resource` dans `catalog-unclaimed`, que seuls les admins lisent.
- Une `Application` qui déploie un projet connu est une facette de ce
  projet, pas un `Resource`.
- Une brique a un propriétaire : la team nommée par le label
  `catalog.weebo.io/owner` de son `Application`, ou, pour une brique
  globale, le groupe `weebo_moderator` (décision R5 de la RFC 0008, qui s'en
  sert pour les onglets sensibles).

**Qui lit quoi : c'est le RBAC qui le dit**

| Objet | Qui a le droit de le lire |
| --- | --- |
| `Component` dans `team-x` | les membres de la team `x` |
| le même, `visibility: Public` | en plus, tout utilisateur : l'opérateur en tient une copie dans `catalog-public`, nommée `<namespace>.<nom>` pour que deux teams ne se marchent pas dessus |
| le même, `sharedWith: [y]` | en plus, les membres de `y`, sur cet objet seulement, par son nom |
| `Resource` dans `catalog-public` | tout utilisateur |
| tout ce qui est dans `catalog-unclaimed` | les admins, par leurs droits habituels |

- Les droits sont donnés **personne par personne**, d'après les
  `WeeboSiUser` (`spec.team`, `spec.active`) [R13]. Retirer quelqu'un de sa
  team lui retire ses droits à la réconciliation suivante.
- **Retirer quelqu'un, c'est `active: false`, ou supprimer son
  `WeeboSiUser`.** Effacer son entrée des values de weebo-si ne supprime pas
  l'objet : l'Application ne purge pas [R13]. Sans l'un de ces deux gestes,
  ses droits restent (§10.2).
- Un `WeeboSiUser` sans e-mail n'a pas d'identité pour l'apiserver : il
  n'obtient aucun droit, et il est compté dans
  `catalog_users_without_identity`.
- Un dépôt de la liste des miroirs que personne n'a déclaré devient un
  `Component` dans `catalog-unclaimed`.
- Le portail ne décide rien : il demande, l'apiserver répond. Une lecture
  refusée devient un `404`, identique à l'inexistant.

**Session**

- La connexion passe par Dex, comme celle de Che [R16]. Le jeton obtenu est
  celui que l'apiserver accepte (audience `weebo-kube`) [R17].
- La session **est** ce jeton. À son expiration, le portail renvoie vers Dex,
  ce qui est silencieux tant que la session Authentik tient.
- La durée du jeton est un réglage de Dex, exposé dans les values du chart
  (décision O2). Le portail n'en impose aucune : il suit l'expiration du
  jeton qu'il reçoit.

### 4.3 Validation

Refusé à l'écriture, par le schéma du CRD (visible dans Argo CD) :

| Condition | Raison |
| --- | --- |
| `spec.locations` vide, `forge` ou `slug` mal formé | rien à lire |
| `visibility` hors de `Team` / `Public`, plus de 16 `sharedWith` | bornes |

Refusé au démarrage de l'opérateur ou du portail :

| Condition | Raison |
| --- | --- |
| `allowed_owners` vide, `base_url` hors `https://`, deux forges au même hôte | la borne de ce qu'un jeton peut servir à lire |
| `app_id` sans clé RSA lisible | ne pas retomber en anonyme sans le dire |
| `[auth]` incomplet, `session_key_file` de moins de 64 octets | pas de portail ouvert, pas de session forgeable |

Dit par l'état de l'objet (`Ready=False`), donc visible dans Argo CD et par
`kubectl` :

| Raison | Quand |
| --- | --- |
| `OwnerNotConfirmed` | le descripteur ne nomme pas la team du namespace, ou il n'y a pas de descripteur |
| `LocationNotAllowed` | emplacement hors `allowed_owners`, ou forge inconnue |
| `NotATeamNamespace` | le namespace ne porte pas `platform.weebo.io/team` |
| `DescriptorInvalid` | YAML illisible ou trop gros |
| `ForgeUnreachable` | la forge ne répond pas, ou refuse l'opérateur ; le dernier état lu est gardé |
| `UnknownTeam` (avertissement, `Ready` reste vrai) | une team de `sharedWith` n'existe pas : elle est ignorée |
| `LocationNotConfirmed` (avertissement, `Ready` reste vrai) | un emplacement autre que le premier n'est pas confirmé : rien n'en est lu |

Ce que chaque réponse d'une forge entraîne (correction V6) :

| Réponse | Lue comme | Effet |
| --- | --- | --- |
| dépôt lisible, descripteur présent, mauvais propriétaire | refus de la team | `OwnerNotConfirmed`, fermé tout de suite |
| dépôt lisible, fichier `catalog-info.yaml` absent (`404` sur le fichier) | pas de confirmation | `OwnerNotConfirmed`, fermé tout de suite |
| `404` ou `401` sur le dépôt lui-même, `5xx`, délai dépassé | la forge ou l'accès de l'opérateur | `ForgeUnreachable`, état gardé |
| `429`, ou `403` avec un quota épuisé (`x-ratelimit-remaining: 0`, `Retry-After`) | quota | `ForgeUnreachable`, état gardé, attente |

Une GitHub App désinstallée répond `404` sur chaque dépôt : c'est une panne
d'accès, pas un retrait de propriété, et elle ne vide donc aucun projet.

### 4.4 Surface d'API

Spécification générée par utoipa, client du front généré par HeyApi. Chaque
appel est relayé à l'apiserver **avec le jeton de l'appelant**.

| Méthode | Chemin | Auth | Limite |
| --- | --- | --- | --- |
| GET | `/auth/login`, `/auth/callback` | aucune, `state` + PKCE | 10 / min / IP |
| POST | `/auth/logout` | session | — |
| GET | `/api/v1/me` | session | — |
| GET | `/api/v1/components` | session ; ce que l'apiserver accorde | 100 par page |
| GET | `/api/v1/components/{namespace}/{name}` | session ; `404` si l'apiserver refuse | — |
| GET | `/api/v1/resources` | session | 100 par page |
| GET | `/healthz`, `/readyz`, `/metrics` | aucune, port interne | — |

L'opérateur n'expose que la santé et les métriques, sur un port interne.

### 4.5 Maquettes

**Non connecté**

```text
┌ Weebo-SI ────────────────────────────────────────────────────┐
│              [ Se connecter ]                                │
└──────────────────────────────────────────────────────────────┘
```

**Projets — nominal**

```text
┌ Weebo-SI ──────────────────────────── batleforc · weebo ▾ ───┐
│ [Projets] [Briques]                    Rechercher : [______] │
├──────────────────────────────────────────────────────────────┤
│ Projet           Team     Forges          Argo CD   angos    │
│ weebo-forgejo    weebo    github forgejo  Synced    Ready    │
│ weebodevimage    weebo    github forgejo  —         Ready    │
│ app-mobile       mobile   forgejo         Synced    —        │
│   partagé avec vous                                          │
│ dev-cli          weebo    non confirmé : OwnerNotConfirmed   │
├──────────────────────────────────────────────────────────────┤
│ 4 projets · mis à jour par l'opérateur le 29/11 à 21:58      │
└──────────────────────────────────────────────────────────────┘
```

Décide : les projets de sa team, ceux qu'on lui a partagés (dits en mots :
`↗` ne veut dire que « lien externe ») et les projets publics dans une même
liste, avec la team propriétaire. Un projet `Ready=False` reste dans la
liste de sa team, avec sa raison à la place de son état ; sa fiche montre la
raison et le message de la condition, et rien d'autre.

**Fiche projet**

```text
│ weebodevimage                    Component · service · production │
│ Team : weebo     Visibilité : team · partagé avec : mobile        │
│                                                                   │
│ Emplacements                                                      │
│   github   batleforc/weebodevimage ↗      public  main  a1b2c3d   │
│   forgejo  batleforc-org/WeeboDevImage ↗  public  main  9f8e7d6   │
│            miroir · en retard sur github                          │
│                                                                   │
│ angos    Ready   batleforc/weebodevimage ↗                        │
│ Argo CD  —                                                        │
│                                                  lu à 21:58       │
```

**Ce que voit la team dans Argo CD pour une déclaration refusée**

```text
Component team-mobile/weebodevimage        Ready=False
  OwnerNotConfirmed: catalog-info.yaml of github:batleforc/weebodevimage
  names "weebo" as owner, not "mobile".
```

Décide : le refus arrive là où la team a fait son commit, avec la raison, en
anglais comme les messages des autres opérateurs (§11). Il dit quelle team
le dépôt nomme : c'est le risque résiduel accepté de T5.

**Projets — vide**

```text
│ Aucun projet public, et aucun pour la team « weebo ».        │
│ Déclarez-en un : docs/user-guide/decrire-son-projet          │
```

**Briques — avec une brique dégradée**

```text
│ Brique                    Sync        Santé      Lien        │
│ eclipse-che-operator      OutOfSync   Healthy    Argo CD ↗   │
│ … 40 autres, toutes Synced / Healthy            [Afficher]   │
```

**Catalogue périmé**

```text
│ ⚠ L'opérateur de catalogue n'a rien écrit depuis le 29/11    │
│   à 21:10. Ce que vous voyez date de cette heure.            │
```

Décide : le bandeau s'affiche quand le battement de l'index (§5.4) a plus de
trois fois `resync`, soit 30 min par défaut.

**Apiserver injoignable**

```text
│ Le cluster ne répond pas. Le catalogue n'est pas lisible     │
│ pour le moment.                          [ Réessayer ]       │
```

**Connexion refusée par Dex (hors du groupe autorisé, décision O7)**

```text
│ Votre compte n'a pas accès au portail.                       │
```

**Refus**

```text
│ 404 — Cette page n'existe pas, ou vous n'y avez pas accès.   │
```

**Session expirée, Dex injoignable**

```text
│ Votre session a expiré et la reconnexion a échoué.           │
│ [ Réessayer ]                                                │
```

---

## 5. Architecture

### 5.1 Deux programmes, deux identités

```mermaid
graph TD
    subgraph OP["opérateur de catalogue (1 pod, 1 compte de service)"]
        S["sources : argocd, forgejo-cr,<br/>angos, batlehub, authentik"]
        FG["forges : forgejo, github, gitlab"]
        C["cœur : confirmation,<br/>jointure, emplacements"]
        A["accès : Role et RoleBinding<br/>de lecture du catalogue"]
        S --> C
        FG --> C
        C --> A
    end
    subgraph PO["portail (aucun droit)"]
        AU["portal-auth : Dex, session"]
        H["portal-http : relais vers l'apiserver<br/>avec le jeton de l'appelant"]
        AU --> H
    end
    OP -- "écrit Component.status,<br/>Resource, droits" --> K["kube-apiserver"]
    H -- "lit, jeton utilisateur" --> K
    K -- "RBAC" --> D{"autorisé ?"}
```

Le diagramme montre que les deux programmes ne se parlent pas. Ils ne
partagent que l'apiserver, et c'est lui qui tranche chaque lecture.

**Invariants.**

- Le portail n'a pas de client Kubernetes à lui : la seule façon de
  construire un client est `KubeClient::for_viewer(&Viewer)`, qui prend le
  jeton de la session. Deux choses le tiennent, car en Rust rien n'empêche
  d'appeler `kube::Client::try_default()` : ce constructeur est interdit par
  la règle `disallowed-methods` de clippy dans les crates du portail, et le
  pod du portail ne monte aucun jeton de compte de service
  (`automountServiceAccountToken: false`). Aucun code du portail ne peut
  donc lire avec une autre identité.
- L'opérateur n'écrit rien d'un dépôt dans un `Component` tant que la
  propriété n'est pas confirmée. Déclarer le dépôt d'un autre ne fait rien
  apprendre.
- L'opérateur ne peut distribuer que la lecture du catalogue, et **c'est
  une politique d'admission qui le tient** (décision V2). Le RBAC seul ne
  suffit pas : Kubernetes laisse créer un `Role` ou un `RoleBinding` vers
  tout ce que l'on détient soi-même [R18], et l'opérateur détient aussi
  l'écriture du catalogue et la lecture de ce qu'il observe. Une
  `ValidatingAdmissionPolicy` `catalog-operator-grants`, posée par le chart,
  refuse donc à son compte tout `RoleBinding` dont le `roleRef` n'est pas un
  rôle de lecture du catalogue, et tout `Role` qui porte autre chose que
  `get`, `list`, `watch` sur les kinds de `catalog.weebo.io`, ou `get` sur
  la `ConfigMap` d'index. Elle échoue fermée (`failurePolicy: Fail`).

### 5.2 Connexion et requête

```mermaid
sequenceDiagram
    participant B as navigateur
    participant P as portail
    participant X as Dex
    participant K as kube-apiserver
    B->>P: GET /api/v1/components (sans session)
    P-->>B: 401
    B->>P: GET /auth/login
    P-->>B: 302 vers Dex (scope audience:server:client_id:weebo-kube)
    B->>X: connexion (Authentik derrière)
    X-->>B: 302 /auth/callback?code
    B->>P: GET /auth/callback
    P->>X: échange du code (secret client + PKCE)
    X-->>P: jeton, aud = weebo-kube, azp = portal
    P-->>B: cookie chiffré contenant ce jeton
    B->>P: GET /api/v1/components
    P->>K: list components (Authorization: le jeton de l'utilisateur)
    K-->>P: ce que le RBAC accorde
    P-->>B: 200
```

Le diagramme montre que le portail ne présente jamais une autre identité que
celle de l'utilisateur, et que c'est le même jeton que celui de `kubectl`.

### 5.3 Du commit de la team à la lecture d'une autre team

```mermaid
flowchart TD
    C["Component dans team-a"] --> N{"namespace de team,<br/>pas de workspace ?"}
    N -->|non| R1["Ready=False<br/>NotATeamNamespace"]
    N -->|oui| L{"emplacement dans<br/>allowed_owners ?"}
    L -->|non| R2["Ready=False<br/>LocationNotAllowed<br/>(aucun appel à la forge)"]
    L -->|oui| O{"le descripteur<br/>nomme la team a ?"}
    O -->|non| R3["Ready=False<br/>OwnerNotConfirmed<br/>(status vide)"]
    O -->|oui| S["status rempli"]
    S --> V{"visibility"}
    V -->|Public| P["copie dans catalog-public"]
    V -->|Team| M["lecture pour les<br/>membres de a"]
    S --> SH{"sharedWith ?"}
    SH -->|"oui : b"| RB["Role nommé + RoleBinding<br/>pour les membres de b"]
```

Le diagramme montre les trois refus, tous avant qu'une donnée du dépôt soit
écrite, et les trois façons dont un droit de lecture naît.

### 5.4 Comment le portail trouve ce qu'on peut lire

Kubernetes ne sait pas répondre à « liste-moi tout ce que j'ai le droit de
voir ». Le portail fait donc, avec le jeton de l'utilisateur :

1. `list components` et `list resources` dans `catalog-public` ;
2. pour chaque namespace de team (leur liste est publiée par l'opérateur dans
   la `ConfigMap` `catalog-index` de `catalog-public`) : `list components`.
   Autorisé pour sa propre team, refusé pour les autres ;
3. là où c'est refusé : une `SelfSubjectRulesReview` sur ce namespace, pour
   connaître les objets nommés qu'on lui a partagés, puis un `get` de chacun.
   Un droit de lecture restreint à des noms ne permet pas de lister sans
   préciser le nom [R18].

La `SelfSubjectRulesReview` sert ici à découvrir, pas à autoriser : la
documentation prévient qu'elle peut être incomplète [R19]. Un objet qu'elle
oublierait manque à la liste, il n'est jamais montré à tort.

**L'index `catalog-index`** porte deux choses : la liste des namespaces de
team, et un **battement** : l'heure de la dernière passe de chaque source
et de chaque forge, écrite par l'opérateur à chaque `resync`, qu'il ait
trouvé un changement ou non. C'est la seule écriture périodique du
catalogue, et c'est elle que le portail affiche comme « mis à jour à » et
dont il tire le bandeau « périmé » (§4.5). Une heure calme et un opérateur
arrêté ne se ressemblent donc pas (correction V5).

Une fiche demandée par `/api/v1/components/{namespace}/{name}` est lue dans
son namespace ; si l'apiserver refuse, le portail tente la copie publique
`catalog-public/<namespace>.<name>` avant de répondre `404`.

### 5.5 Modèle d'entités

| Kind | Écrit par | Où |
| --- | --- | --- |
| `Component` (déclaré) | la team (`spec`), l'opérateur (`status`) | `team-<nom>` |
| `Component` (copie publique) | l'opérateur | `catalog-public`, nommée `<namespace>.<nom>`, label `catalog.weebo.io/origin: published`. Seuls `spec` et `status` sont recopiés, aucune annotation |
| `Component` (découvert, non déclaré) | l'opérateur | `catalog-unclaimed`, label `origin: discovered` |
| `Resource` | l'opérateur | `catalog-public` ou `catalog-unclaimed` |

Un objet qui porte le label `origin` n'est jamais réconcilié comme une
déclaration : une copie ne produit pas de copie.

`Group` et `User` ne sont pas des objets du catalogue : ce sont les
`WeeboSiTeam` et `WeeboSiUser` du hardening.

---

## 6. Conception détaillée

### 6.1 Dépôt `weebo-portail`, mono-dépôt

- Créé depuis `weebo-base` [R9]. Il recopie cette RFC dans `docs/rfc/`.
- Deux binaires : `catalog-operator` et `portal`. Une crate `catalog-api`
  porte les types des CRD, partagée par les deux.
- L'opérateur suit la disposition hexagonale du kit : `domain`,
  `application`, `adapters-inbound`, `adapters-outbound`, `api`, `operator`,
  `crdgen`, `testkit` [R8][R10]. Il utilise `weebo-kit-runtime` (contrôleur,
  élection de leader, statuts, événements) et le chart `weebo-operator-lib`.
- Le portail : `portal-auth`, `portal-http`, et `ui/` (Vue 3, TypeScript
  strict, Vite), servie en fichiers statiques par le binaire.
- Lints et profils de `weebo-good-practice`.

### 6.2 L'opérateur de catalogue

- **Un pod, un compte de service** (décision Q33). Le même processus lit des
  fichiers venus d'Internet et crée des droits de lecture. §7 dit ce qui
  borne ce compte et ce qui reste accepté.
- Sources Kubernetes, une par flag : `applications.argoproj.io`,
  `forgejorepositories`, `angosrepositories`, `batlehubnamespaceclaims`,
  `authentikapplications`, et toujours `weebositeams`, `weebosiusers`, les
  namespaces et les `components`.
- Forges : trois petits clients de lecture, un par `kind`. Le client généré
  `forgejo-client` de weebo-forgejo n'entre pas dans les dépendances : il
  expose tous les appels d'écriture (décision O3 de la RFC 0008).
- Bornes des forges : 10 s par appel, 4 appels simultanés, descripteur de
  64 Kio et 16 documents au plus, redirections non suivies, requêtes
  conditionnelles, attente sur un `429` ou un quota épuisé (§4.3).
- Une forge n'est lue qu'à sa cadence `poll`, dans un cache par forge. Les
  réconciliations du kit, plus fréquentes (300 s en régime établi [R24]),
  lisent ce cache et ne déclenchent aucun appel.
- GitHub : une GitHub App, `Contents: read` et `Metadata: read`, sans
  webhook. Le jeton d'installation (une heure) est gardé en mémoire. L'App
  est installée sur des **dépôts choisis**, pas sur toute l'organisation.
- Droits de lecture : un `ClusterRole` `catalog-reader` (`get`, `list`,
  `watch` sur `components` et `resources`). L'opérateur crée, par
  namespace, un `RoleBinding` vers ce rôle pour les membres de la team ; par
  partage, un `Role` restreint au nom de l'objet et son `RoleBinding`. Les
  sujets sont les identités `labsso:<e-mail>` des `WeeboSiUser`, les mêmes
  que celles des namespaces de workspace [R14].
- Dans `catalog-public`, deux liaisons **statiques, posées par le chart** et
  non par l'opérateur : `catalog-reader`, et un `Role` `catalog-index-reader`
  (`get` sur la seule `ConfigMap` `catalog-index`), tous deux pour le groupe
  `public_readers_group` (décision V1). Le compte de l'opérateur a
  l'écriture de cette seule `ConfigMap`, par son nom.
- **Nettoyage** (correction V4). Une référence de propriétaire ne tient que
  dans un même namespace : Kubernetes traite comme absent un propriétaire
  d'un autre namespace, et supprime l'objet [R23]. Donc :
  - dans le namespace du `Component` (ses `Role` et `RoleBinding` de
    partage), une référence de propriétaire ;
  - ailleurs (la copie publique), aucune référence : un label
    `catalog.weebo.io/source: <namespace>.<nom>`, un *finalizer* du kit sur
    le `Component` qui supprime la copie avant de le laisser partir [R24],
    et à chaque passe un balayage par label qui retire toute copie dont la
    source n'existe plus ou n'est plus `Public` ;
  - le `RoleBinding` de team d'un namespace n'appartient à aucun
    `Component` : il porte le label de l'opérateur, et suit la liste des
    `WeeboSiUser`.
- **Le droit d'écrire du RBAC n'est pas donné sur tout le cluster.** Un
  `ClusterRole` `catalog-operator-rbac` (`roles` et `rolebindings`) est lié
  au compte de l'opérateur par un `RoleBinding` **dans chaque namespace de
  team**, posé avec le namespace : à la main aujourd'hui, par le hardening
  demain (H1, §6.5). Hors des namespaces de team, l'opérateur ne peut ni
  créer ni supprimer un droit ; en particulier pas dans un namespace de
  workspace.
- Tout ce que l'opérateur crée a un nom déterministe et le label
  `app.kubernetes.io/managed-by: catalog-operator`.

### 6.3 Le portail

- OIDC, flux *authorization code* avec PKCE, client confidentiel de Dex,
  scopes `openid email profile groups audience:server:client_id:weebo-kube`.
- Il vérifie le jeton lui-même avant de s'en servir : signature, émetteur,
  expiration, `aud` contient `weebo-kube`, **`azp` vaut `portal`** [R17].
  Le jeton vit dans le même type `Secret` que les identifiants de forge
  (T10) : il ne se formate pas, donc ne se journalise pas (T16).
- Session : un cookie chiffré et authentifié `__Host-portal`, `Secure`,
  `HttpOnly`, `SameSite=Lax`, qui contient le jeton et expire avec lui. Pas
  de *refresh token*.
- Aucun cache entre utilisateurs. Un cache par session, de quelques
  secondes, évite de rejouer §5.4 à chaque clic.
- Le compte de service du portail n'a **aucun** rôle en v1 (décision O3).

### 6.4 weebo-si et les prérequis

- **Le chart vit dans ce dépôt**, `deploy/charts/weebo-portail`, et les CRD
  dans `deploy/crd`, comme pour les autres opérateurs [R8] : c'est ce qui
  permet de tester son rendu dans la CI d'ici (correction V8). Il porte les
  deux Deployments, les CRD, le `ClusterRole` de l'opérateur,
  `catalog-reader`, `catalog-index-reader`, la politique
  `catalog-operator-grants` et les `CiliumNetworkPolicy`.
  `2.argo/helm/portal`, dans weebo-si, l'enveloppe : ses values, les
  namespaces `catalog-public` et `catalog-unclaimed`, les `ExternalSecret`.
- Le chart du kit accorde par défaut les `Secret` de tout le cluster au
  compte d'un opérateur [R24]. Celui-ci règle **`clusterSecrets: false`** et
  liste ses `clusterRules` une à une ; sans cela §6.P.10 est faux.
- Sortie réseau : le portail vers l'apiserver et Dex, **rien vers
  Internet** ; l'opérateur vers l'apiserver, et par FQDN vers
  `api.github.com` et `gitlab.com` (décision Q9). `git.weebo.poc` et
  `dex.weebo.poc` ne s'atteignent pas par FQDN : CoreDNS réécrit tout
  `*.weebo.poc` vers le service Traefik [R25]. Ces deux-là passent par une
  règle `toEndpoints` vers Traefik, comme dans les charts existants. Le pod
  de l'opérateur, qui lit du YAML venu d'Internet, peut donc joindre
  Traefik : c'est dit en T7.
- Dex, dans `2.argo/helm/auth/main/templates/dex/dex.yaml` [R20] : un client
  statique `portal`, et `portal` ajouté aux `trustedPeers` de `weebo-kube`,
  comme `che-cluster` l'est déjà [R16][R17]. Dex ne lit dans Vault que
  `mv/dex/*`, et son rôle Vault est lié à une liste fixe de namespaces
  [R26] : le secret du client est donc écrit à **deux** chemins,
  `mv/dex/portal` pour Dex et `mv/portal/oidc` pour le portail, et le
  namespace `portal` s'ajoute au rôle Vault dans `2.terra/vault`. Sans cela,
  l'unique réplique de Dex, qui sert aussi Che et `kubectl`, ne redémarre
  pas.
- La durée des jetons (`expiry.idTokens`) devient une value du chart de Dex.
  **Absente, le chart ne rend aucun bloc `expiry`** : fusionner ce
  changement ne modifie rien pour Che ni pour `kubectl`. Aujourd'hui rien
  n'est configuré, c'est la valeur par défaut de Dex qui s'applique [R20].
  Ce réglage est global ; une valeur plus courte que l'intervalle de
  renouvellement de Che déconnecterait ses utilisateurs (à mesurer, §15).
- L'`AppProject` de weebo-si liste ses namespaces un par un [R26] : il gagne
  `portal`, `catalog-public` et `catalog-unclaimed`, et les kinds
  `Namespace`, `CustomResourceDefinition`, `ClusterRole`,
  `ValidatingAdmissionPolicy` et sa liaison.
- **Les namespaces de team** sont ceux de la RFC 0016 de
  weebo-si-hardening [R22] : `team-<nom>`, labels `platform.weebo.io/team`
  et `weebo.io/team`. Le dépôt « team » de cette RFC est son dépôt de
  déclaration (`<team>/platform`). À terme, le hardening crée le namespace,
  le dépôt, l'`AppProject` et l'`Application` à partir de la `WeeboSiTeam`
  (§6.5). **En attendant**, weebo-si les pose à la main pour la team
  `weebo` (décisions Q39 et O9). L'`AppProject` n'autorise que ce dépôt, ce
  namespace, et deux kinds : `WeeboSiProject` et `Component`.
- `2.argo/app/templates/*.yaml` : le label
  `catalog.weebo.io/visibility: public` sur les Applications de plateforme.
- Vault : `mv/portal/session`, `mv/portal/oidc`, `mv/portal/forges/<id>`,
  `mv/portal/forges/github-app`.

### 6.5 Ce qui est demandé à weebo-si-hardening

Trois changements, hors de ce dépôt. Aucun n'a encore de RFC ni de ticket
côté hardening.

| # | Changement | Pourquoi | Sans lui |
| --- | --- | --- | --- |
| H1 | Implémenter la partie « team » de sa RFC 0016 : créer, pour chaque `WeeboSiTeam` qui déclare des projets, le namespace `team-<team>`, le dépôt de déclaration, l'`AppProject` et l'`Application` | une team doit pouvoir exister sans commit dans weebo-si (règle P4) | weebo-si pose ces quatre objets à la main, team par team |
| H2 | Ajouter le kind `catalog.weebo.io/Component` à la liste des kinds que cet `AppProject` autorise | la RFC 0016 n'autorise que `WeeboSiProject` [R22] ; une team doit aussi pouvoir déclarer un dépôt existant | la team ne peut déclarer un projet que par un `WeeboSiProject` |
| H3 | Faire écrire par `WeeboSiProject` le `Component` de son projet, dans le même namespace, avec `spec.locations` tiré de `spec.source` et de son miroir | un projet ne se déclare qu'une fois (règle P14) | la team écrit deux objets pour le même projet |

Ce que la RFC 0016 devrait recevoir comme amendements, puisqu'elle est en
`Draft` : la mention du kind `Component` dans la liste blanche de
l'`AppProject` ; `Component` dans la table « ce qui est créé par projet » ;
et la visibilité (`visibility`, `sharedWith`, `tabs`), que le
`WeeboSiProject` doit pouvoir porter pour la recopier dans le `Component`.

Deux faits relevés dans le hardening, à garder en tête :

- **Le label `weebo.io/team` sur un namespace de team ne déclenche rien
  aujourd'hui.** Les neuf features actives exigent le label de workspace
  `hardening.weebo.io/workspace-namespace`, et aucun webhook ne vise les
  `RoleBinding` ni les kinds du catalogue [R22]. Mais ces gardes sont des
  sélecteurs dans les values de weebo-si, pas dans le code : en retirer un
  ferait entrer le namespace de team dans le périmètre de la feature. La RFC
  0020 du hardening note déjà ce risque pour un namespace mal étiqueté.
- **Le namespace des outils de team** (`team-<team>-tools`, RFC 0020 du
  hardening) est un autre namespace, avec son propre label. Il n'a rien à
  voir avec celui-ci.

Le quatrième changement demandé au hardening est dans la RFC 0009 (§6.3) :
écrire sur le `DevWorkspace` les avertissements d'admission et ce qui est
accordé.

### 6.P Preuve face à un vrai client

Clients : Firefox, `curl`, `kubectl` avec le kubeconfig OIDC d'un
utilisateur, `git.weebo.poc` et `github.com`. Observations **attendues**,
§18 dira ce qui a été vu.

1. `curl -si https://portal.weebo.poc/api/v1/components` sans cookie → `401`.
2. Un commit ajoute un `Component` dans le dépôt « team » de `weebo` → après
   synchronisation, `kubectl get component -n team-weebo` montre
   `Ready=True`, et la fiche du portail montre ses emplacements.
3. Le même utilisateur, avec son kubeconfig, obtient par `kubectl get
   components -n team-weebo` puis `-n catalog-public` exactement la liste
   que le portail lui affiche, aux objets partagés par nom près. `kubectl
   get components -A` lui répond `Forbidden` : ses droits sont par
   namespace.
4. Un commit poussé sur GitHub avant la passe du miroir → la fiche dit « en
   retard sur github » ; après, « à jour ».
5. **Refus.** La team `mobile` déclare un `Component` vers un dépôt dont le
   descripteur nomme `weebo` → `Ready=False`, `OwnerNotConfirmed`, `status`
   sans aucun champ du dépôt. **Et en second emplacement** d'un projet par
   ailleurs confirmé → `confirmed: false`, `LocationNotConfirmed`, aucun
   champ de ce dépôt, aucun appel de statut vers lui.
6. **Refus.** Un `Component` vers `github:torvalds/linux` →
   `LocationNotAllowed`, aucun appel vers ce dépôt dans le log de
   l'opérateur.
7. **Refus.** Un utilisateur de `mobile` demande
   `/api/v1/components/team-weebo/weebodevimage` sans partage → `404`. Le log
   d'audit de l'apiserver montre un `403` pour **son** identité, pas pour un
   compte de service.
8. `sharedWith: [mobile]` ajouté par un commit → le même appel répond `200`
   après réconciliation. Le commit inverse → `404`.
9. **Refus.** `kubectl auth can-i --as=system:serviceaccount:portal:portal
   --list` → aucun droit sur les objets du catalogue ni ailleurs.
10. **Refus.** `kubectl auth can-i` pour le compte de l'opérateur : `get
    secrets`, `create pods`, `patch applications` → `no` ; `create
    rolebindings` vers `cluster-admin` → refusé par l'apiserver ; un
    `RoleBinding` vers un rôle qui donne `update components`, que son compte
    détient → refusé par la politique `catalog-operator-grants`.
11. **Refus.** Depuis le pod du portail, `curl https://api.github.com` →
    délai dépassé, `DROP` dans Hubble.
12. **Refus.** Un jeton Dex émis pour Che (`azp: che-cluster`) glissé dans un
    cookie de session → `401`.
13. `kubectl scale deploy catalog-operator --replicas=0` → le portail
    affiche le catalogue avec le bandeau « périmé ». Remis à `1`, tout se
    remet à jour sans intervention.
14. Un `Component` `Public` supprimé de Git → sa copie
    `catalog-public/team-weebo.<nom>` disparaît avec lui. Deux teams avec un
    projet public du même nom → deux copies distinctes.

Ces observations demandent une seconde team (`mobile`) et un utilisateur
dans chacune : ce sont des prérequis de §13.

**Volontairement intact** :

- les opérateurs weebo et leurs CRD ;
- l'`AuthenticationConfiguration` de l'apiserver : aucun émetteur ajouté ;
- les `catalog-info.yaml` existants : leur format est lu tel quel, seul leur
  `spec.owner` doit nommer la team (V7) ;
- Che : le portail prend le même chemin d'authentification, il ne le change
  pas ;
- les workspaces : ni lus ni recopiés par l'opérateur.

---

## 7. Sécurité

**Niveau :** high — le portail détient, le temps d'une session, un jeton qui
vaut l'identité de l'utilisateur dans le cluster ; l'opérateur lit du contenu
venu d'Internet et crée des droits de lecture ; il détient les identifiants
des forges.

### 7.1 Modèle de menace

Biens : les jetons des utilisateurs connectés, le contenu et l'existence des
dépôts privés, les identifiants des forges, la justesse du RBAC du
catalogue. Acteurs : un utilisateur d'une autre team, un contributeur d'un
dépôt, un membre d'une team qui écrit dans son dépôt « team », un workspace
compromis, une forge qui ment. Entrées contrôlées par un attaquant : les
requêtes et cookies, le `catalog-info.yaml`, le `spec` d'un `Component`, les
labels des CR, les réponses des forges.

```mermaid
flowchart LR
    U["non fiable :<br/>navigateur"] -- "F1 : session = jeton Dex" --> P["portail"]
    P -- "F2 : jeton de l'utilisateur" --> K["kube-apiserver<br/>(RBAC)"]
    T["semi-fiable :<br/>dépôt « team »"] -- "F3 : Component.spec" --> K
    O["opérateur"] -- "F4 : compte de service" --> K
    O -- "F5 : lecture, hôtes fixes" --> F["forges"]
    D["non fiable :<br/>contributeurs"] -- "F6 : catalog-info.yaml" --> F
    P -- "F7 : OIDC" --> X["Dex"]
```

| # | Menace (STRIDE) | Où | Parade | Risque résiduel |
| --- | --- | --- | --- | --- |
| T1 | Divulgation : un utilisateur lit le projet d'une autre team par le portail | F2 | le portail n'a pas d'identité propre (`KubeClient::for_viewer`) : l'apiserver refuse pour l'utilisateur | une erreur dans les droits créés par l'opérateur (T6) |
| T2 | Usurpation : vol du cookie de session, donc du jeton de l'utilisateur | F1 | cookie `__Host-`, `HttpOnly`, `Secure`, chiffré ; CSP `default-src 'self'` ; durée du jeton Dex ; aucun *refresh token* | **le voleur a les droits de la victime dans le cluster** : dans son namespace de workspace, lecture des secrets, suppression de pods [R14]. Accepté par l'exploitant (décision Q13) ; borné par la durée du jeton, réglable dans Dex (décision O2) |
| T3 | Usurpation : rejouer un code, fixer une session, présenter le jeton d'un autre client | F1, F7 | `state`, `nonce`, PKCE ; vérification de la signature, de `aud` et de **`azp`** | aucun connu |
| T4 | Élévation : le portail compromis agit dans le cluster | F2 | aucun droit propre, aucun jeton de compte de service monté ; le client relais n'expose que `get`, `list` et la création d'une `SelfSubjectRulesReview`, qui ne lit que les droits de l'appelant | l'attaquant utilise les jetons des sessions actives pendant la compromission, avec tous leurs droits, pas seulement la lecture |
| T5 | Élévation : une team déclare le dépôt d'une autre pour le lire, en premier emplacement ou en second | F3, F5 | chaque emplacement est confirmé séparément par son descripteur ; rien d'un emplacement non confirmé n'est écrit ; `allowed_owners` | le message d'erreur dit quelle team le dépôt nomme ; accepté |
| T6 | Élévation : l'opérateur crée un droit trop large | F4 | la politique d'admission `catalog-operator-grants` refuse à son compte tout `Role` ou `RoleBinding` hors de la lecture du catalogue (§5.1) ; `clusterSecrets: false` ; rôles restreints au nom ; test qui compare les droits créés à `sharedWith` | un bogue de l'opérateur ouvre un projet du catalogue à la mauvaise team ; jamais autre chose que le catalogue. Son compte peut aussi **supprimer** les `Role` et `RoleBinding` des namespaces de team, les siens ou non : une panne, pas une fuite |
| T7 | Élévation : du YAML piégé venu d'Internet prend la main sur l'opérateur, qui crée des droits | F6, F4 | analyseur strict et borné (64 Kio, 16 documents, alias refusés), cible de fuzz ; la politique de T6 ; sortie réseau limitée aux forges et à Traefik ; App GitHub installée sur des dépôts choisis | **un seul pod fait les deux** (décision Q33) : une exécution de code dans l'opérateur donne la lecture de tout le catalogue et des briques qu'il observe, **et les identifiants des forges** (§7.4), donc la lecture de tout dépôt, privé compris, où l'App est installée, avec `api.github.com` comme chemin de sortie. Accepté par l'exploitant |
| T8 | Falsification : SSRF par un slug ou une redirection | F5 | hôte toujours pris dans la configuration ; `Slug::parse` ; redirections non suivies | aucun connu |
| T9 | Falsification : HTML ou lien hostile dans un descripteur | F6 | Vue échappe par défaut, `v-html` interdit par lint ; liens `https://` seulement | un lien `https` vers un site hostile |
| T10 | Divulgation : un identifiant de forge dans un log ou un `status` | opérateur | type `Secret` sans `Debug` ni `Serialize` ; erreurs de forge réduites à un code | aucun connu |
| T11 | Élévation : un identifiant de forge sert à écrire | F5 | App et jetons en lecture ; clients à `GET` seulement | une App mal créée |
| T12 | Usurpation : un CR d'une autre team se rattache à un projet par label | F4 | label accepté seulement depuis un namespace de la team propriétaire ou sans team | un CR de plateforme mal labellisé |
| T13 | Falsification : un `Component` posé à la main, ou dans un namespace de workspace | F3 | `NotATeamNamespace` ; seuls Argo CD et les admins écrivent dans `team-<nom>` | un admin peut tout |
| T14 | Déni de service : des centaines de `Component`, ou un quota de forge épuisé | F3, F5 | `ResourceQuota` sur les namespaces de team ; sondage à cadence fixe | une team gêne ses propres projets |
| T15 | Répudiation : une lecture sans trace | F2 | l'audit de l'apiserver enregistre chaque lecture **au nom de l'utilisateur** | aucun : c'est mieux qu'un journal tenu par le portail |
| T16 | Divulgation : le jeton d'un utilisateur dans un log du portail | portail | le jeton vit dans le type `Secret`, sans `Debug` ni `Display` ; les erreurs du relais ne citent ni en-tête ni cookie ; le label `route` des métriques est le gabarit de la route, jamais le chemin | aucun connu |

### 7.2 Authentification et autorisation

- L'autorisation n'est pas dans le portail. Il n'existe aucune fonction
  « a-t-il le droit » dans son code : il relaie, l'apiserver répond.
- Toute route `/api/` exige l'extracteur `Viewer`, seul à pouvoir fabriquer
  un client Kubernetes.
- Refus par défaut : `visibility` absent vaut `Team` ; un `Component` non
  confirmé ne contient rien ; sans `WeeboSiUser` actif, on ne lit que
  `catalog-public`.
- Un admin connecté normalement n'a pas de droit d'admin : l'apiserver
  retire `weebo_admin` des jetons Dex [R16]. Il n'y a pas de vue d'admin en
  v1 (décision O1).

### 7.3 Entrées et injection

- Portail : `namespace` et `name` validés au format DNS avant d'être relayés.
- Opérateur : descripteur analysé dans un type strict, chaînes bornées ;
  `Slug::parse` est le seul constructeur d'un slug.
- Pas de SQL, pas de shell, pas de gabarit côté serveur.

### 7.4 Secrets et cryptographie

| Secret | Qui le détient | Rotation |
| --- | --- | --- |
| secret du client Dex `portal` | portail | à la main, avec la configuration de Dex |
| clé de session | portail | à la main ; déconnecte tout le monde |
| jetons des utilisateurs | portail, dans leur cookie seulement, jamais écrits | expiration du jeton |
| jeton Forgejo, jeton GitLab | opérateur | à l'expiration |
| clé privée de la GitHub App | opérateur | à la main dans GitHub |

Le portail ne détient aucun identifiant de forge. L'opérateur ne détient
aucun jeton d'utilisateur.

### 7.5 Abus et épuisement de ressources

- `/auth/*` : 10 par minute et par IP. 64 requêtes simultanées, 10 s chacune.
- Une page du portail coûte à l'apiserver quelques appels **au nom de
  l'utilisateur** (§5.4) ; ils sont soumis à son équité de débit, pas à
  celle d'un compte partagé.
- Aucun utilisateur ne peut déclencher un appel vers une forge.

### 7.6 Défenses existantes qui tiennent toujours

- Le Traefik interne n'est pas joignable d'Internet (RFC 0006, Draft).
- PSA `restricted`, KubeArmor et le refus réseau par défaut.
- La séparation des deux émetteurs de l'apiserver, et le second facteur du
  compte admin [R16].

---

## 8. Chaîne d'approvisionnement

Versions fixées en phase 0 (lot 0, 2026-11-29), `task audit` vert
(`cargo audit`, `cargo deny`, `pnpm audit --audit-level high`, `trivy fs`).
Une crate pas encore utilisée n'est pas dans `Cargo.lock` : sa version est
fixée ici, et son audit commence avec son premier usage (elle entre alors
dans `[workspace.dependencies]`).

| Dépendance / image / outil | Version | Pourquoi celle-ci | Licence | CVE (`task audit`) | Maintenance |
| --- | --- | --- | --- | --- | --- |
| `kube`, `k8s-openapi`, `tokio`, `serde` | `kube` 5.2.0, `k8s-openapi` 0.29.0 (`v1_37`), `tokio` 1.54.1, `serde` 1 : celles du kit | déjà dans tous les opérateurs [R10] | Apache-2.0 (`kube`, `k8s-openapi`), MIT (`tokio`), MIT / Apache-2.0 (`serde`) | aucune (lot 0) | actives |
| `weebo-kit-*`, chart `weebo-operator-lib` | `v0.33.0` (git, étiquette) ; seul `weebo-kit-testkit` est utilisé au lot 0 | contrôleur, statuts, événements, chart | MIT | aucune (lot 0) | maison |
| `serde_yaml_bw` | 2.5 (2.5.8), celle du hardening | analyse du descripteur ; déjà utilisée [R8] | MIT / Apache-2.0 | audit à son entrée (lot 2) | active |
| `axum`, `utoipa` | `axum` 0.8.9, `utoipa` 6.0.0, `utoipa-axum` 0.3.0, `utoipa-scalar` 0.4.0 | serveur et OpenAPI du portail | MIT (`axum`), MIT / Apache-2.0 (`utoipa*`) | `utoipa` : aucune (lot 0) ; les autres à leur entrée (lot 1) | actives |
| `openidconnect` | 4.1.0 (`reqwest`, `rustls-tls`, sans défauts) | client OIDC du portail | MIT | audit à son entrée (lot 1) | active |
| `reqwest` avec rustls | 0.13.5 (`rustls`, sans défauts) | forges (opérateur), Dex (portail) | MIT / Apache-2.0 | audit à son entrée (lot 1) | active |
| `jsonwebtoken` | 12.0.0 | JWT de la GitHub App | MIT | audit à son entrée (lot 5) | active |
| cookie chiffré : `cookie`, jar privé | 0.18.3 (`private`) | AEAD éprouvé | MIT / Apache-2.0 | audit à son entrée (lot 1) | active |
| Vue 3, Vite, TypeScript, `@hey-api/openapi-ts` | Vue 3.5.46, Vite 8.4.0, TypeScript 6.0.3 (pas 7 : `@hey-api/openapi-ts` 0.99 casse sous 7), `@hey-api/openapi-ts` 0.99.0, axios 1.21.1, pnpm 10.33.0 | décision Q2, règle maison | MIT | aucune high/critical ; `js-yaml` forcé en 4.3.2 (`ui/pnpm-workspace.yaml`), `@hey-api/json-schema-ref-parser` 1.4.4 épinglant 4.2.0 vulnérable ; 2 avis *moderate* restent | actives |
| image de base | `gcr.io/distroless/static-debian13:nonroot` par digest ; build `rust:1.100-slim-trixie`, `node:24-slim`, par digest | un binaire musl statique, pas de shell | — | `trivy` en CI (job `image`) | — |
| `cargo-fuzz` | `latest` par mise | cibles de fuzz (nightly hors mise) | MIT / Apache-2.0 | — | active |
| `trybuild` | 1.0.125 (dev-dependency, entre avec T10/T16) | tests « ne compile pas » | MIT / Apache-2.0 | audit à son entrée (lot 1) | active |

- **Build et release** : deux images depuis le même dépôt, `Containerfile`
  multi-étapes avec cargo-chef. Actions épinglées par SHA.
- **Mises à jour** : Dependabot et le workflow hebdomadaire `update.yml`,
  tous deux hérités du gabarit `weebo-base`.
- **Outils de test** : `cargo-fuzz` (cibles de fuzz, toolchain nightly) et
  `trybuild` (le test « ne compile pas » de T10 et T16), choisis et audités
  en phase 0.
- Ce tableau a été rempli au lot 0 (2026-11-29) ; le fait 1 de §15,
  « À confirmer », est donc établi pour ce qui est utilisé, et le reste à
  l'entrée de chaque crate.

---

## 9. Données et vie privée

| Donnée | Personnelle ? | Stockée où | Durée | Qui la lit | Sort de l'instance ? |
| --- | --- | --- | --- | --- | --- |
| jeton de l'utilisateur (e-mail, groupes) | oui | son cookie chiffré | celle du jeton | le portail | non |
| identités `labsso:<e-mail>` dans les `RoleBinding` du catalogue | oui | apiserver | tant que la personne est dans la team | qui peut lire les `RoleBinding` du namespace | non |
| lectures du catalogue | oui | audit de l'apiserver | celle de l'audit | admins | non |
| contenu des descripteurs | non, sauf ce que l'auteur y écrit | `Component.status` | vie de l'objet | selon le RBAC | non |
| requêtes vers GitHub et GitLab | non : identité de l'opérateur | — | — | la forge | oui : le nom des dépôts lus |

- Les e-mails dans des `RoleBinding` existent déjà dans les namespaces de
  workspace [R14] ; cette RFC en ajoute dans les namespaces de team.
- L'effacement d'une personne se fait en retirant son `WeeboSiUser` :
  l'opérateur retire ses droits.
- Le front ne charge rien d'externe.

---

## 10. Exploitation

### 10.1 Observabilité

- **Opérateur** : les métriques du kit (réconciliations, erreurs), plus
  `catalog_source_up{source}`, `catalog_forge_up{forge}`,
  `catalog_forge_requests_total{forge,status}`,
  `catalog_components{ready}`, `catalog_grants`.
- **Portail** : `portal_logins_total{result}`,
  `portal_http_requests_total{route,status}`,
  `portal_kube_requests_total{verb,status}`.
- **État** : la condition `Ready` de chaque objet, lisible dans Argo CD.
- **Audit** : celui de l'apiserver, au nom de l'utilisateur.
- **Alertes** : aucune qui réveille. Des tiles ClickStack sur les `*_up`.

### 10.2 Modes de défaillance

| Panne | Détectée par | Comportement | Reprise |
| --- | --- | --- | --- |
| Dex ou Authentik en panne | `portal_logins_total{result="error"}` | fermé : pas de nouvelle session, pas de renouvellement | retour de Dex |
| apiserver injoignable | `portal_kube_requests_total` | le portail n'affiche rien : il n'a pas de copie | automatique |
| opérateur arrêté | battement de l'index qui vieillit, bandeau | le catalogue reste lisible et daté ; **les droits ne changent plus** : un partage retiré dans Git reste effectif jusqu'au retour, et la copie publique d'un projet repassé en `Team` reste lisible. Un `Component` supprimé attend son *finalizer* | relancer l'opérateur |
| forge injoignable, jeton refusé, App désinstallée, quota épuisé | `catalog_forge_up`, `ForgeUnreachable` | dernier état gardé ; aucun droit ne change. **Ouvert** : un accès de forge retiré exprès laisse le dernier état lu dans le cluster, sans limite d'âge | passe suivante ; pour effacer, supprimer le `Component` |
| entrée d'un utilisateur effacée des values, sans `active: false` | rien : le `WeeboSiUser` existe toujours | **ouvert** : ses droits restent (§4.2) | `active: false`, ou supprimer l'objet à la main |
| source Kubernetes bloquée (CRD d'une brique absent ou changé) | `catalog_source_up`, battement de cette source | les facettes de cette brique gardent leur dernier état | corriger la source |
| Dex en panne pendant une session | — | les sessions ouvertes tiennent jusqu'à l'expiration de leur jeton, tant que le portail a les clés de Dex en mémoire ; un portail redémarré pendant la panne refuse tout (`/readyz` rouge) | retour de Dex |
| descripteur devenu invalide, ou `spec.owner` changé | `Ready=False` | **fermé** : `status` vidé, copie publique et partages retirés | corriger le dépôt |
| `WeeboSiUser` retiré | réconciliation | ses droits sur le catalogue sont retirés | — |
| clé de session changée | pic de `401` | tout le monde se reconnecte | automatique |

Trois cas sont ouverts : l'opérateur arrêté, où un retrait de partage ou de
publication attend son retour ; un accès de forge retiré, qui laisse le
dernier état lu ; un utilisateur effacé des values sans être désactivé.
C'est dit ici pour que l'exploitant sache qu'un opérateur en panne se
répare avant un retrait de droit, ou que le `RoleBinding` se supprime à la
main.

**Sauvegarde.** Rien du catalogue n'est à sauvegarder : les déclarations
sont dans Git, et tout le reste se reconstruit depuis les sources. Une
restauration perd seulement le dernier état gardé d'une forge alors
injoignable.

### 10.3 Performances et capacité

- **Objets** : une vingtaine de `Component` et une soixantaine de `Resource`
  aujourd'hui [R1][R2], plus les copies publiques. C'est négligeable pour
  etcd.
- **Opérateur** : budget de 64 Mio, comme les autres opérateurs du kit [R5],
  mesuré par `weebo-kit-perf`.
- **Portail** : budget de 48 Mio. Il ne garde rien de durable : le cache par
  session et les compteurs de limite de débit sont en mémoire, bornés, et
  propres à chaque réplique.
- **Apiserver** : par page, un `list` par namespace de team plus une revue
  de droits par namespace refusé (§5.4). Avec une team, trois ou quatre
  appels. Le coût croît avec le nombre de teams : à mesurer avant d'en avoir
  une dizaine.
- **Forges** : 20 dépôts sur deux forges, deux appels, toutes les 15 min :
  320 appels par heure au plus.
- **Mono-réplique** pour l'opérateur (élection de leader du kit prête pour
  plusieurs nœuds) ; le portail est sans état.

---

## 11. Autres sujets

- **Accessibilité** : RGAA 4 / WCAG 2.1 AA, vérifié par l'agent
  `accessibilite-check`.
- **Internationalisation** : français en v1, chaînes dans un fichier de
  messages. Les raisons des conditions (`OwnerNotConfirmed`) sont des codes ;
  leur message est en anglais, comme ceux des autres opérateurs.
- **Écoconception** : pas de sondage par le navigateur, pas de ressource
  externe, requêtes conditionnelles vers les forges.
- **Conformité** : aucun contrôle touché.
- **Licence** : celle du gabarit `weebo-base`.
- **Documentation** : une page du User Guide « Décrire son projet », la
  référence des CRD générée par `@weebo/operator-docs`, et les
  bonnes pratiques de weebo-si (`0.docs/content/docs/platform`, règle H14).

---

## 12. Alternatives écartées

| Alternative | Pourquoi écartée |
| --- | --- |
| Backstage | Node + PostgreSQL + une image par plugin, sur un nœud unique (décision 1) |
| Dashboard Che + pages de doc | aucun état croisé, pas de socle pour les phases 7 et 8 |
| **Le premier texte de cette RFC** : un compte de service qui lit tout, un catalogue en mémoire, un filtre `visible_to` dans le portail | écarté par la décision Q13. La séparation entre teams ne tenait qu'au code du portail, et un portail compromis lisait tout le cluster |
| Se faire passer pour l'utilisateur depuis un compte de service | un compte capable de devenir n'importe qui est plus dangereux que celui qu'on voulait éviter (Q13) |
| Ajouter un émetteur à l'apiserver pour le portail | touche la configuration machine de Talos, et fait de tout jeton du portail une clé du cluster, alors que le chemin de Che existe |
| Forward-auth Authentik, puis OIDC direct sur Authentik | le jeton d'Authentik n'est pas accepté par l'apiserver [R16] ; avec Q13 il faut un jeton qui l'est |
| Trois pods, un compte par travail | recommandé par les auteurs. Écarté par la décision Q33 : un seul pod suffit ; le risque est dit en T7 |
| Un opérateur dans un dépôt à part | recommandé par les auteurs. Écarté par la décision Q32 : mono-dépôt |
| Deux objets par projet (`CatalogAccess` + un objet généré) | un seul `Component` porte la déclaration et le résultat (décision Q34) |
| Visibilité en annotations du `catalog-info.yaml` | quiconque pousse sur la branche par défaut aurait réglé la visibilité (décision Q12) |
| Un groupe Authentik par team | un groupe de plus à tenir, et un retrait qui attend l'expiration du jeton (décision Q36) |
| Un namespace par projet | des dizaines de namespaces pour gagner un `list` simple |
| Un cache partagé dans le portail pour le public | un compte de service de plus à justifier ; reporté (décision O3) |
| Une durée de jeton imposée par la RFC | écarté par l'exploitant : le réglage reste configurable (décision O2) |
| Une vue d'admin avec le jeton `kube-admin` | un jeton `cluster-admin` dans un cookie du portail (décision O1) |
| Balayer les organisations des forges | la liste des projets est celle que les teams déclarent |
| Un jeton GitHub personnel | lié à une personne, il expire (décision Q8) |

---

## 13. Déploiement et compatibilité

- **Sans configuration** : rien n'est déployé, aucune brique ne dépend du
  catalogue.
- **Migration** : aucune donnée. Les labels `catalog.weebo.io/*` sont
  additifs. Les 20 dépôts en miroir apparaissent dans `catalog-unclaimed`
  tant qu'aucune team ne les déclare.
- **Prérequis** : le client Dex `portal`, sa confiance avec `weebo-kube`,
  son secret aux deux chemins Vault et le namespace `portal` dans le rôle
  Vault (§6.4) ; `portal.weebo.poc` ; l'entrée de l'`AppProject` de weebo-si
  (§6.4) ; un namespace, un dépôt de déclaration et un `AppProject` pour la
  team `weebo`, posés à la main tant que le hardening ne les crée pas
  (§6.5) ; les identifiants des forges dans Vault ; les règles de sortie de
  l'opérateur ; `owner: weebo` dans les quatre descripteurs existants (V7) ;
  pour la preuve de §6.P, une seconde team et un utilisateur dans chacune.
- Ajouter le client Dex et des règles réseau change les pages générées de
  `0.docs` : `task docs:authflow` et `task docs:netflow` sont à relancer
  dans weebo-si, sinon sa CI rougit.
- **Passage au hardening** (H1) : quand il créera le namespace de team et
  son `AppProject`, les objets posés à la main sont d'abord retirés de
  weebo-si, pour qu'Argo CD et l'opérateur du hardening ne se les disputent
  pas.
- **Retour arrière** (correction V9). Supprimer l'Application ne suffit
  pas : les Applications de weebo-si ne suppriment pas en cascade, et le
  chart du kit marque les CRD « à garder » [R24]. Dans l'ordre : mettre
  l'opérateur à zéro réplique ; supprimer ses `Role`, `RoleBinding` et
  copies par le label `app.kubernetes.io/managed-by=catalog-operator` ;
  supprimer l'Application ; supprimer les CRD à la main, **ce qui supprime
  aussi les `Component` déclarés par les teams** et rend leurs Applications
  `OutOfSync` tant que leur dépôt en contient ; révoquer les identifiants
  des forges et le client Dex.
- **Par étapes** : les flags de l'opérateur. On commence sans forge.

---

## 14. Plan de test

- **Unitaire** (`domain`) : normalisation d'URL, analyse du descripteur (les
  fichiers réels de [R12] en fixtures), confirmation de propriété,
  rattachement des emplacements, calcul des droits attendus à partir de
  `visibility`, `sharedWith` et des `WeeboSiUser`.
- **Intégration** (envtest du kit) : chaque réconciliation, CRD présent et
  absent ; **le RBAC réel** : un client par identité de test lit ce qu'il
  doit et se voit refuser le reste.
- **Ce qu'envtest ne sait pas faire** (correction V10). Celui du kit n'a ni
  authentification OIDC, ni audit, ni contrôleurs (donc ni ramasse-miettes
  ni calcul de quota), et n'offre qu'un client admin et un client de compte
  de service [R24]. Donc :
  - les identités de test sont obtenues par **usurpation**
    (`Impersonate-User: labsso:<e-mail>`), par une petite aide ajoutée au
    testkit en phase 0. **L'usurpation n'existe que dans les tests** : l'aide
    vit dans la crate `testkit`, qui n'est qu'une dépendance de test, et
    s'appuie sur le client admin d'envtest. Ni le portail ni l'opérateur ne
    s'en servent, et aucun de leurs rôles ne porte le verbe `impersonate` :
    c'est l'alternative écartée en §12 (décision Q13), et le rendu du chart
    le vérifie ;
  - le relais d'un vrai jeton Dex, l'audit au nom de l'utilisateur (T1,
    T15), le quota (T14) et la suppression en cascade se prouvent sur le
    cluster, dans §6.P ;
  - le nettoyage des copies ne dépend pas du ramasse-miettes (finalizer et
    balayage, §6.2) : lui se teste dans envtest.
- **Forges** : chaque client contre des réponses enregistrées (200, 304,
  401, 403 de quota, 404 du dépôt, 404 du fichier, 429, redirection) ;
  Forgejo réel en conteneur.
- **Portail** : OIDC contre un Dex de test ; relais contre envtest, où le
  test fournit un client déjà usurpé à la place du jeton. Le code du portail
  ne contient aucun chemin d'usurpation.
- **Chart** : rendu testé ici (`helm template`) : aucun droit pour le compte
  du portail, pas de `secrets` pour celui de l'opérateur, le verbe
  `impersonate` dans aucun rôle, la politique d'admission présente.
- **Preuve** : §6.P.
- **Sécurité**, un test négatif par ligne de §7.1 :
  - T1 : avec envtest, l'utilisateur d'une autre team reçoit `404` du
    portail ; que l'apiserver a vu son identité se lit dans l'audit du
    cluster (§6.P.7) ;
  - T2 : cookie modifié ou expiré → `401` ; en-têtes du cookie vérifiés ;
  - T3 : `state`, `nonce`, `aud` faux, `azp` d'un autre client → refus ;
  - T4 : le compte du portail n'a aucun droit (rendu du chart) ; le client
    relais n'expose que `get`, `list` et la revue de ses propres droits ;
  - T5 : déclaration du dépôt d'une autre team → `status` vide ; le même
    dépôt en second emplacement → `confirmed: false`, aucun champ ;
  - T6 : pour chaque combinaison de `visibility` et `sharedWith`, les droits
    créés sont exactement ceux attendus ; retrait → droits supprimés ; le
    compte de l'opérateur tente de lier un rôle qui donne `update
    components`, puis `get applications` → refusé par la politique
    (envtest) ; `Component` supprimé ou repassé en `Team` → copie retirée ;
  - T7 : YAML à alias, 65 Kio, 17 documents → erreur bornée ; fuzz ; le
    compte de l'opérateur ne peut pas lier `cluster-admin` (envtest) ;
  - T8 : slugs `../x`, `a/b?x`, hôte dans le slug, réponse `302` → refusés ;
  - T9 : `<script>` dans un titre, `javascript:` dans un lien → neutralisés ;
  - T10 : `{:?}` d'un `Secret` ne compile pas ;
  - T11 : les clients de forge n'exposent que `get` ;
  - T12 : label depuis le namespace d'une autre team → non rattaché ;
  - T13 : `Component` dans un namespace de workspace → `NotATeamNamespace` ;
  - T14 : au-delà du quota du namespace → refus de l'apiserver (sur le
    cluster) ;
  - T15 : l'audit du cluster porte l'identité de l'utilisateur (§6.P.7) ;
  - T16 : `{:?}` du jeton ne compile pas ; après une requête refusée, le log
    du portail ne contient ni le jeton ni le cookie.
- **Audit** : `task audit` vert.
- **Suites existantes** inchangées : `task hardening:witness`, et la CI de
  weebo-si (rendu des charts, `helm lint`, kubeconform, dérive de la doc
  générée). Une connexion à Che et un `kubectl` OIDC sont rejoués après le
  changement de Dex.

---

## 15. Décisions et questions ouvertes

### Tranchées

| # | Question | Décision |
| --- | --- | --- |
| 1 | Sur quel socle ? | **Une brique maison, Rust + front TS, hexagonale à feature flags, créée depuis `weebo-base`** (2026-11-28) |
| 2 | Quel premier périmètre ? | **Le catalogue, en lecture seule** (2026-11-28) |
| 3 | Par quoi commencer ? | **Cette RFC, transmise au futur dépôt** (2026-11-28) |
| Q1 | Forward-auth ou OIDC natif ? | **OIDC direct** (2026-11-28). Précisée par Q29 : l'émetteur est Dex |
| Q2 | Quel framework pour le front ? | **Vue.js** (2026-11-28) |
| Q3 | Visibilité plus fine que admin / non-admin ? | **Par team, dès la v1** (2026-11-28) |
| Q4 | `catalog-info.yaml` dans les dépôts ? | **Oui, sur Forgejo, GitHub et GitLab, un dépôt pouvant vivre sur plusieurs forges** (2026-11-28) |
| Q5 | Le nom ? | **`portal.weebo.poc`**. Le dépôt a été créé sous le nom `weebo-portail` (2026-11-29) |
| Q6 | Où vit la RFC ? | **Dans le futur dépôt** (2026-11-28) |
| Q7 | Une team par projet, sans partage ? | **Une seule team propriétaire, qui règle la visibilité et partage** (2026-11-28) |
| Q8 | Jeton personnel ou GitHub App ? | **GitHub App** (2026-11-28) |
| Q9 | Sortie réseau vers les forges ? | **Règle FQDN Cilium** (2026-11-28) |
| Q10 | Durée de session ? | 8 h sans *refresh token* (2026-11-28). **Remplacée par Q29** : la session dure ce que dure le jeton Dex |
| Q11 | Quelle cible GitLab ? | **gitlab.com, dépôt de test public, en phase 3** (2026-11-28) |
| Q12 | Par quoi la team règle-t-elle ses droits ? | Un CRD déclaratif, lecture seule en v1, refus en V2 (2026-11-28). **Précisée par Q34 et Q37** |
| Q13 | Avec quelle identité le portail lit-il ? | **Il n'emprunte aucune identité et utilise le jeton de l'utilisateur pour tout, quitte à le faire se reconnecter.** Renverse l'architecture du premier texte (2026-11-29) |
| Q26 | Qui fait ce qui demande une autre identité ? | **Un opérateur, qui fait toute la synchronisation, avec ses comptes isolés de celui du portail.** Le portail peut garder un jeton en lecture, à condition qu'il ne permette de contourner aucun droit (2026-11-29). **Amendée par la RFC 0010 (décision 24)** : pour le self-service, le portail tient le temps d'une requête un jeton OAuth2 Forgejo de la personne, jamais gardé |
| Q27 | Où vit le catalogue ? | **En objets Kubernetes, écrits par l'opérateur** (2026-11-29) |
| Q28 | Comment la visibilité est-elle appliquée ? | **Par le RBAC Kubernetes, par namespace de team** (2026-11-29) |
| Q29 | Par où se connecte-t-on ? | **Par Dex, comme Che ; la session est le jeton ; le compte admin reste à part** (2026-11-29) |
| Q30 | Cette RFC est-elle réécrite ? | **Oui, avant d'être acceptée** (2026-11-29) |
| Q31 | Que peut lire le jeton propre du portail ? | Seulement ce que tout utilisateur connecté peut lire : même rôle, vérifié par test (2026-11-29). **Dépassée par O3** : le portail n'a aucun jeton propre en v1 |
| Q32 | Où vit l'opérateur ? | **Dans le même dépôt que le portail.** Contre la recommandation des auteurs (dépôt à part) (2026-11-29) |
| Q33 | Combien de pods ? | **Un seul.** Contre la recommandation des auteurs (trois) ; risque en T7 (2026-11-29) |
| Q34 | Combien d'objets par projet ? | **Un seul, `Component`, qui remplace `CatalogAccess`** (2026-11-29) |
| Q35 | Public et partage ciblé ? | **Copie dans un namespace commun ; partage par un droit nommé** (2026-11-29) |
| Q36 | À qui sont donnés les droits ? | **Personne par personne, d'après les `WeeboSiUser`** (2026-11-29) |
| Q37 | Un état dès la v1 ? | **Oui : `Ready` et sa raison. Le refus à l'admission reste en V2** (2026-11-29) |
| Q38 | Faut-il déplacer les objets existants ? | **Non : seul le namespace de team est un prérequis** (2026-11-29) |
| Q39 | Qui crée les namespaces de team ? | **weebo-si les crée ; weebo-si-hardening et le chart des teams les remplissent** (2026-11-29). **Précisée par O9** : c'est l'étape provisoire |

| O1 | Une vue d'admin ? | **Pas en v1.** On y revient quand il existera une identité d'admin en lecture seule (2026-11-29) |
| O2 | Quelle durée pour les jetons Dex ? | **Configurable, pas imposée** : une value du chart de Dex. Contre la recommandation des auteurs (une heure fixe). Les auteurs conseillent toujours une valeur courte, puisque c'est la fenêtre d'un cookie volé (2026-11-29) |
| O3 | Un jeton propre au portail ? | **Aucun en v1.** À ajouter seulement si la mesure le demande (2026-11-29) |
| O4 | La copie publique ? | **Un `Component` ordinaire, marqué par un label** (2026-11-29) |
| O5 | Le passage à l'échelle de la découverte ? | **Tel quel, à mesurer** ; un index par utilisateur au-delà d'une dizaine de teams (2026-11-29) |
| O6 | Où se configurent les clients Dex ? | **Relevé** : `2.argo/helm/auth/main/templates/dex/dex.yaml` [R20] |

| O7 | Qui peut se connecter au portail ? | **Tel quel pour l'instant** : la connexion par Dex n'est ouverte qu'au groupe `weebo_moderator` [R21], qui lit aussi les onglets sensibles des briques globales (RFC 0008, R5). Sans effet tant qu'un seul compte est dans ce groupe (le cluster a deux `WeeboSiUser` [R2], mais `batleforc-test` n'a que `weebo_user` [R21]) ; **à trancher avant d'accueillir un second développeur**. Acceptée avec la RFC, sur la recommandation des auteurs (2026-11-29) |

| O8 | `Component` et `WeeboSiProject`, deux déclarations ? | **Une seule : le `WeeboSiProject` du hardening crée le `Component`.** Une team qui n'a qu'un dépôt existant écrit le `Component` directement (2026-11-29) |
| O9 | Qui crée le namespace de team et son `AppProject` ? | **La cible est la RFC 0016 du hardening**, où l'opérateur les crée ; weebo-si les pose à la main en attendant (2026-11-29) |
| O10 | Dépôt « team » et dépôt de déclaration ? | **Le même dépôt** ; son `AppProject` autorise `WeeboSiProject` et `Component` (2026-11-29) |
| O11 | À quoi reconnaît-on un namespace de team ? | **Au label `platform.weebo.io/team`** ; `weebo.io/team` dit à quelle team il appartient (2026-11-29) |

Les lignes O1 à O7 sont les questions restées ouvertes à la réécriture ; O8
à O11 viennent de la lecture de weebo-si-hardening. Les numéros Q14 à Q25
appartenaient au premier texte et à la RFC 0008 ; ils ne sont pas repris
ici.

### Revue finale (2026-11-29)

Six relecteurs ont lu les trois RFC à froid, chacun sous un angle :
expérience utilisateur, sécurité, résilience, qualité du code, stabilité,
honnêteté. Deux constats étaient bloquants (V3, V4). V1 et V2 sont des
décisions de l'exploitant ; les autres sont des corrections qui ne changent
aucune décision antérieure.

| # | Constat | Décision ou correction |
| --- | --- | --- |
| V1 | « Tout utilisateur » n'avait pas de sujet RBAC, et rien ne donnait la lecture de l'index | **Le groupe `labsso:weebo_user`, configurable** (`public_readers_group`). Décision de l'exploitant. Liaisons statiques du chart, §6.2 |
| V2 | L'opérateur pouvait distribuer tout ce qu'il détient, pas seulement la lecture du catalogue | **Une `ValidatingAdmissionPolicy` borne ses `Role` et `RoleBinding`.** Décision de l'exploitant. §5.1, T6 |
| V3 | **Bloquant.** La propriété n'était confirmée que sur le premier emplacement : un second emplacement faisait lire le dépôt d'une autre team | **Chaque emplacement est confirmé séparément.** §4.2, T5, §6.P.5 |
| V4 | **Bloquant.** Une référence de propriétaire entre namespaces n'existe pas dans Kubernetes : la copie publique aurait été supprimée en boucle [R23] | **Finalizer et balayage par label** hors du namespace du `Component`. §6.2 |
| V5 | Le bandeau « périmé » n'avait pas de signal, et l'heure de lecture réécrivait chaque objet à chaque passe | **Un battement par source dans l'index `catalog-index`.** §5.4 |
| V6 | Une App désinstallée ou un quota épuisé auraient vidé les projets | **Une table des réponses de forge.** §4.3 |
| V7 | Les quatre descripteurs existants nomment `WeeboDev` : aucun n'aurait été confirmé [R28] | **Ils passent à `owner: weebo`**, prérequis de §13 |
| V8 | Le chart dans weebo-si ne pouvait pas être testé ici, et celui du kit donne les `Secret` par défaut | **Chart dans ce dépôt, `clusterSecrets: false`.** §6.4 |
| V9 | Le retour arrière décrit ne supprimait ni les CRD ni les droits | **La procédure réelle.** §13 |
| V10 | Plusieurs tests demandaient à envtest ce qu'il n'a pas | **Usurpation dans envtest, et seulement dans les tests** (précisé par l'exploitant : jamais dans le portail ni dans l'opérateur) ; le reste sur le cluster. §14 |
| V11 | Deux copies publiques du même nom se seraient écrasées | **Copie nommée `<namespace>.<nom>`.** §5.5 |
| V12 | Une sortie FQDN ne peut pas viser `*.weebo.poc` [R25], et Dex ne lit pas `mv/portal` [R26] | **Sortie par Traefik, secret à deux chemins, rôle Vault.** §6.4 |
| V13 | Effacer un utilisateur des values ne retire aucun droit [R13] | **`active: false` ou suppression de l'objet**, dit en §4.2 et §10.2 |
| V14 | Le jeton de l'utilisateur n'avait pas de ligne de menace côté logs | **T16.** §7.1 |
| V15 | `kubectl get components -A` ne peut pas marcher ; messages de condition maquettés en français ; pas de maquette d'un projet refusé | **§6.P.3 et §4.5 corrigés** |
| V16 | Le risque résiduel de T7 taisait les identifiants des forges | **T7 complété** ; App installée sur des dépôts choisis |

Écartés après vérification : un message unique pour « absent » et « non
confirmé » (le résiduel de T5 est déjà accepté par l'exploitant) ; une durée
de vie maximale pour le dernier état gardé d'une forge (dite comme cas
ouvert en §10.2, sans option de plus).

### Encore ouvertes

Aucune.

### À confirmer à l'implémentation

Ce ne sont pas des décisions, ce sont des faits que la lecture des sources
n'a pas établis.

1. Les versions, licences et avis de sécurité de §8 : relevés en phase 0.
2. La valeur par défaut de `expiry.idTokens` dans Dex [R20], qui est la
   fenêtre d'un cookie volé (T2), et l'intervalle de renouvellement de Che,
   qui en est le plancher.
3. Les phrases de `SelfSubjectRulesReview` [R19] ont été lues par un
   résumé ; l'état vivant du cluster n'a pas été comparé à [R22].
4. `openidconnect` exige par défaut son propre `client_id` dans `aud`, alors
   que le jeton porte `weebo-kube` : scope `audience:server:client_id:portal`
   en plus, ou vérification écrite à la main.
5. Le groupe réellement autorisé à se connecter par Dex : l'application
   `che` de [R21] est `enabled: false` dans ce fichier, la règle vivante n'a
   pas été sondée.
6. Argo CD applique-t-il avec une validation stricte des champs : sinon une
   clé inconnue est retirée en silence, pas refusée.
7. La version de Kubernetes du cluster sert `ValidatingAdmissionPolicy` en
   `v1` (stable depuis la 1.30).

---

## 16. Phases d'implémentation

Chaque phase laisse les deux dépôts verts, et chaque contrôle de §7 arrive
avec la surface qu'il protège.

| Phase | Contenu |
| --- | --- |
| 0 | Dépôt créé depuis `weebo-base`, les deux binaires vides, lints (dont `disallowed-methods`), CI, choix et audit des dépendances (§8), `cargo-fuzz` et `trybuild`, l'aide d'usurpation du testkit (tests seulement), les faits « à confirmer » de §15 |
| 1 | CRD `Resource` ; opérateur avec la source `argocd` ; `catalog-public`, `catalog-unclaimed`, `catalog-reader`, l'index et son battement, la politique `catalog-operator-grants` ; le label `visibility: public` sur les Applications de weebo-si ; portail : connexion Dex, relais, page Briques ; chart, CNP ; prérequis Dex et Vault. Contrôles T2 à T4, T9, T15, T16. **Utile seule** : motivation 1 pour les briques |
| 2 | CRD `Component` ; namespace, dépôt « team » et `AppProject` de la team `weebo` ; source `forgejo-cr` (miroirs, `catalog-unclaimed`) et forge `forgejo`, confirmation de propriété par emplacement, `status`, droits de la team, partages nommés, découverte (§5.4) ; pages Projets et fiche. `visibility: Public` est accepté par le schéma mais sans effet avant la phase 3. Contrôles T1, T5 à T8, T10, T11, T13, T14 |
| 3 | Forges `github` (GitHub App) et `gitlab`, emplacements multiples, écart de miroir, copie publique et son nettoyage |
| 4 | Sources `angos`, `batlehub`, `authentik` ; labels dans les charts de weebo-si. Contrôle T12 ; page du User Guide |

Ensuite, hors de cette RFC : la santé et les onglets (RFC 0008), le tableau
de bord et les workspaces (RFC 0009), le refus à l'admission (V2), le golden
path, les outils de team.

---

## 17. Références et sources

| # | Source | Épinglé à | Appuie |
| --- | --- | --- | --- |
| R1 | `task k -- get applications.argoproj.io -A` : 66 Applications, `che-user-batleforc-test` OutOfSync / Degraded | sonde du 2026-11-28 | §2, §4.2, §10.3 |
| R2 | `task k -- get <crd> -A` : 20 `forgejorepositories`, 8 `angosrepositories`, 4 `batlehubnamespaceclaims`, 13 `authentikapplications`, 1 `weebositeams`, 2 `weebosiusers` | sonde du 2026-11-28 | §2, §10.3 |
| R3 | `0.docs/content/todo/durcissement-workspaces.md:476`, `:578` | weebo-si `8fb775dc` | §2.2 |
| R4 | `task k -- top node` : un nœud, 18 679 Mio utilisés (31 %) | sonde du 2026-11-28 | §2.6 |
| R5 | `task k -- top pod -A` : opérateurs weebo entre 33 et 44 Mio | sonde du 2026-11-28 | §2.6, §10.3 |
| R6 | `2.argo/helm/forgejo/templates/operator/mirrors.yaml:43-62` ; `values.yaml:334-375` (miroirs, `interval: 8h`) | weebo-si `8fb775dc` | §2.4, §4.2 |
| R7 | `crates/weebo-kit-api/src/status.rs:9` (`Condition`, `READY`) | weebo-operator-kit `98bae57` (v0.33.0) | §4.2 |
| R8 | `crates/` de weebo-forgejo (`domain`, `application`, `adapters-*`, `api`, `operator`, `crdgen`, `testkit`), son `deploy/charts` et son `deploy/crd` ; le hardening range ses crates par feature ; `serde_yaml_bw` | weebo-forgejo `5f9b486`, weebo-si-hardening `8440655` | §6.1, §8 |
| R9 | `readme.md` (gabarit, `task template:sync`) | weebo-base `4d190e8` | §6.1 |
| R10 | `README.md` : crates du kit, chart `weebo-operator-lib`, `@weebo/operator-docs` | weebo-operator-kit `98bae57` (v0.33.0) | §6.1, §8, §11 |
| R12 | `catalog-info.yaml` de `dev-cli` (lu en entier), présence dans `Weebo4`, `weebodevhub`, `weebodevimage` | copies locales de 2024-11 à 2025-01, lues le 2026-11-28 | §2.5, §14 |
| R13 | `2.argo/helm/che/hardening/values.yaml:694-702` (`teams`, label `weebo.io/team`), `:896-905` (`users` : `username`, `team`, `active`), `:46-48` (label de namespace de workspace) | weebo-si `8fb775dc` | §4.2 |
| R14 | `kubectl auth can-i` pour l'identité d'un utilisateur : dans son namespace de workspace, `get pods`, `get pods/log`, `get secrets`, `delete pods`, `patch devworkspaces` → oui ; dans celui d'un autre → non ; `RoleBinding` par identité `labsso:<e-mail>` ; seuls les namespaces de workspace portent `weebo.io/team` | sonde du 2026-11-29 | §2.7, §6.2, §7, §9 |
| R15 | Backstage, `descriptor-format.md` et `well-known-annotations.md` (champs requis, formes de `spec.owner`, `github.com/project-slug`) | branche `master`, lus le 2026-11-28 | §4.1, §4.2 |
| R16 | `0.docs/content/docs/security/authentication/kubernetes.mdx` (généré) : deux émetteurs, Dex / `weebo-kube` et Authentik / `kube-admin` ; `weebo_admin` retiré des jetons Dex ; `weebo-kube` a `che-cluster` pour pair de confiance ; `1.pulu-init/main.go:52-125` ; `2.argo/helm/che/sub/templates/che-cluster.yaml:96` (scope `audience:server:client_id:…`) | weebo-si `8fb775dc` | §4.2, §6.3, §6.4, §7.2, §12, §15 |
| R17 | Dex, « Custom scopes, claims and client features » (scope `audience:server:client_id:( client-id )`, `trustedPeers`, `aud` = client cible, `azp` = client demandeur) et « Tokens » (`expiry.idTokens`, pas de défaut indiqué) | `dexidp.io/docs/configuration/`, lus le 2026-11-29 | §4.2, §5.2, §6.3, §15 |
| R18 | Kubernetes, « Using RBAC Authorization » : `list` et `watch` restreints par nom exigent un sélecteur `metadata.name` ; un `RoleBinding` ne se crée que si l'on détient déjà les permissions du rôle, ou le verbe `bind` ; un `RoleBinding` peut référencer un `ClusterRole` | `kubernetes/website`, `rbac.md`, branche `main`, lu le 2026-11-29 | §5.1, §5.4, §7 |
| R19 | Kubernetes, `SelfSubjectRulesReview` : par namespace ; « may be incomplete » ; ne doit pas servir à décider d'une autorisation | `kubernetes.io`, lu le 2026-11-29 **par un résumé** pour ces phrases | §5.4 |
| R20 | `2.argo/helm/auth/main/templates/dex/dex.yaml` ; configuration vivante de Dex (Secret `dex`, clé `config.yaml`, lue sans ses secrets) : pas de bloc `expiry`, clients `weebo-kube` (`trustedPeers: [che-cluster]`) et `che-cluster` | weebo-si `8fb775dc`, sonde du 2026-11-29 ; la valeur par défaut de `idTokens` n'a pas été lue dans la documentation de Dex | §6.4, §15 |
| R21 | `2.argo/helm/auth/sub/values.yaml:645-664` (application `che-cluster`, `accessGroup: weebo_moderator` ; le bloc porte `enabled: false` à la ligne 644, la règle vivante n'a pas été sondée) ; `0.docs/content/docs/security/authentication/groupes.mdx` (`batleforc-test` : `weebo_user` seul) | weebo-si `8fb775dc` | §15 |
| R22 | weebo-si-hardening : `docs/rfc/0016-weebo-si-project.md` (statut `Draft` ; `:74` l'opérateur crée `team-weebo`, un `AppProject` et une `Application` ; `:160-163` labels `platform.weebo.io/team` et `weebo.io/team`, liste blanche réduite à `WeeboSiProject` ; cases d'implémentation toutes vides) ; `docs/rfc/0020-team-tools.md:814` (risque d'un namespace mal étiqueté) ; `crates/weebo-si-crd/src/team.rs:66-78` (le sélecteur de la team dit à qui est un namespace, pas si une feature s'y applique) ; `charts/weebo-si-operator/templates/*webhookconfiguration*.yaml` (aucune règle sur `rolebindings` ni `catalog.weebo.io`) ; weebo-si `2.argo/helm/che/hardening/values.yaml` (sélecteur `workspace-namespace` sur neuf features) et `templates/che-users-project.yaml` | weebo-si-hardening `8440655` (v0.7.0), weebo-si `8fb775dc`, lus le 2026-11-29 par un agent de recherche ; l'état vivant du cluster n'a pas été comparé | §4.2, §6.4, §6.5, §15 |
| R23 | Kubernetes, « Owners and Dependents » : « Cross-namespace owner references are disallowed by design », le propriétaire est traité comme absent et l'objet dépendant peut être supprimé | `kubernetes.io/docs/concepts/overview/working-with-objects/owners-dependents/`, lu le 2026-11-29 par deux relecteurs de la revue finale | §6.2, §15 |
| R24 | Kit : `charts/weebo-operator-lib/templates/_rbac.tpl:61-67` (`secrets` accordés sauf `clusterSecrets: false`), `_all.tpl:88-89` (`helm.sh/resource-policy: keep` sur les CRD) ; `crates/weebo-kit-runtime/src/controller.rs:32` (`STEADY_REQUEUE_SECS = 300`), `:271` (`finalize`), `events.rs:48-72` (événement `Normal` hors `Ready`) ; `crates/weebo-kit-testkit/src/envtest.rs:110,118` (`client`, `client_as_service_account` seulement) | weebo-operator-kit `98bae57` (v0.33.0), lus le 2026-11-29 | §4.2, §6.2, §6.4, §13, §14 |
| R25 | `2.argo/app/templates/dns/coredns.yaml:21-22` : tout `*.weebo.poc` est réécrit vers `traefik.traefik.svc.cluster.local` | weebo-si `8fb775dc` | §6.4 |
| R26 | `2.terra/vault/terra-map/auth-base.tf:38` (politique de lecture limitée à `mv/<namespace du pod>/*`), `:105-106` (rôle `auth-read`, liste fixe de namespaces, sans `portal`) ; `2.argo/app/values.yaml:128-131` (namespaces de l'`AppProject` listés un par un) | weebo-si `8fb775dc` | §6.4, §13 |
| R27 | `0.docs/content/docs/platform/index.mdx:32-245` : les règles citées par leur nom, P3, P4, P8, P14, H1, H10, H13, H14 | weebo-si `8fb775dc` | §3, §6.5, §11 |
| R28 | `catalog-info.yaml` : `spec.owner: WeeboDev` dans les quatre dépôts | dev-cli `40f141f` (ligne 27), weebodevimage `0fd2b50` (ligne 22), Weebo4 `ee27c4e` (ligne 37), weebodevhub `815dfaf` (ligne 21), lus le 2026-11-29 | §4.1, §13, §15 |

Sans entrée ici, une affirmation est le raisonnement des auteurs. C'est le
cas des API des trois forges, des codes qu'elles renvoient (§4.3), de la
syntaxe d'une `ValidatingAdmissionPolicy`, de l'échange de jeton d'une GitHub
App, des
crates candidates de §8, et de toutes les observations de §6.P, qui sont des
prévisions.
