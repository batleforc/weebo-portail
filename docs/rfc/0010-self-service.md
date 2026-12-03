# RFC 0010 — Le self-service : demander un objet de plateforme depuis le portail

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Implemented (2026-11-29, code livré ; pas encore déployé, voir §18) |
| Short       | Self-service                                                  |
| Settles     | Comment un développeur obtient un objet de plateforme depuis le portail, sous sa propre identité, sans que le portail gagne un droit propre |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5 (texte), Claude Fable 5.2 (§18)               |
| Created     | 2026-11-29                                                    |
| Supersedes  | —                                                             |
| Touches     | `crates/catalog-api`, `crates/domain`, `crates/application`, `crates/adapters-outbound`, `crates/adapters-inbound`, `crates/portal-auth`, `crates/portal-http`, `ui`, `deploy/charts/weebo-portail`, weebo-operator-kit (`crates/weebo-kit-domain/src/allow_list.rs`), weebo-forgejo (CRD `ForgejoOrganization`, admission, montée du kit), weebo-si (`2.argo/helm/catalog-teams`, `2.argo/helm/forgejo` : politique, `[oauth2]`, `ForgejoOAuth2Application`), docs |
| Risk        | high                                                          |

Document de référence (plus de 4 000 mots) : les §1 à §4 et le §15 suffisent
pour décider, la suite sert à la revue. Version 3 : intègre la relecture
finale du 2026-11-29 (§15, décisions 13 à 22).

---

## 1. Summary

Le portail gagne un onglet **Self-service** : la liste de ce qu'une team peut
demander à la plateforme (déclarer un projet, créer une organisation
Forgejo), un formulaire par offre, et l'objet Kubernetes qui en résulte,
validé contre le schéma de son CRD, prêt à entrer dans le dépôt « team » par
une pull request. Le cluster reste gouverné par GitOps (principe P4 [R1]) :
rien n'est créé tant que la PR n'est pas fusionnée.

**Le développeur est responsable de ce qu'il demande** : la PR est la
sienne, sous son identité Forgejo, jamais sous celle d'un compte de service.
Le portail ne gagne aucun droit propre dans le cluster (RFC 0007 [R2]). Deux
phases : en phase 1, le portail donne l'objet et le lien de création de
fichier de Forgejo, le développeur colle et choisit « nouvelle branche et
pull request » ; en phase 2, le portail obtient au moment du clic, par une
application OAuth2 Forgejo, un jeton du développeur, ouvre la PR avec, et le
jette. Ce jeton n'a pas de portée dans Forgejo 16 [R9] : la phase 2 est
entourée de garde-fous (§7) et son risque résiduel est accepté par
l'exploitant (décision 23).

### Before / after

```text
# aujourd'hui : déclarer un projet
1. lire docs/projets.md, copier un exemple de Component
2. l'adapter à la main, deviner les champs et leurs bornes
3. le pousser dans https://git.weebo.poc/<team>/platform.git ; une erreur
   n'apparaît qu'au moment où Argo CD l'applique

# phase 1
Self-service › team ( ) weebo ( ) mobile › « Déclarer un projet » › Vérifier
  → objet validé contre le CRD, fichier selfservice-component-<nom>.yaml
  → [Copier]  [Créer le fichier dans Forgejo ↗]
    (je colle, je choisis « nouvelle branche et pull request »)

# phase 2
  → [Ouvrir la pull request] → Forgejo (autorisation OAuth2) → retour sur
    l'onglet : « PR #12 ouverte par max »
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        D1["développeur"] -- "YAML écrit à la main" --> R1["dépôt team"] --> A1["Argo CD"] --> K1["team-x"]
    end
    subgraph W["avec cette RFC (phase 2)"]
        D2["développeur"] -- "formulaire, puis autorisation OAuth2 Forgejo" --> P["portail<br/>(aucun droit propre)"]
        P -- "fichier sur une branche, PR<br/>sous l'identité du développeur" --> R2["dépôt team"]
        R2 -- "revue et fusion (main protégé)" --> A2["Argo CD"] --> K2["team-x"]
    end
```

Ce qui est nouveau : le portail tient, le temps d'une requête, un jeton
Forgejo du développeur, sans portée. Il n'en garde aucun.

---

## 2. Motivation

1. **Une team ne sait pas ce qu'elle peut demander.** La réponse est
   dispersée entre l'`AppProject` de la team [R3], les `*NamespacePolicy` des
   opérateurs [R4] et les sélecteurs de namespace des instances [R5]. Les
   seuls types qu'une team peut écrire aujourd'hui sont `Component` et
   `WeeboSiProject` [R3] ; ce second n'a pas de CRD installé [R18], donc la
   réponse pratique est « `Component` seulement », et personne ne peut le
   découvrir sans lire weebo-si.
2. **Écrire l'objet à la main échoue tard.** Un `Component` dont le dépôt ne
   respecte pas le motif du schéma (`owner/repo` [R6]) est refusé par
   l'apiserver au moment où Argo CD l'applique, donc après le commit, dans
   l'interface d'Argo CD que la team ne regarde pas.
3. **P4 n'est vrai qu'à moitié.** P4 dit qu'une demande courante se traite
   par un commit dans le dépôt « team » ; le tableau de maturité de weebo-si
   note « pas encore de self-service bout en bout » [R1].
4. **Une branche non protégée rend la revue facultative.** Rien ne dit
   aujourd'hui si `main` d'un dépôt est protégé ; sur le dépôt « team », c'est
   ce qui sépare une PR d'un `kubectl apply` déguisé.

---

## 3. Goals / non-goals

**Goals**

- Une team voit les offres qu'elle peut **réellement** obtenir, et pourquoi
  une offre lui est fermée.
- Un développeur membre de plusieurs teams **choisit** la team où l'objet
  sera créé ; rien n'est choisi pour lui.
- L'objet est validé contre le schéma du CRD avant tout commit, et ce que nos
  formulaires exposent est vérifié contre ce schéma en CI.
- L'objet arrive dans le dépôt « team » par une PR **du développeur**, revue
  par la team ; Argo CD l'applique après fusion.
- La page d'un projet dit si sa branche par défaut est protégée.
- Une team crée ses organisations Forgejo (`<team>-…`) sans commit dans
  weebo-si.
- Le portail reste sans aucun droit propre dans le cluster.

**Non-goals**

- Créer l'objet directement dans le cluster : contourne GitOps, contraire à
  P4 [R1].
- Fusionner la PR : la revue par la team est le contrôle.
- Un compte de service ou un bot qui écrit sur les forges (décision 4).
- Lire un `Secret`, même celui du développeur (décision 10).
- Le self-service pour les comptes admin de Forgejo : refusés en phase 2
  (§4.2), mais ce refus ne protège pas d'un portail compromis (§7, T6).
- Vérifier qu'une instance d'opérateur sert `team-<team>` (sélecteurs d'angos
  ou de batlehub [R5]) : aucune offre de cette RFC n'en dépend ; une offre qui
  en dépendra ajoutera ce contrôle et sa raison `NoInstance`. La motivation 1
  n'est donc résolue que pour les offres de cette RFC.
- Éditer ou supprimer un objet existant : v1 crée seulement.
- Les dépôts « team » hors Forgejo : tous sont sur `git.weebo.poc` [R3].
- Un formulaire généré pour n'importe quel CRD : les offres sont écrites à la
  main (§12).

---

## 4. User-facing design

### 4.1 Configuration

Portail (`[features.self_service]`, absent par défaut ; le chart n'émet la
section que si la feature est allumée) :

```toml
[features.self_service]
enabled = false                    # absent ou false : pas d'onglet
forge_url = "https://git.weebo.poc"
team_repo = "{team}/platform"      # comme declarationRepo de catalog-teams
branch = "main"
open_pull_requests = false         # phase 2 ; false : aucun flux OAuth2 Forgejo
oauth_client_id_file = "/run/secrets/forgejo-oauth/FORGEJO_CLIENT_ID"          # requis si open_pull_requests
oauth_client_secret_file = "/run/secrets/forgejo-oauth/FORGEJO_CLIENT_SECRET"  # requis si open_pull_requests
```

Offres, dans le chart (`selfService.offers`), lues par l'**opérateur**, qui
les valide et les publie en objets `SelfServiceOffer` (§5.1). C'est leur seule
source ; le portail revalide chaque offre qu'il lit (§4.3).

```yaml
selfService:
  offers:
    - id: component                       # [a-z0-9-]{1,40}
      title: "Déclarer un projet"
      kind: { group: catalog.weebo.io, version: v1alpha1, kind: Component }
      file: "selfservice-component-{name}.yaml"   # à la racine du dépôt (§4.2)
      fields:
        - { path: metadata.name, label: "Nom", type: dns-label, required: true }
        - { path: spec.locations[0].forge, label: "Forge", type: enum, values: [forgejo, github, gitlab], default: forgejo }
        - { path: spec.locations[0].slug, label: "Dépôt", type: slug, required: true }
        - { path: spec.visibility, label: "Visibilité", type: enum, values: [Team, Public], default: Team }
    - id: forgejo-organization
      title: "Créer une organisation Forgejo"
      kind: { group: forgejo.weebo.io, version: v1alpha1, kind: ForgejoOrganization }
      file: "selfservice-forgejo-organization-{name}.yaml"
      server_set: [spec.ownerRef]         # posé par le serveur, jamais un champ
      fields:
        - { path: metadata.name, label: "Nom", type: dns-label, required: true, names: ["{team}-*"] }
        - { path: spec.name, label: "Nom dans Forgejo", type: dns-label, required: true, names: ["{team}-*"], same_as: metadata.name }
        - { path: spec.fullName, label: "Nom complet", type: text }
        - { path: spec.description, label: "Description", type: text }
        - { path: spec.visibility, label: "Visibilité", type: enum, values: [public, limited, private], default: private }
```

- Tout est éteint par défaut ; sans offre configurée, pas d'onglet ; sans
  `open_pull_requests`, aucun flux OAuth2 Forgejo.
- `names` borne la valeur, résolue depuis la team choisie : la team `portail`
  peut créer `portail-devhub`, `portail-sdk`. L'organisation `portail`
  elle-même existe déjà, puisqu'elle porte le dépôt « team »
  `portail/platform` [R3] : elle n'est pas proposée (décision 21).
- L'application OAuth2 est déclarée par un `ForgejoOAuth2Application`
  (weebo-forgejo [R16]) dans le namespace du portail, client confidentiel,
  une seule URI de retour `{public_url}/auth/forgejo/callback` ; ses
  identifiants arrivent par le Secret que l'opérateur Forgejo écrit, monté en
  fichiers, **optionnel** : absent, seul le bouton de la phase 2 est désactivé,
  avec sa raison. Le portail ne lit aucun `Secret` par l'API.

### 4.2 Behaviour rules

- **Une offre est ouverte pour une team** quand l'`AppProject` `team-<team>`
  autorise le `group/kind` [R3], que le CRD est installé, et que les
  `*NamespacePolicy` de l'opérateur concerné autorisent `team-<team>` pour ce
  kind, évaluées par la fonction `evaluate` du kit sans référence de nom
  [R4][R17]. Les noms (organisation, utilisateur) ne sont décidés que par
  l'opérateur cible, dernier filet. Sinon l'offre est fermée, avec la raison
  (`NotInAppProject`, `CrdMissing`, `DeniedByPolicy`, `Unknown`).
  Une erreur de lecture d'une politique (autre que l'absence de son CRD) vaut
  `Unknown`, donc fermée : jamais « pas de politique, donc permis ».
- **Raisons par personne**, calculées au rendu et non dans l'offre :
  `NoForgejoUser` (décision 11 : le développeur n'a pas de `ForgejoUser`
  lisible dans sa team ; le message dit à qui le demander).
- **La team** : seules les teams dont la personne peut lire le namespace avec
  son jeton (§5.4 de la RFC 0007 [R2]). Une team : elle est prise et
  affichée. Plusieurs : un groupe de boutons radio (liste filtrable au-delà
  de six), **aucune présélectionnée** ; avant le choix, les offres
  s'affichent sans le partage ouvertes/fermées, avec « choisissez une team »,
  et « Demander » est désactivé. Le choix reste affiché au-dessus du
  formulaire, du résultat et dans le titre de la PR.
- **Le cas inintéressant** : aucune offre ouverte pour la team choisie →
  une ligne qui nomme la condition manquante ; aucune team lisible → une
  ligne qui dit de demander l'accès à une team. L'onglet reste tant qu'une
  offre est configurée.
- **Le fichier est à la racine du dépôt « team »** (`selfservice-<offre>-<nom>.yaml`) :
  l'Application de la team synchronise `path: .` sans récursion [R3], et
  activer la récursion ferait aussi lire les YAML non manifestes des
  sous-dossiers (`.forgejo/workflows/`) avec `prune` actif.
- **Le YAML est produit par le serveur** : l'objet est construit en types et
  sérialisé ; aucune saisie n'est concaténée dans du YAML (§7.3).
  `metadata.namespace` vaut `team-<team>` et les champs `server_set` sont posés
  par le serveur.
- **Validation** : chaque champ par son type ; puis l'objet entier contre le
  schéma du CRD **copié par l'opérateur dans le `status` de l'offre** (les
  utilisateurs n'ont pas le droit de lire les CRD [R19]), après conversion du
  dialecte Kubernetes (`nullable`, `x-kubernetes-int-or-string`,
  `additionalProperties: false` sauf `x-kubernetes-preserve-unknown-fields`).
  Une erreur dont le chemin appartient à un champ s'affiche sous ce champ, en
  français pour les cas courants (motif, valeur hors liste, requis, longueur),
  avec le message brut en `lang="en"`. Les règles CEL et les formats que
  `jsonschema` ne connaît pas restent vérifiés par l'apiserver ; le résultat
  le dit.
- **Phase 1** : « Créer le fichier dans Forgejo » ouvre
  `{forge_url}/{team_repo}/_new/{branch}/?filename={file}`. Forgejo 16.0.7
  pré-remplit le chemin mais **pas le contenu** [R7] : la personne colle le
  YAML. Forgejo propose un commit direct à qui peut pousser [R7] ; c'est
  pourquoi `main` protégé est un prérequis dès la phase 1 (décision 14), et le
  résultat dit « choisissez “Créer une nouvelle branche … et une pull
  request” ». Tant que `branch-protection` du dépôt « team » n'est pas « bon »,
  le lien Forgejo est remplacé par cette consigne et le bouton « Copier ».
- **Phase 2** :
  1. « Ouvrir la pull request » (`POST`, désactivé pendant la requête) valide
     l'objet, puis pose un cookie chiffré `__Host-portal-forge-<8>` qui ne
     contient que `{ offre, team, valeurs, sub de la session, state,
     code_verifier, suffixe }` (jamais le YAML), borné à 4 000 octets, 10 min ;
     le navigateur garde aussi les valeurs en `sessionStorage`.
  2. Le navigateur suit l'URL d'autorisation Forgejo (code + PKCE + `state`).
  3. `GET /auth/forgejo/callback` : vérifie `state` et `sub`, échange le code,
     appelle `GET /api/v1/user` : refus si `is_admin` est `true` **ou absent**,
     refus si `login` n'est pas le `preferred_username` de la session
     (décision 16). Il revérifie l'appartenance à la team et que l'offre est
     toujours ouverte, rend l'objet de nouveau, puis fait **deux** écritures :
     `POST /contents/{file}` avec `new_branch: selfservice/<nom>-<suffixe>`
     (branche et fichier en un commit), puis `POST /pulls` [R8]. Le jeton, le
     jeton de rafraîchissement et la réponse de jeton sont jetés ; jamais en
     session, en cookie, en journal ni en réponse.
  4. Le retour est toujours une redirection vers
     `/?selfservice=<issue>[&pr=<n>]#/self-service/<offre>` (jamais une réponse
     JSON sur cette navigation) ; l'onglet restaure le formulaire depuis
     `sessionStorage`, place le focus sur le titre du résultat et l'annonce.
- **Reprise et double clic** : `suffixe` est tiré au hasard (64 bits) une fois
  par flux et gardé dans son cookie. Si le fichier existe déjà sur cette
  branche, le portail ne reprend que si la tête de la branche est un commit
  qu'il vient d'écrire avec le même contenu ; si la PR existe déjà pour cette
  branche, il la renvoie comme un succès ; sinon il refuse. Un nouveau clic
  est un nouveau flux, donc une nouvelle branche ; le bouton est désactivé
  pendant la requête. Le fichier qui existe déjà sur `main` donne « déjà
  déclaré ».
- **Organisation** : `spec.ownerRef` vise le `ForgejoUser` du développeur dans
  `team-<team>`, trouvé par son `spec.username` égal au `login` Forgejo ;
  `spec.name` reprend `metadata.name`, en minuscules.
- **Branche protégée** : le contrôle `branch-protection` (onglet Code de la
  page projet) lit le champ `protected` de `GET /repos/{o}/{r}/branches/{b}`,
  que les trois forges renvoient déjà au client de lecture [R20] : « à faire »
  quand la branche par défaut d'un emplacement confirmé n'est pas protégée,
  « bon » sinon, « inconnu » sans réponse. Il est derrière
  `[features.checks] branch_protection` (éteint par défaut, décision 19). Le
  dépôt « team » n'étant pas un `Component`, son état est lu par la passe
  `offers` et publié dans le `status` de l'offre.

### 4.3 Validation

Refusé au démarrage de l'**opérateur** (journal, condition `Ready=False` de
l'offre, colonne `REASON` de `kubectl get selfserviceoffer`) et **refait par
le portail** sur chaque `SelfServiceOffer` lu (offre fermée, raison
`InvalidOffer`), puisque quiconque écrit ce CR passerait sinon les contrôles :

| Condition | Rationale |
| --- | --- |
| offre sans `fields`, `id` hors `[a-z0-9-]{1,40}`, deux offres de même `id` | une offre mal écrite ne doit pas apparaître à moitié |
| `file` sans `{name}`, avec `/`, ou hors de `[a-z0-9{}._-]` | il devient un chemin de dépôt (§7.3) |
| un `fields[].path` qui n'est ni `metadata.name` ni sous `spec.` ; ou sous `spec.ownerRef`, `spec.instanceRef`, `spec.sharedWith` ; ou dans `server_set` | liste autorisée et non liste interdite : tout autre champ peut donner du pouvoir (T3) |
| `names` qui ne vaut pas exactement `{team}` ou `{team}-*` | `{team}*` couvrirait `portailmobile`, `*` tout |
| `open_pull_requests = true` avec un `forge_url` qui n'est pas `https://` | le jeton partirait en clair |

Le portail, au démarrage, journalise `self_service enabled, N offres` et
refuse `open_pull_requests = true` sans les deux chemins de fichier
configurés (les fichiers eux-mêmes peuvent manquer, §4.1).

Refusé à la saisie (le champ en cause nommé) :

| Cas | Code | Texte |
| --- | --- | --- |
| team non choisie | 400 `team_required` | « Choisissez la team où créer l'objet. » |
| team non lisible | 403 `not_member` | « Vous n'êtes pas membre de mobile : demandez l'accès à un membre de la team. » |
| champ requis, hors type, au-delà de 256 octets | 400 `invalid_field` | sous le champ, par type |
| objet refusé par le schéma | 400 `schema` | sous le champ, ou en bas avec le chemin |
| offre fermée pour la team | 409 `offer_closed` | la raison de l'offre |
| `NoForgejoUser` | 409 `no_forgejo_user` | « Vous n'avez pas de compte Forgejo déclaré dans weebo : demandez à un admin de la team. » |
| trop de requêtes | 429 | « Trop de demandes : réessayez dans une minute. » |

Refusé en CI : un `fields[].path` absent du schéma du CRD visé (copie
vendue de chaque CRD d'offre, avec test de dérive), d'un type incompatible,
ou une offre qui ne couvre pas un champ requis du CRD.

Avertissements :

| Condition | Comportement | Visible dans |
| --- | --- | --- |
| offre fermée pour la team | affichée fermée avec sa raison | onglet, `status` de l'offre, `kubectl get selfserviceoffer` |
| `main` du dépôt « team » non protégé | bandeau « à faire » ; phase 1 sans lien Forgejo ; phase 2 désactivée | onglet, `status` de l'offre |
| `status.observedAt` plus vieux que trois passes | offre `Unknown`, fermée | onglet, `kubectl` |

### 4.4 API surface

| Method | Path | Auth | Who may call | Limit (par réplique) |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/self-service/offers` | session | utilisateur connecté ; ses teams | celle de `/api/v1` |
| POST | `/api/v1/self-service/render` | session + garde d'origine (§7.2) | membre de la team choisie | 30 par minute par utilisateur |
| POST | `/api/v1/self-service/pull-requests` (phase 2) | session + garde d'origine | membre de la team choisie ; renvoie l'URL d'autorisation Forgejo, que l'UI suit par `location.assign` | 6 par minute par utilisateur |
| GET | `/auth/forgejo/callback` (phase 2) | session + `state` + `sub` + PKCE | le navigateur qui a lancé le flux | ajoutée au limiteur de `/auth` |

`render` n'écrit rien : il renvoie `{ yaml, file, newFileUrl, notChecked }`.
Les limites sont tenues en mémoire par réplique (une seule aujourd'hui
[R21]). Les handlers sont annotés utoipa et le client HeyApi régénéré par
`task recu`. Nouvelle route d'interface : `#/self-service[/<offre>]`.

### 4.5 Mocks

**Self-service — avant le choix de team**

```text
WEEBO-SI  [Accueil][Projets][Briques][Self-service]   [Aller à…  Ctrl K]
──────────────────────────────────────────────────────────────────────
Self-service
Team    ( ) weebo   ( ) mobile          Choisissez une team.
─ Offres ─────────────────────────────────────────────────────────────
Déclarer un projet               catalog.weebo.io/Component     [Demander]
Créer une organisation Forgejo   forgejo.weebo.io/ForgejoOrganization [Demander]
```

Décide : la team se choisit d'abord ; « Demander » reste désactivé, avec
« choisissez une team » comme nom accessible.

**Self-service — team choisie**

```text
Team    (•) weebo   ( ) mobile
▦ À faire : main de weebo/platform n'est pas protégée. Demandez à un
  propriétaire de l'organisation weebo de la protéger. (branch-protection)
─ Ouvertes ───────────────────────────────────────────────────────────
▣ Déclarer un projet                              [Demander]   (ouverte)
─ Fermées ────────────────────────────────────────────────────────────
▢ Créer une organisation Forgejo                               (fermée)
  Fermée : l'AppProject team-weebo n'autorise pas ce type. Voir la page
  « Self-service » du guide de la plateforme ↗.
```

Raisons et phrases : `NotInAppProject` (ci-dessus) ; `CrdMissing` « l'opérateur
de ce type n'est pas installé » ; `DeniedByPolicy` « la politique de
l'opérateur n'autorise pas team-weebo » ; `Unknown` « état inconnu : la
plateforme n'a pas pu le vérifier » ; `InvalidOffer` « offre mal écrite,
signalée aux admins ». Décide : chaque fermeture garde sa raison sur sa ligne
(« Rule beside its row » de batlehub-design) ; les pictogrammes ont un texte
caché.

**Self-service — vide**

```text
Aucune offre n'est ouverte pour mobile : l'AppProject team-mobile
n'autorise encore aucun type demandable.

Vous n'êtes membre d'aucune team : demandez l'accès à un membre de la team
qui vous concerne.
```

**Formulaire — organisation, puis erreur de schéma**

```text
Créer une organisation Forgejo · team portail
Nom   [portail-devhub      ]   portail-… : minuscules, chiffres, « - »
Nom complet  [Portail DevHub ]
Visibilité   ( ) public ( ) limited (•) private
                                                       [Vérifier]

Déclarer un projet · team weebo
Dépôt [pas-un-slug         ]
      ✕ Le dépôt doit s'écrire propriétaire/nom.  (does not match "^[A-Za-z0-9]…$")
```

Décide : la règle de nom est montrée avant toute erreur, le champ est
pré-rempli `portail-` ; une erreur de schéma va sous le champ dont le chemin
lui appartient.

**Résultat — phase 1**

```text
✔ Objet valide pour team weebo · selfservice-component-weebo-image.yaml
  Les règles CEL du CRD seront vérifiées par le cluster à l'application.
┌──────────────────────────────────────────────────────────┐
│ apiVersion: catalog.weebo.io/v1alpha1                    │
│ kind: Component                                          │
│ metadata: { name: weebo-image, namespace: team-weebo }   │
└──────────────────────────────────────────────────────────┘
[Copier le YAML]   [Créer le fichier dans Forgejo ↗]
Dans Forgejo, collez le YAML puis choisissez « Créer une nouvelle branche
pour ce commit et commencer une pull request ».
Rien n'est créé avant la fusion ; le projet apparaîtra ensuite dans Projets.
```

« Copier » annonce « YAML copié » dans une région polie.

**Résultat — phase 2, avant le clic, succès, refus**

```text
[Ouvrir la pull request]
Vous passerez par Forgejo pour autoriser le portail (sans écran après la
première fois). Les comptes administrateurs de Forgejo sont refusés.

✔ Pull request #12 « Self-service : Component weebo-image (team weebo) »
  ouverte par max sur weebo/platform ↗ · à faire relire par la team.

✕ Refusé : votre compte Forgejo est administrateur. Utilisez un compte sans
  droit d'admin, révoquez l'autorisation « Portail » dans vos réglages
  Forgejo, ou passez par la phase 1 ci-dessous.  [Copier le YAML]
✕ Refusé : le compte Forgejo autorisé (max2) n'est pas le vôtre (max).
✕ Autorisation annulée dans Forgejo. Rien n'a été écrit.
✕ Délai dépassé (10 min) : recommencez ; votre saisie est conservée.
✕ Votre session a expiré pendant l'autorisation : reconnectez-vous.
✕ Forgejo refuse : vous ne pouvez pas écrire dans weebo/platform (403).
  Demandez l'accès à un propriétaire de l'organisation weebo.
✕ Forgejo ne répond pas. Rien n'a été écrit ; réessayez, ou passez par la
  phase 1.
✓ Déjà déclaré : selfservice-component-weebo-image.yaml existe sur main.
```

Décide : le passage par Forgejo et le refus des admins sont annoncés avant le
clic ; chaque issue nomme qui refuse et la sortie, et garde « Copier ».

**Projet — onglet Code, nouveau contrôle**

```text
▦ À faire   branch-protection   la branche par défaut n'est pas protégée
                                → la protéger dans la forge
```

Phrases figées par raison, comme les autres contrôles : `Unprotected`
(à faire), `Protected` (bon), `NoAnswer` (inconnu). Le nom de l'onglet reste
« Self-service », terme de la plateforme (P4). Un mock HTML aux composants
batlehub-design viendra avec la phase 1.

---

## 5. Architecture

### 5.1 Qui décide qu'une offre est ouverte

```mermaid
flowchart TD
    C["chart : selfService.offers"] --> O["opérateur de catalogue"]
    O -- "list (Role dans argocd)" --> AP["AppProject team-*"]
    O -- "get" --> CRD["CRD des offres"]
    O -- "list" --> NP["*NamespacePolicy nommées"]
    O -- "get branches/main" --> F["Forgejo (lecture)"]
    O -- "écrit spec + status<br/>(schéma copié, teams, observedAt)" --> SO["SelfServiceOffer"]
    U["portail, jeton de la personne"] -- "get/list (catalog-selfservice-reader)" --> SO
```

Invariant : parce que le portail ne lit que des `SelfServiceOffer` et refait
leurs contrôles, une offre affichée ouverte est une offre que la plateforme
autorise déjà et qu'aucun champ dangereux ne traverse.

### 5.2 Phase 2 : la PR sous l'identité du développeur

```mermaid
sequenceDiagram
    participant D as navigateur de D
    participant P as portail (aucun droit propre)
    participant K as apiserver
    participant F as Forgejo
    D->>P: POST /self-service/pull-requests (offre, team, valeurs)
    P->>K: get namespace team-x, get SelfServiceOffer (jeton OIDC de D)
    P->>P: valide ; cookie __Host-portal-forge-<8>
    P-->>D: URL d'autorisation (state, PKCE)
    D->>F: autorise l'application du portail
    F-->>D: redirection /auth/forgejo/callback?code&state
    D->>P: GET /auth/forgejo/callback
    P->>F: échange du code (client confidentiel)
    P->>F: GET /user : refus si admin ou login ≠ session
    P->>K: revérifie team et offre (jeton OIDC de D)
    P->>F: POST /contents/{file} avec new_branch (jeton de D)
    P->>F: POST /pulls (jeton de D)
    P-->>D: 303 /?selfservice=ok&pr=12#/self-service/component
```

Invariant : parce que chaque écriture sur la forge porte le jeton du
développeur, Forgejo applique ses propres droits ; le portail ne peut pas
écrire là où la personne ne le peut pas.

---

## 6. Detailed design

### 6.1 `catalog-api` et opérateur

- `SelfServiceOffer` (cluster, `catalog.weebo.io/v1alpha1`) : `spec` = l'offre
  du chart ; `status` = `{ observedAt, crdVersion, schema, teamRepo: {
  protected }, teams[]: { team, open, reason } }`, 256 teams au plus ;
  colonnes `OPEN`, `CLOSED`, `REASON`.
- Passe `offers`, sur le modèle de la passe `usage` : une erreur est un
  avertissement, jamais un changement de santé de l'opérateur ; écriture du
  `status` seulement s'il change. Lectures : **une** liste des AppProject dans
  `argocd` (Role), `get` des CRD des offres, liste des `*NamespacePolicy`
  nommées une à une (pas de joker), `GET branches/{main}` du dépôt « team ».
- Évaluation : dépendance à `weebo-kit-domain`, `evaluate` avec des
  références vides (namespace et kind) ; correspondance `offre → politique`
  déclarée par offre.
- Contrôle `branch-protection` (`CheckProvider` [R13]) : champ `protected`
  ajouté à `BranchJson` des trois forges, lu par l'appel `head()` déjà fait
  [R20] ; aucun nouvel appel.

### 6.2 Portail

- `crates/domain/src/self_service.rs` : types de champ, gabarit de fichier,
  contrôles du §4.3, conversion du dialecte Kubernetes puis validation
  `jsonschema` avec le validateur compilé mis en cache par `crdVersion`.
- `routes/self_service.rs` : `offers`, `render`, `pull-requests` ; garde
  d'origine ; lecture des offres et du namespace par de nouvelles méthodes
  **de lecture** du relais.
- `crates/portal-auth/src/forgejo.rs` : flux OAuth2 Forgejo écrit à la main
  sur `reqwest`, à côté du flux Dex (`oidc.rs`) ; jeton tenu dans
  `portal_auth::Secret` [R14] ; réponse de jeton sans `Debug`, jamais
  journalisée, même en erreur d'analyse.
- Client Forgejo d'écriture côté portail (`portal-http`), séparé du client de
  lecture de l'opérateur : `adapters-outbound` reste « GET seulement »
  (invariant et test `compile_fail` de `forgejo.rs`).
- `/auth/forgejo/callback` : délai propre de 30 s (la couche globale de 10 s
  [R21] ne s'y applique pas), 2 s de connexion et 5 s par appel Forgejo,
  limite de concurrence de 8.
- `ui/src/components/SelfServicePage.vue`, route `#/self-service`, onglet
  quand la feature est allumée.

### 6.3 weebo-operator-kit et weebo-forgejo

Pour qu'une team crée ses organisations sans commit dans weebo-si (décision
12) :

- **Kit** : une fonction `pattern_matches(pattern, name)`, la grammaire de
  `namespace_matches` (nom exact, `*`, préfixe `x-*`), utilisée **seulement
  pour les dimensions que l'opérateur déclare** : `Rule` gagne
  `patterned: BTreeSet<&'static str>`, vide par défaut, et `evaluate` ne
  compare par motif que dans ces dimensions (`listed.contains` ailleurs, comme
  aujourd'hui [R17]). Aucun opérateur ne change de comportement sans
  l'avoir demandé.
- **weebo-forgejo** : active les motifs pour `organizations` seulement ;
  `check_admin_credentials` reste en noms exacts (sinon `allowedUsers: ["*"]`
  désignerait tous les admins et `@instance-admin` [R22]) ; un test le prouve.
  Son propre `glob_matches` de `allowedTemplates` [R22] est laissé tel quel.
- **weebo-forgejo, CRD** : `ForgejoOrganization.spec.name` reçoit le motif
  `^[a-z0-9]([a-z0-9-]*[a-z0-9])?$` (règle CEL), parce que Forgejo compare les
  noms sans casse et le kit avec (`a-B` passerait un `Deny` de `a-b`, T12) ;
  même règle sur `ForgejoUser.spec.username`.
- **weebo-forgejo, admission** : une `ForgejoOrganization` sans `ownerRef`
  compte `@instance-admin` comme utilisateur, comme les applications OAuth2
  [R22] : refusée sauf règle explicite (décision 11 tenue côté opérateur).
- **weebo-si** : la `ForgejoNamespacePolicy` de chaque team et ses règles
  `Deny` sont **générées** par le chart `catalog-teams` depuis la liste
  complète des teams (pour la team `a`, `Allow organizations: [a-*]`,
  `allowedUsers: [<membres>]`, et `Deny organizations: [b, b-*]` pour chaque
  team `b` dont le nom commence par `a-`), jamais à la main.

### 6.P Proof against a real client

Client : Chrome stable sur le portail, `git.weebo.poc` (Forgejo 16.0.7 [R7]),
`kubectl` 1.34 avec une identité OIDC ; suites : envtest, réponses Forgejo
enregistrées, tests du kit et de weebo-forgejo.

1. `max`, membre de `weebo` et `mobile`, ouvre l'onglet : aucune team cochée ;
   « Demander » désactivé ; `render` sans team → 400 `team_required`.
2. Phase 1, team `weebo`, `weebo-image` → 200, YAML ; « Créer le fichier »
   ouvre `…/weebo/platform/_new/main/?filename=selfservice-component-weebo-image.yaml`,
   chemin pré-rempli ; `main` protégé, Forgejo ne propose que la branche.
3. PR fusionnée : `kubectl get component -n team-weebo weebo-image` répond,
   `Ready` posé par l'opérateur (fichier à la racine, appliqué par Argo CD).
4. Refus de schéma : `slug` = `pas-un-slug` passe le type `slug` du formulaire
   s'il n'en vérifie que la forme générale, et le schéma le refuse → 400
   `schema` sous « Dépôt » ; aucun YAML rendu.
5. Refus d'appartenance : `mobile-test` envoie `render` pour `team-weebo` →
   403 `not_member` ; aucune lecture de l'offre au-delà de la sienne.
6. Refus d'offre : `forgejo-organization` avant le changement weebo-si →
   fermée `NotInAppProject`, `render` → 409 `offer_closed`.
7. Phase 2 : `max` (non admin, `login` = `max`) clique, autorise → PR dont
   l'auteur Forgejo est `max` ; aucun jeton dans les journaux (`grep` du
   jeton : zéro) ; une seconde PR repasse par Forgejo sans écran de
   consentement.
8. Refus phase 2 : compte admin → « compte administrateur », aucun `POST
   /contents` (journal d'accès de Forgejo) ; `is_admin` absent de la réponse
   enregistrée → même refus.
9. `branch-protection` : `main` non protégé → « à faire » ; protégé → « bon »
   à la passe suivante ; aucun appel à `/branch_protections`.
10. Refus phase 2 : `state` modifié, ou `sub` d'une autre session → redirection
    `?selfservice=state_mismatch`, aucun échange de code.
11. Organisation : team `portail` demande `devhub` → 400 « le nom doit
    commencer par portail- » ; `portail-devhub` → valide ; YAML poussé à la
    main avec `weebo-x` ou `portail-B` → refusé par l'opérateur (politique,
    règle de casse), messages cités ; sans `ownerRef` → refusé.
12. Kit : `allowedOrganizations: [portail-*]` → `portail-sdk` `Ready=True` ;
    `allowedUsers: ["*"]` ne laisse passer aucun identifiant d'admin ; les
    politiques déployées de weebo-si (`weebo-allow`, `che-workspaces`) rendent
    les mêmes décisions qu'avant la montée de version.

**Deliberately untouched**, so reviewers do not go looking:

- `crates/portal-http/src/relay.rs` — gagne des méthodes de **lecture**
  (offres, namespace, `ForgejoUser`) ; aucun verbe d'écriture.
- `adapters-outbound` — reste « GET seulement » ; l'écriture Forgejo est côté
  portail.
- La validation par les opérateurs cibles — inchangée hors §6.3.

---

## 7. Security

**Rating:** high — un portail compromis pourrait rediriger en silence chaque
visiteur vers l'autorisation Forgejo et obtenir des jetons sans portée [R9],
y compris d'admins qui ont autorisé une fois avant d'être refusés ; un tel
jeton peut créer un accès durable (clé SSH, adresse courriel, runner) [R23].
Le refus des admins, la vérification d'identité et les durées courtes
réduisent l'usage légitime, **pas** ce que peut un portail compromis. Le
dépôt GitOps de la plateforme est hors de Forgejo [R24] : un jeton volé
n'atteint pas weebo-si, seulement Forgejo et les dépôts « team ».

### 7.1 Threat model

```mermaid
flowchart LR
    B["navigateur (non fiable)"] -- "F1 : formulaire" --> P["portail (aucun droit propre)"]
    P -- "F2 : jeton OIDC de la personne" --> K["apiserver"]
    P -- "F3 : jeton OAuth2 Forgejo de la personne (phase 2)" --> F["Forgejo"]
    O["opérateur"] -- "F4 : lectures AppProject, CRD, politiques" --> K
    W["quiconque écrit SelfServiceOffer"] -- "F6" --> K
    F -- "F5 : fusion humaine" --> A["Argo CD"] --> K
```

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Élévation : objet qu'une team n'a pas le droit d'avoir | F1, F5 | offre ouverte exigée ; Argo CD refuse un kind hors AppProject [R3] ; politique de l'opérateur cible [R4] | accepté |
| T2 | Élévation : créer dans une team dont on n'est pas membre | F1, F3 | lecture de `team-<team>` avec le jeton OIDC, au rendu et au retour ; Forgejo refuse l'écriture sans droit | aucun |
| T3 | Élévation : un champ qui vise un champ de pouvoir | F1, F6 | liste autorisée `metadata.name` + `spec.*` hors `ownerRef`/`instanceRef`/`sharedWith`/`server_set`, vérifiée par l'opérateur et refaite par le portail | aucun |
| T4 | Injection : YAML, chemin, Markdown | F1 | objet typé sérialisé par `serde` ; fichier depuis un label DNS ; texte libre en bloc de code dans le corps de la PR ; fuzz `selfservice_render` | aucun |
| T5 | Divulgation : le jeton fuit | F3 | jamais stocké, journalisé ni renvoyé ; `Secret` ; réponse de jeton sans `Debug` ; HTTPS imposé ; jeton de rafraîchissement jamais lu ; `ACCESS_TOKEN_EXPIRATION_TIME` 300 s, `REFRESH_TOKEN_EXPIRATION_TIME` court, `INVALIDATE_REFRESH_TOKENS` dans weebo-si | un jeton fuité peut créer une clé SSH durable [R23] ; Forgejo n'a pas de révocation par API |
| T6 | Élévation : le jeton OAuth2 n'a pas de portée [R9] | F3 | refus des admins (`is_admin` requis), `login` = session, deux écritures seulement sur le dépôt « team » choisi ; prérequis : comptes admin Forgejo séparés des comptes de tous les jours (§13) | un portail **compromis** obtient sans clic un jeton complet de chaque visiteur qui a autorisé une fois ; **accepté par l'exploitant** (décision 23) |
| T7 | CSRF | F1 | `SameSite=Lax` [R12], `Content-Type: application/json`, `Origin` égal à `public_url` (`null` refusé) ; `state` et `sub` au retour | aucun |
| T8 | Divulgation : les offres listent les teams | F2 | aucune : `status.teams[]` est lisible par tout lecteur de l'offre ; le portail n'affiche que les teams de la personne | noms de teams et raisons visibles par tout utilisateur connecté ; **accepté** (les noms de teams figurent déjà dans l'index du catalogue) |
| T9 | Déni de service : PR en masse | F1, F3 | limites du §4.4 ; délais de §6.2 | accepté |
| T10 | Divulgation : le portail lit un `Secret` | — | **écarté** (décision 10) ; aucun droit sur `secrets` (`assert-render.sh`) | aucun |
| T11 | Usurpation : CSRF sur le retour, code volé, autre utilisateur du navigateur | F3 | `state` dans le cookie du flux, PKCE, URI exacte, client confidentiel, `sub` du flux = `sub` de la session | aucun |
| T12 | Élévation : organisation au nom d'une autre team | F1, F5 | `names` au portail ; politique générée (`Allow <team>-*`, `Deny` des teams préfixées) ; règle de casse sur `spec.name` (§6.3) | une team créée avant la régénération du chart ; accepté, le chart génère tout d'un rendu |
| T13 | Élévation : un `SelfServiceOffer` forgé | F6 | écriture réservée à l'opérateur (`assert-render.sh`) ; contrôles refaits par le portail ; règles CEL du CRD | aucun |
| T14 | Usurpation : branche préparée d'avance par un tiers | F3 | suffixe aléatoire de 64 bits ; reprise seulement si la tête est le commit du flux | aucun |
| T15 | Tampering : URL de PR renvoyée par Forgejo | F3 | lien affiché seulement s'il commence par `forge_url` | aucun |

### 7.2 Authentication and authorisation

- Toutes les routes exigent la session ; l'appartenance est vérifiée avec le
  jeton OIDC avant tout travail, et de nouveau au retour de Forgejo.
- Nouveau rôle `catalog-selfservice-reader` (`get/list selfserviceoffers`),
  lié au groupe des lecteurs publics ; `selfserviceoffers/status` écrit par
  l'opérateur seul ; un Role de l'opérateur dans `argocd` (`list
  appprojects`) ; `get` sur les CRD des offres nommées ; `list` sur les
  `*NamespacePolicy` nommées. Les politiques d'admission ne bornent pas les
  lectures : `assert-render.sh` et `chart_rbac.rs` le font.
- CSRF : §7.1 T7.

### 7.3 Input handling and injection

- Champs typés (`dns-label`, `slug`, `enum`, `int` borné, `text` de 256 octets
  au plus), puis schéma converti du CRD ; `jsonschema` sans fonctions par
  défaut, donc sans résolution de `$ref` distant.
- Aucun chemin, aucune URL n'est pris de la saisie, sauf `{name}` validé ;
  `forge_url` et `team_repo` viennent de la configuration ; `code` et `state`
  bornés comme au retour Dex.

### 7.4 Secrets and cryptography

- Les identifiants du client OAuth2 Forgejo, écrits par l'opérateur Forgejo
  (`ForgejoOAuth2Application` [R16]), montés en fichiers, relus à chaque
  échange (rotation sans redémarrage). Le jeton de la personne vit dans une
  variable `Secret`, pour deux appels. `state`, `code_verifier` et `sub` vivent
  dans le cookie chiffré du flux. Pas de chiffrement maison.

### 7.5 Abuse and resource exhaustion

- Limites et délais des §4.4 et §6.2 ; corps de requête de 64 Kio au plus ;
  aucune reprise automatique vers Forgejo.

### 7.6 Existing defences that still hold

- Le portail sans droit propre dans le cluster (RFC 0007 T4 [R2]),
  l'AppProject par team, les politiques des opérateurs, la revue de la PR,
  `main` protégé.

---

## 8. Supply chain

| Dependency / image / tool | Version | Why this one | Licence | Known CVEs (`task audit`) | Maintenance |
| --- | --- | --- | --- | --- | --- |
| `jsonschema` (crate) | 0.63.2, `default-features = false` | valider l'objet entier contre le schéma converti (décision 7) | MIT [R15] | aucun : `cargo audit` dans un projet de test, 82 crates, 1 571 avis, rien [R15] | à vérifier à l'entrée dans `Cargo.lock` (date de publication, mainteneurs) ; refait par `task audit` |
| `weebo-kit-domain` (crate du kit) | celle du kit en place | `evaluate` des politiques sans la réécrire | celle du kit | dans le périmètre de `task audit` | même dépôt que le reste du kit |

- **Build and release** : inchangés.
- **Updates** : `task deps`.

---

## 9. Data and privacy

| Data | Personal? | Where stored | Retention | Who can read it | Leaves the instance? |
| --- | --- | --- | --- | --- | --- |
| jeton OAuth2 Forgejo | oui : secret de la personne | mémoire, le temps du retour | aucune côté portail ; Forgejo garde l'autorisation jusqu'à révocation par la personne | personne | vers Forgejo interne seulement |
| réponse de `GET /user` (login, courriel, nom) | oui | mémoire, le temps du retour | aucune | personne | non |
| cookie du flux (offre, team, valeurs, `sub`) | oui : `sub`, texte libre éventuel | navigateur, chiffré | 10 min | le navigateur de la personne | non |
| `sessionStorage` (valeurs du formulaire) | possible : texte libre | navigateur | l'onglet | la personne | non |
| auteur et corps de la PR | oui : login | dépôt « team » | historique git | qui lit le dépôt | non |

- Rien n'est ajouté aux journaux hors l'issue et le numéro de PR, sans le nom
  de la personne.

---

## 10. Operability

### 10.1 Observability

- **Metrics** : `catalog_selfservice_offers{state="open|closed"}`,
  `portal_selfservice_total{action="render|pull_request",outcome="ok|refused|forge_error|invalid_client"}`.
- **Logs and audit trail** : la PR est l'audit (auteur, contenu, fusion).
  Au démarrage : `self_service enabled, N offres`.
- **Alerts** : `outcome="invalid_client"` qui croît 15 min → avertissement
  (identifiants OAuth2 changés ou révoqués) ; le reste touche une personne,
  qui le voit à l'écran.

### 10.2 Failure modes

| Failure | Detected by | Behaviour (fail open / closed) | Recovery |
| --- | --- | --- | --- |
| AppProject ou politique illisible (hors CRD absent) | `status` de l'offre `Unknown` | fermé | passe suivante |
| opérateur arrêté | `status.observedAt` trop vieux | fermé, `Unknown` | relance |
| Secret OAuth2 absent | fichier manquant au clic | phase 2 désactivée avec sa raison ; reste du portail intact | `ForgejoOAuth2Application` Ready |
| Forgejo injoignable | délai d'appel | fermé, « rien n'a été écrit », phase 1 proposée | réessayer |
| coupure entre fichier et PR | au retour suivant | la PR est ouverte sur la branche du flux si sa tête est le commit du flux ; sinon refus | — |
| identifiants OAuth2 révoqués | `invalid_client` | fermé, alerte | recréer l'application |

### 10.3 Performance and capacity

- Une liste d'AppProject par passe ; un `GET branches/main` par dépôt « team »
  par passe ; deux écritures Forgejo par PR ; validateur compilé en cache.
  Aucune donnée qui croît.

---

## 11. Other concerns

- **Accessibility** : team en groupe radio étiqueté ; « Demander » désactivé
  avec raison ; erreurs liées au champ (`aria-describedby`), focus à la
  première erreur ; au retour de Forgejo, focus sur le titre du résultat
  (`tabindex="-1"`), refus en `role="alert"` ; « Copier » annoncé ;
  pictogrammes avec texte caché ; revu par `accessibilite-check`.
- **Internationalisation** : textes en français dans `messages.ts`, dont les
  phrases du §4.3 et du §4.5 ; termes Kubernetes tels quels.
- **Compliance** : traçabilité (qui a demandé, qui a fusionné) portée par la
  PR du développeur lui-même.
- **Licensing** : `jsonschema` en MIT, compatible Apache-2.0.
- **Documentation** : `docs/self-service.md` (phases, autorisation OAuth2,
  comptes admin refusés, sortie de secours en phase 1, révoquer
  l'autorisation) ; page du User Guide de weebo-si ; doc du kit (motifs par
  dimension) ; P4 et le tableau de maturité de weebo-si à la livraison.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Créer l'objet dans le cluster avec le jeton OIDC | contourne GitOps ; contraire à P4 [R1] et à Q2 de la RFC 0007 [R2] |
| Jeton d'accès personnel `write:repository` collé à chaque demande | portée réelle [R10], la voie la plus étroite ; l'exploitant préfère l'application OAuth2 (décision 10) ; écarté par la décision 23 |
| Compte bot Forgejo utilisé par l'opérateur | la PR porterait l'identité du bot (décision 4) |
| Lien Forgejo avec le contenu pré-rempli | Forgejo 16.0.7 ne lit que `filename` [R7] ; c'est la phase 1 |
| Réutiliser le `ForgejoAccessToken` de `dev-ws-<user>` | le portail lirait un `Secret` ; refusé (décision 10) |
| Activer la récursion de l'Application de la team | lirait les YAML non manifestes des sous-dossiers, avec `prune` [R3] |
| Motifs dans toutes les dimensions du kit | `check_admin_credentials` les lirait comme une désignation de tous les admins [R22] |
| Formulaires générés depuis le schéma | ni libellés ni aide ; `ForgejoRepositorySpec` a 18 champs de premier niveau et bien plus imbriqués [R18] |
| Ne rien faire | ne règle ni la motivation 1 ni la 2 |

---

## 13. Rollout and compatibility

- **Default** : éteint ; sans offre, aucun onglet ; `branch-protection`
  éteint (décision 19) ; le chart n'émet `[features.self_service]` et
  `[features.checks]` que si elles sont allumées.
- **Phase 1, prérequis weebo-si** : `main` protégé sur chaque dépôt « team »,
  fusion réservée aux membres (décision 14) ; le rôle de lecture des offres
  et le Role de l'opérateur dans `argocd`.
- **Offre `forgejo-organization`, prérequis** : le kit et weebo-forgejo du
  §6.3 ; dans weebo-si, `ForgejoOrganization` dans le
  `namespaceResourceWhitelist` de `team-<team>`, la politique et ses `Deny`
  générées par `catalog-teams`, un quota
  `count/forgejoorganizations.forgejo.weebo.io` (5), et un `ForgejoUser` par
  développeur dans sa team.
- **Phase 2, prérequis** : comptes admin Forgejo séparés des comptes de tous
  les jours ; dans `[oauth2]` de Forgejo, `ACCESS_TOKEN_EXPIRATION_TIME = 300`,
  `REFRESH_TOKEN_EXPIRATION_TIME` court, `INVALIDATE_REFRESH_TOKENS = true` ;
  une règle de `ForgejoNamespacePolicy` qui autorise le namespace du portail
  pour `ForgejoOAuth2Application`, avec un `ForgejoUser` propriétaire nommé
  explicitement (sinon `@instance-admin` [R22]).
- **Rollback** :
  - Phase 1 et 2 : éteindre la feature **avant** de revenir à une image
    antérieure (les sections de config sont refusées par `deny_unknown_fields`
    d'une image qui ne les connaît pas [R25]).
  - Phase 2 : supprimer le `ForgejoOAuth2Application` (révoque les
    autorisations et jetons) et retirer le montage ; éteindre seulement le
    bouton laisserait le risque T6 ouvert.
  - Kit : retirer d'abord de weebo-si les règles à motif, puis revenir au kit ;
    sinon un `Deny` à motif deviendrait un nom littéral qui ne refuse rien, et
    les organisations existantes repasseraient `NamespaceNotAllowed`.

---

## 14. Test plan

- **Unit** (`crates/domain`) : types de champ, gabarit de fichier, contrôles
  du §4.3 (liste autorisée des chemins, `names`), conversion du dialecte
  Kubernetes, validation `jsonschema`.
- **CI** (`crates/domain/tests/offers_match_crds.rs`) : chaque `fields[].path`
  existe dans le schéma du CRD visé (copies vendues de `Component` et de
  `ForgejoOrganization`, test de dérive contre leurs sources), type
  compatible, champs requis couverts.
- **Integration** (`crates/portal-http/tests/self_service.rs`) : teams
  proposées, team obligatoire, `render` 200/400/403/409/429, offre forgée
  refusée, retour de Forgejo (état, `sub`, admin, login, reprise, déjà
  déclaré) sur réponses enregistrées, redirections de toutes les issues.
- **Integration** (`crates/adapters-outbound/tests/selfservice_pass.rs`,
  envtest) : statut des offres selon AppProject, CRD, politique, politique
  illisible → `Unknown` ; `branch-protection` sur les trois forges.
- **Chart** (`chart_rbac.rs`, `assert-render.sh`) : lecteur des offres en
  lecture seule ; `status` écrit par l'opérateur seul ; Role dans `argocd` ;
  le portail sans droit, sans `secrets`.
- **Kit** (`allow_list.rs`) : motif seulement dans les dimensions déclarées ;
  `x-*` couvre `x-a`, pas `x` ; `Deny` à motif l'emporte ; liste vide, liste
  absente inchangées. **weebo-forgejo** : `allowedUsers: ["*"]` n'autorise
  aucun identifiant d'admin ; `portail-B` refusé ; organisation sans
  `ownerRef` refusée ; politiques déployées de weebo-si inchangées.
- **Proof** : §6.P.
- **Security** : un test négatif par ligne T1 à T15 (§7.1), dont T5 jeton
  absent des journaux et réponses, T6 `is_admin` absent → refus, T7 `Origin`
  absent, autre ou `null` → 403, T11 `sub` différent → refus, T14 branche
  préparée → refus, T15 URL hors `forge_url` non affichée.
- **Audit** : `task audit` vert.
- **Existing suites** : `chart_rbac.rs`, `assert-render.sh`, et la suite du
  kit et de weebo-forgejo sans changement de décision.

---

## 15. Decisions and open questions

### Resolved

| # | Question | Decision |
| --- | --- | --- |
| 1 | Que fait l'onglet ? | **Catalogue d'offres et pull request pré-remplie sur le dépôt « team ».** Exploitant, 2026-11-29 |
| 2 | RFC d'abord ou maquette ? | **RFC d'abord.** Exploitant, 2026-11-29 |
| 3 | Le portail peut-il ouvrir la PR avec un jeton OAuth2 Forgejo ? | **Non** au premier brouillon [R9]. **Renversée par la décision 10** |
| 4 | Qui ouvre la PR en phase 2 ? | **Le développeur, sous sa propre identité Forgejo** (moyen : décision 10). Contre la recommandation du brouillon (un bot). Exploitant, 2026-11-29 |
| 5 | Quelles offres après `Component` ? | **Créer une organisation Forgejo ; une team peut en avoir plusieurs.** Exploitant, 2026-11-29 |
| 6 | Le dépôt « team » reste-t-il `{team}/platform` ? | **Oui.** Exploitant, 2026-11-29 ; dépend de la RFC 0016 de weebo-si [R11], voir décision 24 |
| 7 | Validation de schéma complète ? | **Complète pour les CRD de nos opérateurs et du catalogue**, formulaires vérifiés en CI. Exploitant, 2026-11-29 ; précisée par la décision 17 |
| 8 | Protéger `main` des dépôts « team » ? | **Oui, et un contrôle `branch-protection` le montre.** Exploitant, 2026-11-29 ; étendue à la phase 1 par la décision 14 |
| 9 | Une personne de plusieurs teams ? | **Elle choisit, aucune présélection.** Exploitant, 2026-11-29 |
| 10 | Comment écrire sous l'identité du développeur ? | **Application OAuth2 Forgejo utilisée par le portail, jamais un `Secret` lu.** Contre la recommandation du brouillon ; renverse la décision 3. Exploitant, 2026-11-29 ; prémisse corrigée par la relecture, voir décision 23 |
| 11 | Qui possède l'organisation créée ? | **Le développeur (`ownerRef`)** ; offre fermée sans `ForgejoUser` ; tenu aussi côté opérateur (§6.3). Exploitant, 2026-11-29 |
| 12 | Quels noms d'organisation ? | **Les noms `<team>-…`** ; le kit accepte les motifs (§6.3). Exploitant, 2026-11-29 |
| 13 | Le kit change-t-il pour toutes les dimensions ? | **Non : motifs seulement dans les dimensions déclarées par l'opérateur**, `organizations` pour weebo-forgejo. Relecture : `check_admin_credentials` [R22] |
| 14 | `main` protégé seulement avant la phase 2 ? | **Dès la phase 1** : Forgejo propose un commit direct à qui peut pousser [R7]. Relecture |
| 15 | Où vit le fichier dans le dépôt « team » ? | **À la racine**, `selfservice-<offre>-<nom>.yaml` : l'Application ne récurse pas [R3]. Relecture |
| 16 | Le compte Forgejo est-il celui de la session ? | **Oui, exigé** (`login` = `preferred_username`). Relecture |
| 17 | Comment le portail lit-il le schéma ? | **Copié par l'opérateur dans le `status` de l'offre** ; les utilisateurs ne lisent pas les CRD [R19] ; dialecte Kubernetes converti. Relecture |
| 18 | `branch-protection` par quel appel ? | **Champ `protected` de `GET branches/{b}`**, déjà lu ; `/branch_protections` exige l'admin du dépôt [R20]. Relecture |
| 19 | `branch-protection` allumé pour tous ? | **Non, derrière un réglage éteint par défaut** : il ferait passer en « à faire » les projets existants. Relecture |
| 20 | Comment refuser `weebo-x` à la team `portail`, et `portail-B` ? | **Politique et `Deny` générés par `catalog-teams` ; règle de casse sur `spec.name`.** Relecture. **La règle de casse est renversée par la décision 25** |
| 25 | La règle de casse CEL sur `spec.name` et `spec.username` casse l'adoption d'un compte existant (`Alice_X`) par l'importer de weebo-forgejo : que faire ? | **Aucune règle CEL ; weebo-forgejo compare les noms d'organisation et d'utilisateur sans casse, côté requête et côté règles.** Renverse la décision 20 sur ce point ; §6.3, §6.P.11 et T12 se lisent avec le §18. Exploitant, 2026-11-29 |
| 21 | L'organisation `<team>` elle-même ? | **Non proposée** : elle existe déjà, elle porte le dépôt « team ». Relecture |
| 22 | Les teams sont-elles secrètes dans l'offre ? | **Non : `status.teams[]` lisible par tout utilisateur connecté, accepté (T8).** Relecture |
| 23 | Le risque de la phase 2, sur une prémisse corrigée (le refus des admins est fait par le portail ; un portail compromis obtient des jetons complets, qui peuvent poser une clé SSH durable [R23]) ? | **L'application OAuth2 reste la voie**, en connaissance de cause, avec les prérequis du §13 (comptes admin séparés, jetons de 5 min, `INVALIDATE_REFRESH_TOKENS`). Va dans le sens de la recommandation. Exploitant, 2026-11-29 |
| 24 | L'écart avec la décision Q26 de la RFC 0007 [R2] ? | **Acté** : Q26 est amendée, un renvoi est écrit dans la RFC 0007. À revoir quand la RFC 0016 de weebo-si [R11] remplacera l'AppProject de `catalog-teams`. Exploitant, 2026-11-29 |
| 26 | Raccourcir les jetons OAuth2 de Forgejo (T5, §13 : `ACCESS_TOKEN_EXPIRATION_TIME` 300 s, jeton de rafraîchissement court et à usage unique), pour toute l'instance ? | **Non : la durée de vie des jetons n'est jamais raccourcie.** Le bloc `[oauth2]` est retiré de weebo-si ; Forgejo garde ses valeurs par défaut. Retire un prérequis de la décision 23 ; le risque résiduel de T5 et T6 grandit d'autant (un jeton fuité vit plus longtemps), accepté. Exploitant, 2026-11-29 |

### Still open

Aucune.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | `SelfServiceOffer` et passe `offers` (schéma copié, état du dépôt « team »), rôle de lecture, routes `offers` et `render` avec garde d'origine et limites, choix de team, validation `jsonschema`, test CI des offres, onglet et route, offre `Component`, lien `_new` ; `branch-protection` derrière son réglage. Prérequis : `main` protégé. Aucune écriture. Utile seule |
| 2 | Flux OAuth2 Forgejo (`portal-auth`), `/auth/forgejo/callback` (délais, `state`, `sub`, PKCE, refus admin et login), écritures Forgejo côté portail, reprise ; prérequis du §13 |
| 3 | Kit (motifs par dimension), weebo-forgejo (motifs `organizations`, règle de casse, `ownerRef` exigé), chart `catalog-teams` (politique et `Deny` générés, quota, `ForgejoUser`), puis offre `forgejo-organization` |

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | weebo-si `0.docs/content/docs/platform/index.mdx` : P4 (l. 40-46), tableau de maturité (l. 301) | weebo-si `02cd046b` | §1, §2.3, §3, §12 |
| R2 | RFC 0007 : §5.4 (l. 660), Q2 (l. 1312), Q26 (l. 1327), T4 (l. 976) | weebo-portail `7bf6b7a`, Accepted | §1, §4.2, §7, §12, décision 24 |
| R3 | weebo-si `2.argo/helm/catalog-teams/templates/teams.yaml:55-72` (AppProject : `Component`, `WeeboSiProject`), `:85` (`path: .`, sans `directory`), `values.yaml:23-41` (dépôts `<team>/platform`, `main`, organisation de la team) | **arbre de travail de weebo-si** au 2026-11-29 (dossier non commité, base `02cd046b`) : à re-épingler au commit qui l'ajoute | §2.1, §4.2, §13, décisions 15 et 21 |
| R4 | weebo-operator-kit `crates/weebo-kit-domain/src/allow_list.rs:53-108` (`evaluate` : sans politique tout est permis, sinon refus ; `Deny` l'emporte) ; politiques déployées : forgejo `templates/operator/namespace-policy.yaml:21-38`, che `hardening/templates/forgejo-policy.yaml:13-18` | kit `98bae57`, weebo-si `02cd046b` | §2.1, §4.2, T1 |
| R5 | weebo-angos `crates/api/src/local_instance.rs:156-159`, weebo-batlehub `crates/api/src/common.rs:20-47` | angos `3ca62d3`, batlehub `d5a8a2c` | §2.1, §3 |
| R6 | `crates/catalog-api/src/lib.rs:197-199` (motif de `slug`) | weebo-portail `7bf6b7a` | §2.2 |
| R7 | Forgejo `routers/web/repo/editor.go:153-156` (`filename`, pas le contenu) et `:219-224` (commit direct si droit de commit) | tag `v16.0.7`, `curl -sfL https://codeberg.org/forgejo/forgejo/raw/tag/v16.0.7/routers/web/repo/editor.go`, 2026-11-29, sha256 `891cd1af107fa96c…` ; déployé : weebo-si `2.argo/helm/forgejo/values.yaml:37` | §4.2, §6.P, décision 14 |
| R8 | Forgejo `routers/api/v1/api.go` : `POST /repos/{username}/{reponame}/contents/*` (`new_branch`), `/pulls` | tag `v16.0.7`, lu le 2026-11-29 | §4.2, §5.2 |
| R9 | https://forgejo.org/docs/v16.0/user/authentication/oauth2-provider/ : « OAuth2 scopes are not yet implemented » ; `modules/setting/oauth2.go:112` ; `routers/web/auth/oauth.go:342` (le réglage n'agit que sur `groups`) et `:532` (autorisation réutilisée sans écran pour un client confidentiel) | lu le 2026-11-29 ; tag `v16.0.7` | §1, §4.2, §7, décisions 3 et 10 |
| R10 | https://forgejo.org/docs/v16.0/user/authentication/token-scope/ | lu le 2026-11-29 | §12 |
| R11 | weebo-si-hardening `docs/rfc/0016-weebo-si-project.md:154-164`, Draft (`docs/rfc/readme.md:101`) | `8440655` | décision 6, décision 24 |
| R12 | `crates/portal-http/src/session.rs:34` (`SameSite::Lax`), `:17` (`__Host-portal-login`), `:21` (`MAX_COOKIE_BYTES`) | weebo-portail `7bf6b7a` | §4.2, §7.2, T7 |
| R13 | `crates/domain/src/build.rs:28-92` (`CheckProvider`, `StatusWriter::for_tab`, `MAX_CHECKS`) | weebo-portail `7bf6b7a` | §6.1 |
| R14 | `crates/portal-auth/src/secret.rs` (`Secret`, doctests `compile_fail`) | weebo-portail `7bf6b7a` | §6.2, T5 |
| R15 | `cargo search jsonschema` → 0.63.2 ; `cargo info` → MIT ; `cargo add jsonschema@0.63.2 --no-default-features` puis `cargo audit` dans un projet de test : 82 crates, 1 571 avis, aucun | 2026-11-29 | §8 |
| R16 | weebo-forgejo `crates/api/src/organization.rs:24-62` (`ownerRef`, sinon le compte admin), `oauth2.rs:32-61` (`ForgejoOAuth2Application`), `namespace_policy.rs:46` (`allowedOrganizations`) | weebo-forgejo `5f9b486` | §4.1, §4.2, §13 |
| R17 | weebo-operator-kit `allow_list.rs:78` et `:92` (`listed.contains`, nom exact), `:124-129` (`namespace_matches`) | kit `98bae57` | §4.2, §6.3 |
| R18 | weebo-forgejo `crates/api/src/repository.rs` (`ForgejoRepositorySpec`, 18 champs de premier niveau) ; aucun CRD `WeeboSiProject` dans weebo-si-operator | weebo-forgejo `5f9b486`, 2026-11-29 | §2.1, §12 |
| R19 | `grep -rl customresourcedefinitions` sur `deploy/` de weebo-portail et `2.argo/`, `2.helm/` de weebo-si : aucune règle de lecture des CRD pour les utilisateurs | 2026-11-29 | décision 17 |
| R20 | Forgejo `routers/api/v1/api.go:859-867` (`/branch_protections` sous `reqAdmin()`), `:852-858` (`/branches` sous `reqRepoReader`), `modules/structs/repo_branch.go:14,20` (`protected`) ; appels `head()` existants : `crates/adapters-outbound/src/forgejo.rs:220-231`, `github.rs:380-393`, `gitlab.rs:172-187` | tag `v16.0.7` lu le 2026-11-29 ; weebo-portail `7bf6b7a` | §4.2, §6.1, décision 18 |
| R21 | `crates/portal-http/src/lib.rs:206-210` (délai global de 10 s, 64 requêtes), `crates/portal-http/src/limit.rs:1-5` (limiteur en mémoire), `deploy/charts/weebo-portail/templates/portal.yaml:50` (une réplique) | weebo-portail `7bf6b7a` | §4.4, §6.2 |
| R22 | weebo-forgejo `crates/application/src/use_cases/admission.rs:336-368` (`check_admin_credentials` via `evaluate` sur `allowedUsers`), `:128-135` (organisation : son nom, `ownerRef`), `:184-187` (application OAuth2 sans propriétaire → `@instance-admin`), `crates/domain/src/allow_list.rs:60` (`INSTANCE_ADMIN`), `:111-141` (`glob_matches` de `allowedTemplates`) | weebo-forgejo `5f9b486` | §6.3, §13, décisions 13 et 20 |
| R23 | Forgejo `routers/api/v1/api.go:639-642`, `:688-711` (clés SSH, applications OAuth2, runners, courriels de l'utilisateur accessibles au jeton) ; `:595` (seule la création de jeton d'accès est refusée à un jeton OAuth2) | tag `v16.0.7`, lu le 2026-11-29 | §7, T5, T6, décision 23 |
| R24 | `git -C weebo-si remote -v` : `github.com/batleforc/weebo-si` et `git.batleforc.fr` ; sources des Applications de `2.argo/app` sur `github.com` | weebo-si `02cd046b`, 2026-11-29 | §7, décision 23 |
| R25 | `crates/portal-http/src/config.rs:22-27` et `crates/operator/src/main.rs:121-134` (`deny_unknown_fields`) | weebo-portail `7bf6b7a` | §13 |
| R26 | Commits livrés : weebo-portail `c457f99` (phases 1 et 2), `86ef9ba` (phase 3), tag `v0.1.0` ; weebo-operator-kit tag `v0.34.0` ; weebo-forgejo `8a52ae2`, tags `v0.12.0` et `v0.12.1` ; weebo-si `e61cbc50` sur `feat/portal-catalog` (re-épingle R3) | 2026-11-29 | §18 |
| R27 | CI de `main` de weebo-portail (`26a56f0`), `task audit` local ; `cog bump` de weebo-forgejo (audit et suite complète) ; e2e kind du workflow `publish` de weebo-forgejo, deux variantes | 2026-11-29 | §18 |

---

## 18. Revision against the tree (2026-11-29)

Le code des trois phases est livré [R26] ; **rien n'est déployé** : weebo-si
attend sur `feat/portal-catalog`, et chaque fonction arrive éteinte. Ce
paragraphe dit ce qui diffère du texte ; les sections précédentes restent
telles qu'elles ont été acceptées.

### Ce qui a été livré

| Phase | Où | Version |
| --- | --- | --- |
| 1 et 2 | weebo-portail `c457f99` | `v0.1.0` (images et chart signés) |
| 3, portail | weebo-portail `86ef9ba` | `v0.1.0` |
| 3, kit | `Rule::patterned`, `pattern_matches` | weebo-operator-kit `v0.34.0` |
| 3, opérateur | weebo-forgejo `8a52ae2` | `v0.12.1` (`v0.12.0` n'a publié que l'image `-static`) |
| 3, plateforme | weebo-si `e61cbc50` | branche, non fusionnée |

### Écarts

Décision renversée :

- **Décision 20, règle de casse** (§6.3, §6.P.11, T12) : pas de règle CEL
  sur `ForgejoOrganization.spec.name` ni `ForgejoUser.spec.username`. Elle
  refusait l'adoption d'un compte existant par l'importer (`Alice_X`).
  weebo-forgejo met en minuscules les organisations et les utilisateurs, de
  la requête comme des règles, avant `evaluate` : `portail-B` est jugée
  comme `portail-b`, donc refusée par le même `Deny`. Décision 25.

Phase 1 :

- `teamRepo.protected` est par team (`teams[].teamRepo`), pas par offre :
  c'est le dépôt qui est protégé, et une team n'en a qu'un.
- `observedAt` est la dernière modification ; la fraîcheur vient d'un
  battement `self-service` dans `catalog-index`, pour ne pas réécrire chaque
  offre à chaque passe.
- Appartenance = « peut lister les `Component` du namespace de la team », la
  règle du reste du portail, au lieu d'un `get` du namespace.
- L'onglet apparaît dès que la fonction est allumée, même sans offre.
- §10.1 : pas de métriques Prometheus, le dépôt n'en expose aucune ; les
  mêmes faits sont des champs de journal. Pas de « N offres » au démarrage.
- `format` du schéma va aussi dans `notChecked` ; `kind.plural` est
  optionnel.
- **Raccourci** : l'onglet sonde au plus 64 namespaces de team à chaque
  chargement, sans cache (`shortcut:` dans le code).

Phase 2 :

- Le message « mauvais compte » nomme le login de la session, pas le compte
  Forgejo autorisé : le portail n'a pas à répéter un nom qu'il refuse.
- Après une panne de Forgejo, le cookie de flux est gardé pour que
  « Réessayer » reprenne.
- « Commit écrit par ce flux » (T14) = auteur, message avec son suffixe,
  contenu, tête de branche ; 502, 503 et 504 valent « Forgejo en panne ».
- Au-delà de 8 retours simultanés, la réponse est « Forgejo ne répond pas »
  au lieu d'une attente.
- La CA de Forgejo réutilise `[auth] ca_file`.
- §10.1 : l'alerte `invalid_client` est écrite dans `docs/metriques.md`
  (2026-12-03) sur `weebo_portal_selfservice_pull_requests_total` ; la
  poser dans l'outil d'alerte de weebo-si reste un geste là-bas.
- §4.4 : l'API des offres renvoie en plus `forgeUrl`, `pullRequests.ready`
  et `login` ; `Viewer` gagne `sub`.

- **Décision 26, durée des jetons** (T5, §13, décision 23) : le bloc
  `[oauth2]` n'est pas posé dans weebo-si (retiré en `ad79351a`) ; les
  jetons OAuth2 de Forgejo gardent leur durée par défaut. Les autres
  mitigations de T5 tiennent ; son risque résiduel grandit.

Phase 3 :

- Sans `ForgejoUser` pour la personne, le rendu répond 409
  `no_forgejo_user` ; ce n'est pas une raison de fermeture dans la liste
  des offres (décision 11 : l'opérateur ne connaît pas le lecteur).
- `members` de `catalog-teams` est une table `login: utilisateur
  Kubernetes` : l'apiserver nomme les personnes `labsso:<e-mail>`, pas par
  leur login.
- La copie du CRD `ForgejoOrganization` dans les tests du portail n'a pas de
  test de dérive (le dépôt source est ailleurs).

### §6.P : ce qui a été observé

**Aucune des douze observations n'a été faite contre le client réel** :
ni Chrome, ni `git.weebo.poc`, ni le cluster. Ce que les suites ont observé
à la place [R27] :

| Observation | Preuve dans l'arbre |
| --- | --- |
| 1, 2 | `the_offers_list_the_viewer_teams_and_a_team_is_required`, `render_gives_the_yaml_the_file_and_the_link_once_protected` (apiserver simulé) |
| 3 | non observée : demande Argo CD et l'opérateur sur le cluster |
| 4, 5, 6 | `the_schema_refuses_under_the_field_and_types_come_first`, `a_team_that_is_not_yours_is_refused_before_any_read`, `closed_and_forged_offers_are_refused` |
| 7, 8 | `the_pull_request_is_opened_under_the_person_and_the_token_never_leaks`, `admins_unknown_admins_and_other_logins_are_refused_before_any_write` (réponses Forgejo enregistrées) ; l'absence d'écran de consentement à la seconde PR n'est pas observée |
| 9 | tests de la passe `branch-protection` (réponses enregistrées) |
| 10 | `a_tampered_state_another_session_or_a_wrong_verifier_write_nothing` |
| 11 | `an_organization_is_owned_by_the_developers_forgejo_user` ; côté opérateur, tests d'admission de weebo-forgejo (`an_organization_without_owner_is_the_instance_admins`, casse) ; les messages de refus sur le cluster ne sont pas cités |
| 12 | `patterns_only_in_declared_dimensions` (kit), `organizations_match_patterns_users_do_not` (weebo-forgejo) ; e2e kind de weebo-forgejo vert ; les politiques déployées de weebo-si n'ont pas été rejouées |

Ces observations restent à faire au déploiement, lot par lot ; un écart
trouvé alors s'ajoute ici.

### §7 : une preuve par menace

| # | Preuve |
| --- | --- |
| T1 | `closed_and_forged_offers_are_refused`, `a_stale_pass_closes_every_offer` ; le refus d'Argo CD n'est pas testé ici |
| T2 | `a_team_that_is_not_yours_is_refused_before_any_read` ; la revérification entre le clic et le retour de Forgejo : `a_team_left_between_the_click_and_the_return_writes_nothing` (2026-12-03) |
| T3 | `every_shipped_offer_matches_its_crd`, `the_gate_refuses_a_broken_offer`, `closed_and_forged_offers_are_refused` |
| T4 | `hostile_values_never_shape_the_yaml` ; cible de fuzz `selfservice_render` |
| T5 | `the_pull_request_is_opened_under_the_person_and_the_token_never_leaks`, `only_https_forges` ; les réglages `[oauth2]` de la mitigation ne sont pas posés (décision 26) |
| T6 | `admins_unknown_admins_and_other_logins_are_refused_before_any_write` ; risque résiduel inchangé (décision 23) |
| T7 | `the_origin_guard_refuses_cross_site_posts`, `the_origin_guard_wants_json_and_our_origin` |
| T8 | accepté, sans test |
| T9 | `thirty_renders_a_minute_per_user`, `the_origin_guard_the_rate_and_the_protected_branch_hold` |
| T10 | `assert-render.sh` (aucun rôle ne lit `secrets`) |
| T11 | `a_tampered_state_another_session_or_a_wrong_verifier_write_nothing`, `begin_asks_for_a_code_with_pkce_and_no_scope` |
| T12 | la règle de casse **n'existe pas** (décision 25) ; à sa place : comparaison sans casse, prouvée par `organizations_match_patterns_users_do_not` de weebo-forgejo ; le rendu du chart `catalog-teams` n'a pas de test automatique |
| T13 | `assert-render.sh` (écriture de `selfserviceoffers` réservée à l'opérateur), `closed_and_forged_offers_are_refused` |
| T14 | `a_branch_prepared_by_someone_else_is_refused` |
| T15 | `a_pull_request_url_outside_the_forge_is_not_shown` |

### §8 : ce qui a été livré

- `jsonschema` `=0.63.2`, `default-features = false` ; kit `v0.34.0`.
- `task audit` de weebo-portail : vert le 2026-11-29.
- weebo-forgejo `v0.12.1` porte deux exceptions datées, expirant le
  2026-12-05, après quoi son `task audit` échoue de lui-même :
  RUSTSEC-2026-0620 (`curve25519-dalek` 4.1.3 par `ssh-key`, sans version
  stable corrigée) et CVE-2026-137898 (`pam-libs` de l'image de base Red
  Hat, sans correctif ; rien dans l'image n'appelle PAM).
- Images du portail : `linux/amd64` seulement.

### §4.5 : les maquettes

Les écrans livrés n'ont pas été comparés aux maquettes dans un navigateur :
aucune capture. Écarts connus par le code : le message « mauvais compte »
(phase 2, plus haut) et un message `no_forgejo_user` que les maquettes ne
prévoyaient pas.
