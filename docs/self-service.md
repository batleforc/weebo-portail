# Le self-service, phases 1 et 2 (RFC 0010)

Le portail gagne un onglet **Self-service** : la liste de ce qu'une team peut
demander à la plateforme, un formulaire par offre, et l'objet Kubernetes qui
en résulte, validé contre le schéma de son CRD, prêt à entrer dans le dépôt
« team » par une pull request. **Rien n'est écrit**, ni dans le cluster ni
sur la forge : le développeur colle le YAML dans Forgejo et choisit « nouvelle
branche et pull request ». Argo CD l'applique après la fusion (GitOps, P4).

En **phase 2** (éteinte par défaut), le portail ouvre lui-même la pull request
**sous l'identité Forgejo du développeur** : au clic, il obtient par une
application OAuth2 Forgejo un jeton de la personne, fait deux écritures avec,
et le jette (voir « Phase 2 » plus bas). La **phase 3** ajoute l'offre
`forgejo-organization` (voir « Phase 3 » plus bas).

## Ce qui tourne

```mermaid
flowchart LR
    C["chart : selfService.offers"] --> O["catalog-operator"]
    O -- "list (Role dans argocd)" --> AP["AppProject team-*"]
    O -- "get par nom" --> CRD["CRD de chaque offre"]
    O -- "list" --> NP["*NamespacePolicy nommées"]
    O -- "GET branches/main (jeton de lecture)" --> F["Forgejo"]
    O -- "écrit spec + status" --> SO["SelfServiceOffer"]
    P["portal, jeton de la personne"] -- "get/list (catalog-selfservice-reader)" --> SO
    P -- "list components team-x (appartenance)" --> K["apiserver"]
```

- **`SelfServiceOffer`** (`catalog.weebo.io/v1alpha1`, cluster) : `spec` est
  l'offre du chart ; `status` porte `conditions` (`Ready`, `InvalidOffer`),
  `observedAt` (heure du dernier changement), `crdVersion`
  (`<version>/<generation>`), `schema` (l'`openAPIV3Schema` du CRD, que les
  utilisateurs ne peuvent pas lire eux-mêmes), `open`, `closed`, et
  `teams[]` (256 au plus) : `{ team, open, reason, teamRepo: { protected } }`.
  `kubectl get selfserviceoffer` montre `OPEN`, `CLOSED`, `REASON`.
- **Passe `offers`** de l'opérateur, à chaque `resync`, sur le modèle de la
  passe `usage` : une erreur est un avertissement, jamais un changement de
  santé ; le `status` n'est écrit que s'il change ; feature éteinte, chaque
  `SelfServiceOffer` est balayé. Lectures : **une** liste des `AppProject`
  dans le namespace d'Argo CD, un `get` du CRD de chaque offre, une liste de
  chaque `*NamespacePolicy` nommée par une offre, un `GET branches/main` par
  dépôt « team » (le champ `protected`). Une passe qui a lu les teams et les
  `AppProject` bat `self-service` dans `catalog-index`.
- **Une offre est ouverte pour une team** quand l'`AppProject` `team-<team>`
  laisse passer le `group/kind` (règle d'Argo CD : liste blanche vide =
  tout, liste noire gagnante, `*` joker), que le CRD est installé, et que les
  politiques de l'opérateur visé autorisent `team-<team>` (fonction
  `evaluate_policies` de `weebo-kit-domain`, références vides). Raisons, dans
  cet ordre : `Unknown` (AppProject illisibles), `NotInAppProject`,
  `CrdMissing` / `Unknown`, `Unknown` (politique illisible, hors CRD absent :
  jamais « pas de politique, donc permis »), `DeniedByPolicy`, `Open`.
- **Portail** : il ne lit que des `SelfServiceOffer`, avec le jeton de la
  personne, et **refait les contrôles du §4.3** sur chaque offre lue (une
  offre forgée, non `Ready`, ou avec `server_set` en phase 1 est fermée
  `InvalidOffer`). Battement `self-service` plus vieux que trois `resync` :
  toutes les offres `Unknown`, fermées.

## Configuration

Chart (tout éteint par défaut, aucune offre) :

```yaml
operator:
  checks:
    branchProtection: false       # contrôle branch-protection (décision 19)
selfService:
  enabled: false
  forge: forgejo                  # un id de operator.forges : son jeton de lecture lit main
  forgeUrl: https://git.weebo.poc # la seule cible du lien « Créer le fichier »
  teamRepo: "{team}/platform"
  branch: main
  offers: []
```

L'offre documentée (`tests/values-forges.yaml`, vérifiée en CI) :

```yaml
selfService:
  offers:
    - id: component                       # [a-z0-9-]{1,40}, nom de l'objet
      title: "Déclarer un projet"
      kind: { group: catalog.weebo.io, version: v1alpha1, kind: Component }
      file: "selfservice-component-{name}.yaml"   # à la racine du dépôt
      # policy: { group, version, kind }  # *NamespacePolicy de l'opérateur visé
      fields:
        - { path: metadata.name, label: "Nom", type: dns-label, required: true }
        - { path: "spec.locations[0].forge", label: "Forge", type: enum, values: [forgejo, github, gitlab], default: forgejo }
        - { path: "spec.locations[0].slug", label: "Dépôt", type: slug, required: true }
        - { path: spec.visibility, label: "Visibilité", type: enum, values: [Team, Public], default: Team }
```

Types de champ : `dns-label`, `slug` (forme générale, le motif exact est
celui du CRD), `enum` (`values`), `int` (`min`, `max`), `text` (sans
caractère de contrôle), `bool` (`true` ou `false`, une case à cocher, rendu
en booléen ; RFC 0011). Toute valeur : 256 octets au plus. `names`
(`{team}` ou `{team}-*`) borne la valeur par la team choisie ; `same_as`
recopie un autre champ en minuscules ; `plural` sur un `kind` quand le
pluriel n'est pas le kind en minuscules plus `s` (`ies` après un `y`).

Le chart rend `[features.self_service]` (opérateur : `forge`, `team_repo`,
`branch`, `offers` ; portail : `forge_url`, `team_repo`, `branch`) et
`[plugins.branch-protection]` (RFC 0020, ex-`[features.checks]`)
**seulement quand ils sont allumés**. Revenir à une image
antérieure : éteindre d'abord (`deny_unknown_fields`).

Refusé au démarrage de l'opérateur : `forge` absent de `[[forges]]`,
`team_repo` sans `{team}` ou qui n'est pas `owner/repo`, nom de branche
bizarre. Une offre qui viole le §4.3 n'arrête pas l'opérateur : elle est
publiée `Ready=False`, raison `InvalidOffer`, et journalisée. Refusé au
démarrage du portail : `forge_url` qui n'est pas `https://<hôte>` seul, même
contrôles sur `team_repo` et `branch`.

### Contrôles du §4.3 (opérateur et portail)

| Condition | Pourquoi |
| --- | --- |
| aucun champ, plus de 32, `id` hors `[a-z0-9-]{1,40}`, deux offres de même `id` | une offre mal écrite n'apparaît pas à moitié |
| `file` sans `{name}`, avec `/`, hors `[a-z0-9{}._-]`, autre `{…}`, commençant par `.` | il devient un chemin de dépôt |
| un champ ni `metadata.name` ni sous `spec.` ; sous `spec.ownerRef`, `spec.instanceRef`, `spec.sharedWith` ou un `server_set` ; deux fois le même chemin | liste autorisée (T3) |
| `names` autre que `{team}` ou `{team}-*` | `{team}*` couvrirait `portailmobile` |
| `enum` sans valeurs, `default` hors type, `same_as` qui ne vise pas un autre champ | |
| pas de champ `metadata.name` requis de type `dns-label` | c'est le nom du fichier |

## API

| Méthode | Chemin | Qui | Limite |
| --- | --- | --- | --- |
| GET | `/api/v1/self-service/offers` | session ; les teams dont la personne liste le namespace (64 sondées au plus) | celle de `/api/v1` |
| POST | `/api/v1/self-service/render` | session + garde d'origine ; membre de la team choisie | 30 par minute par personne, corps de 64 Kio |

`render` (`{ offer, team, values: { chemin: valeur } }`) ne rend rien
d'écrit : `{ offer, team, yaml, file, teamRepo, newFileUrl, notChecked }`.
L'objet est construit en types puis sérialisé par serde ;
`metadata.namespace` vaut toujours `team-<team>`. Validation : chaque champ
par son type, puis l'objet entier contre le schéma copié, après conversion du
dialecte Kubernetes (`nullable`, `x-kubernetes-int-or-string`,
`additionalProperties: false` sauf `x-kubernetes-preserve-unknown-fields`,
`apiVersion`/`kind`/`metadata` ajoutés à la racine), par `jsonschema` 0.63.2
sans fonction par défaut (aucune résolution de `$ref` distant). Le validateur
compilé est gardé par offre et `crdVersion` (64 au plus). Les règles CEL et
les formats restent vérifiés par l'apiserver : `notChecked` les nomme.
`newFileUrl` = `{forge_url}/{team_repo}/_new/{branch}/?filename={file}`,
**seulement quand `main` du dépôt « team » est protégé** ; sinon pas de lien,
et la page dit de faire protéger `main` (décision 14).

| Refus | Code | Texte de la page |
| --- | --- | --- |
| `Content-Type` autre que JSON, `Origin` absent, `null` ou autre que `server.public_url` | 403 `origin` | « Requête refusée : elle ne vient pas du portail. » |
| team absente | 400 `team_required` | « Choisissez la team où créer l'objet. » |
| namespace de la team non listable | 403 `not_member` | « Vous n'êtes pas membre de mobile : demandez l'accès à un membre de la team. » |
| champ requis, hors type, au-delà de 256 octets | 400 `invalid_field` | sous le champ |
| objet refusé par le schéma | 400 `schema` | sous le champ, ou en bas avec le chemin ; message brut en `lang="en"` |
| offre fermée pour la team | 409 `offer_closed` + `reason` | la phrase de la raison |
| clé inconnue, team ou offre mal formée | 400 `bad_request` | |
| trop de demandes | 429 `too_many_requests` | « Trop de demandes : réessayez dans une minute. » |

## Contrôle `branch-protection`

Carte d'un projet, plugin `branch-protection` (RFC 0020 :
`[plugins.branch-protection] enabled = true`, chart
`plugins.branch-protection.enabled` ; `[features.checks] branch_protection`
et `operator.checks.branchProtection` en restent des alias, éteint) : le champ `protected` de
`GET …/branches/{b}` que les trois forges renvoient déjà à l'appel `head()`
(ajouté à `BranchJson` de Forgejo, GitHub et GitLab), aucun nouvel appel,
jamais `/branch_protections`. Premier emplacement confirmé : `Unprotected`
(à faire, « la branche par défaut n'est pas protégée → la protéger dans la
forge »), `Protected` (bon), `NoAnswer` (inconnu). Une forge muette garde le
dernier jugement.

## Page

`/self-service[/<offre>]`, onglet « Self-service » quand la feature est
allumée. La team d'abord : une seule, prise et affichée ; plusieurs, un
groupe de boutons radio sans présélection (filtre au-delà de six), et
« Demander » désactivé, nommé « … — choisissez une team ». Puis « Ouvertes »
et « Fermées », chaque fermeture avec sa raison sur sa ligne ; bandeau « À
faire » quand `main` du dépôt « team » n'est pas protégée. Formulaire :
erreurs sous le champ (`aria-describedby`, focus sur la première), refus en
`role="alert"`. Résultat : focus sur son titre, YAML en texte, « Copier le
YAML » annoncé dans une région polie, lien Forgejo (nouvel onglet) ou
consigne. `task ui:stub` montre les cas (trois teams, erreur de schéma pour
un dépôt sans `/`).

## Phase 2 : la pull request ouverte par le portail

### Utilisation

Après « Vérifier », le résultat propose **Ouvrir la pull request**, avec la
phrase « Vous passerez par Forgejo pour autoriser le portail (sans écran après
la première fois). Les comptes administrateurs de Forgejo sont refusés. »

1. Le clic envoie `POST /api/v1/self-service/pull-requests` (bouton désactivé
   pendant la requête). Le portail refait tout ce que fait `render`, exige que
   `main` du dépôt « team » soit protégée, puis pose le cookie chiffré
   `__Host-portal-forge-<8 premiers caractères du state>` (10 min, 4 000
   octets au plus, jamais le cookie de connexion) qui ne contient que `{ offre,
   team, valeurs, sub de la session, state, code_verifier, suffixe }`, jamais
   le YAML. Il répond l'URL d'autorisation de Forgejo ; la page garde la saisie
   en `sessionStorage` et suit l'URL (`location.assign`).
2. Forgejo demande l'autorisation la première fois, puis plus jamais pour ce
   client confidentiel.
3. `GET /auth/forgejo/callback` : `state` (celui du cookie), `sub` (celui de la
   session), échange du code avec le vérificateur PKCE et le secret du
   client, puis `GET /api/v1/user` avec le jeton : **refus si `is_admin` est
   vrai ou absent**, refus si `login` n'est pas le `preferred_username` de la
   session. Il revérifie l'appartenance à la team et que l'offre est ouverte,
   rend l'objet de nouveau, puis fait **deux écritures** avec le jeton de la
   personne : `POST /repos/{o}/{r}/contents` (`files`, depuis la RFC 0012) avec
   `new_branch: selfservice/<nom>-<suffixe>` (branche et fichiers en un
   commit), puis `POST /repos/{o}/{r}/pulls`. Le jeton est jeté ; le jeton de
   rafraîchissement n'est jamais lu.
4. Toujours une redirection : `/self-service/<offre>?selfservice=<issue>[&pr=<n>]`.
   La page restaure le formulaire, le revérifie (le YAML et « Copier »
   restent là), met le focus sur le titre de l'issue ; les refus sont en
   `role="alert"`.

| Issue | Ce que dit la page |
| --- | --- |
| `ok` (`pr`) | « Pull request #12 « Self-service : Component weebo-image (team weebo) » ouverte par max sur weebo/platform · à faire relire par la team. » + lien `{forge_url}/{dépôt}/pulls/<n>` |
| `ok` sans `pr` | Forgejo a renvoyé une URL hors de `forge_url` : la PR est ouverte, aucun lien n'est affiché (T15) |
| `already` | « Déjà déclaré : <fichier> existe sur main. » |
| `admin` | « Refusé : votre compte Forgejo est administrateur… » |
| `login_mismatch` | « Refusé : le compte Forgejo autorisé n'est pas le vôtre (max). » |
| `denied` | « Autorisation annulée dans Forgejo. Rien n'a été écrit. » |
| `expired` | « Délai dépassé (10 min) : recommencez ; votre saisie est conservée. » |
| `session` | « Votre session a expiré pendant l'autorisation : reconnectez-vous. » |
| `state_mismatch` | `state` modifié, ou `sub` d'une autre session : aucun échange de code |
| `forbidden` | « Forgejo refuse : vous ne pouvez pas écrire dans weebo/platform (403)… » |
| `forge_down` | « Forgejo ne répond pas. Rien n'a été écrit ; réessayez, ou passez par la phase 1. » + « Réessayer » |
| `conflict` | la branche du flux existe et n'est pas la sienne (T14) |
| `not_member`, `offer_closed`, `unprotected`, `invalid` | la condition a changé pendant l'autorisation |
| `invalid_client` | identifiants OAuth2 absents ou refusés par Forgejo |
| `error` | le reste (code refusé, réponse illisible) |

**Reprise et double clic.** Le suffixe (64 bits) est tiré une fois par flux.
Si la branche du flux existe déjà, le portail ne reprend que si sa tête est
le commit qui a écrit ce fichier, avec ce contenu, ce message (qui porte le
suffixe) et cet auteur ; une PR déjà ouverte pour cette branche est renvoyée
comme un succès ; sinon `conflict`. Quand Forgejo ne répond pas (`forge_down`),
le cookie du flux est **gardé** : « Réessayer » repasse par la même URL
d'autorisation, et le flux reprend là où il a été coupé (fichier écrit, PR
pas encore). Un nouveau clic est un nouveau flux, donc une nouvelle branche.

**Limites.** `pull-requests` : 6 par minute et par personne, garde d'origine.
Le retour : dans le limiteur de `/auth`, `code` et `state` de 512 octets au
plus, délai propre de 30 s (la couche globale de 10 s ne s'y applique pas),
2 s de connexion et 5 s par appel à Forgejo, 8 retours à la fois (un
neuvième n'attend pas : `forge_down`, et « Réessayer » le reprend), aucune
reprise automatique. La saisie gardée en `sessionStorage` est effacée dès le
retour (la page la garde en mémoire pour « Réessayer ») ; l'objet n'est
rendu de nouveau que si la PR n'est pas ouverte.

### Comptes administrateurs refusés

Un compte Forgejo administrateur est refusé avant toute écriture, même si
Forgejo dit `is_admin: false` pour un autre : le champ est **requis** (absent
= refusé). Le jeton OAuth2 de Forgejo 16 n'a pas de portée : ce refus limite
l'usage légitime, il ne protège pas d'un portail compromis (RFC 0010 T6,
risque accepté, décision 23). Prérequis : comptes admin Forgejo séparés des
comptes de tous les jours.

### Révoquer l'autorisation

- **Une personne** : Forgejo › Réglages › Applications › « Applications
  autorisées » › révoquer « Portail ». Le prochain clic redemande
  l'autorisation.
- **Tout le monde** (retour arrière de la phase 2) : supprimer d'abord le
  `ForgejoOAuth2Application` du portail (révoque autorisations et jetons),
  puis retirer le montage et `selfService.openPullRequests`. Éteindre
  seulement le bouton laisse le risque T6 ouvert. Revenir à une image
  antérieure : éteindre d'abord (`deny_unknown_fields`).

### Sortie de secours : la phase 1

Tout refus garde le YAML et « Copier » ; le lien « Créer le fichier dans
Forgejo » reste sous le résultat dès que `main` est protégée. Sans les
fichiers du client OAuth2, le bouton est désactivé avec sa raison et la
phase 1 marche comme avant.

### Configuration

```yaml
selfService:
  openPullRequests: false          # phase 2
  oauthSecret: portal-forgejo-oauth  # Secret écrit par l'opérateur Forgejo
```

Le chart rend `open_pull_requests = true`, `oauth_client_id_file` et
`oauth_client_secret_file` (`/run/secrets/forgejo-oauth/FORGEJO_CLIENT_ID`,
`…/FORGEJO_CLIENT_SECRET`), et monte le Secret **optionnel**, en lecture
seule, ses deux clés seulement. Les fichiers sont relus à chaque échange
(rotation sans redémarrage) ; absents, seul le bouton est désactivé. Le
portail refuse au démarrage `open_pull_requests = true` sans les deux
chemins. L'URI de retour est `{public_url}/auth/forgejo/callback`. Le CA de
Forgejo est celui de `[auth] ca_file` (même CA interne que Dex). Aucun droit
n'est ajouté au portail ; la politique réseau laisse déjà passer Traefik.

Prérequis weebo-si (écrits, non appliqués ; les jetons OAuth2 de Forgejo
gardent leur durée par défaut, RFC 0010 décision 26) : le
`ForgejoOAuth2Application`
`portal-forgejo-oauth` (client confidentiel, une seule URI de retour,
propriétaire `ForgejoUser` nommé), la règle de `ForgejoNamespacePolicy` qui
autorise le namespace du portail pour ce kind, et les valeurs du portail.

## Phase 3 : créer une organisation Forgejo

L'offre `forgejo-organization` (exemple : `tests/values-forges.yaml` du chart)
rend un `ForgejoOrganization` dans `team-<team>` :

- son nom commence par `<team>-` (`names: ["{team}-*"]`) ; `spec.name` reprend
  `metadata.name` ;
- `spec.ownerRef` est **posé par le serveur** (`server_set`), jamais un champ :
  c'est le `ForgejoUser` de `team-<team>` dont `spec.username` vaut le login
  de la session (casse ignorée), lu avec le jeton de la personne. Aucun →
  409 `no_forgejo_user`, « Vous n'avez pas de compte Forgejo déclaré dans
  weebo : demandez à un admin de la team. » ;
- `server_set` n'est accepté que si une **règle d'offre** d'un plugin activé
  le pose (RFC 0020 §6.7) : l'offre la nomme par `behavior:
  <plugin>.<règle>`. La seule règle est `forgejo-org.owner` (`spec.ownerRef`
  d'un `ForgejoOrganization`) ; une offre d'organisation avec `server_set`
  et sans `behavior` en est l'alias, et le chart active alors le plugin
  `forgejo-org` pour le portail. Une règle d'un autre `kind`, éteinte, ou
  qui ne pose pas exactement ces chemins ferme l'offre `InvalidOffer`.

Le dernier filet est l'opérateur Forgejo (weebo-forgejo, après la version du
kit qui suit v0.33.0) : `allowedOrganizations` accepte les motifs (`a-*`),
`allowedUsers` reste en noms exacts, une organisation sans `ownerRef` compte
`@instance-admin` comme utilisateur, et les noms sont comparés sans casse.

Prérequis weebo-si (`2.argo/helm/catalog-teams`, `forgejoOrganizations.enabled`) :
`ForgejoOrganization` dans l'AppProject de la team, quota de 5, la
`ForgejoNamespacePolicy` `catalog-teams` générée avec ses `Deny`, un
`ForgejoUser` observé par membre (`teams.<team>.members`) et le droit de les
lister. Tant que ce n'est pas posé, l'offre est fermée `NotInAppProject`.

Retour arrière : éteindre `forgejoOrganizations.enabled` **avant** de revenir à
un weebo-forgejo antérieur (sinon un `Deny` à motif devient un nom littéral
qui ne refuse rien).

## Parcours : plusieurs offres, un formulaire, une pull request (RFC 0012)

Un **parcours** est une liste d'offres existantes, déclarée dans les valeurs
du chart (`selfService.paths`, exemple complet en commentaire de
`values.yaml` et dans `tests/values-paths.yaml`). « Nouveau projet » enchaîne
« Créer un dépôt » et « Déclarer un projet » : un nom, une pull request, deux
fichiers dans un seul commit.

Un parcours **ne fait que préremplir**. Ses champs (`dns-label`, `enum`,
`int`, `bool` ; jamais `text` ni `slug`) sont typés, puis posés dans les
valeurs de chaque étape par `{team}` et `{champ}`. Chaque étape passe ensuite
par le rendu de son offre, sans changement : offre ouverte, `names`, chemins
interdits, schéma du CRD. Un champ d'offre que l'étape ne nomme pas prend le
défaut de l'offre.

| Règle | Effet |
| --- | --- |
| Une étape fermée ou absente | le parcours est fermé pour la team, avec l'étape et sa raison (`UnknownOffer` si l'offre n'existe pas) |
| Une étape refusée au rendu | la réponse est son erreur, `step` nomme l'offre, rien n'est écrit |
| Une partie des fichiers existe sur `main` | issue `exists`, rien n'est écrit ; tous : « déjà déclaré » |
| Identifiant égal à celui d'une offre | parcours fermé `InvalidPath` |
| Sans phase 2 | les objets sont rendus l'un sous l'autre (`---`), à coller dans un seul fichier |

Refusé au démarrage du portail (`check_path`) : un `{x}` inconnu, un champ
`text` ou `slug`, un lien hors `https://` ou dont l'hôte porte un `{…}`, deux
étapes sur la même offre, plus de 8 parcours, 4 étapes, 8 champs ou 4 liens.

| Méthode | Chemin | Corps | Limite |
| --- | --- | --- | --- |
| GET | `/api/v1/self-service/offers` | réponse : `paths[]` (champs, étapes, état par team) | inchangée |
| POST | `/api/v1/self-service/paths/render` | `{ path, team, values: { champ: valeur } }` | les 30 par minute de `render` |
| POST | `/api/v1/self-service/paths/pull-requests` | idem | les 6 par minute de `pull-requests` |

Les liens (`links`) s'affichent une fois la pull request ouverte, sous
« Après la fusion : ». Le portail ne crée pas le workspace Che : il donne le
lien.

**Changement pour une offre seule** : l'écriture passe aussi par
`POST /repos/{o}/{r}/contents` (plusieurs fichiers, un commit), avec un seul
fichier. Le reste du flux est le même.

Tests : `crates/domain/src/paths.rs` (chaque refus du §4.3, la substitution),
`self_service.rs` `a_path_renders_every_step_through_its_offer`,
`a_path_is_refused_where_its_offers_or_the_guards_refuse`,
`a_path_opens_one_pull_request_with_every_file`, `a_path_is_all_or_nothing`,
`a_cut_path_resumes_on_its_own_branch` ; cible de fuzz `path_values` (30 s,
1 040 274 exécutions, aucun plantage) ; `ui/src/SelfServicePage.test.ts`.

Non fait : rien n'a été essayé contre le vrai Forgejo ni le vrai Che ; le
modèle de dépôt de weebo-si n'est pas enrichi ; le parcours n'est pas posé
dans les valeurs de weebo-si (phases 3 et 4 de la RFC 0012).

Limites connues :

- **Le lecteur du catalogue ne lit pas un dépôt tout juste créé** tant que
  l'équipe Forgejo `platform-readers` n'a pas `includesAllRepositories:
  true` (prérequis de la phase 3, dans weebo-si) : sans cela, le projet du
  parcours n'est jamais confirmé.
- **Organisations `<team>-*`** : elles n'ont pas d'équipe `platform-readers`.
  Un dépôt créé par l'offre seule dans une telle organisation, puis déclaré,
  n'est pas confirmé. Le parcours n'est pas touché, il fixe `{team}`.
- **Le lien « Ouvrir dans Che »** est le même pour toutes les teams ; une
  team sans workspaces Che (`mobile` aujourd'hui) obtient un lien inutile.

## Droits (rendus par le chart)

| Objet | Changement |
| --- | --- |
| CRD `selfserviceoffers.catalog.weebo.io` | `task recu` |
| `ClusterRole catalog-selfservice-reader` + `ClusterRoleBinding` | `get/list selfserviceoffers`, lié à `publicReadersGroup` (T8 accepté) |
| `ClusterRole catalog-operator` | + `selfserviceoffers` et `/status` en écriture (toujours, pour balayer) ; quand allumé avec des offres : `get` des CRD des offres **par nom**, `list` des politiques nommées |
| `Role catalog-operator-appprojects` (namespace d'Argo CD) | `list appprojects`, quand allumé |

Le portail n'a toujours aucun droit et ne lit aucun `Secret` par l'API (phase
2 : un Secret monté en fichiers, optionnel).
`assert-render.sh` (34 violations au self-test) : lecteur en lecture seule
lié à un groupe, aucun rôle hors l'opérateur n'écrit une offre ni son
`status` (T13), Role dans `argocd` limité à `list appprojects`, CRD lus par
nom seulement.

## Prérequis weebo-si

- `main` protégé sur chaque dépôt « team », fusion réservée à la team
  (réglage Forgejo, décrit dans `2.argo/helm/catalog-teams/values.yaml`).
- Le rôle de lecture et le Role dans `argocd` viennent de ce chart ;
  `2.argo/helm/portal/values.yaml` porte le bloc `selfService` éteint et
  l'offre à recopier.

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| T1, §6.P.6 | `domain` `an_offer_is_open_only_when_everything_agrees` ; `selfservice_pass.rs` (envtest : AppProject, CRD absent puis présent, `Deny` de la politique) ; `portal-http/tests/self_service.rs` `closed_and_forged_offers_are_refused` (409) |
| T2, §6.P.5 | `self_service.rs` `a_team_that_is_not_yours_is_refused_before_any_read` (403, aucune lecture d'offre) |
| T3, T13 | `domain` `section_4_3_refuses_each_row` ; `self_service.rs` (offre forgée `spec.ownerRef` → `InvalidOffer`) ; `selfservice_pass.rs` (un lecteur ne crée aucune offre) ; `chart_rbac.rs` `the_self_service_rights_hold_on_a_real_apiserver` ; `assert-render.sh` |
| T4 | `domain` `the_object_is_typed_and_its_namespace_forced` ; `self_service.rs` `hostile_values_never_shape_the_yaml` ; cible de fuzz `selfservice_render` (60 s, 687 361 exécutions, aucun plantage) |
| T7 | `self_service.rs` `the_origin_guard_refuses_cross_site_posts` ; unitaire `the_origin_guard_wants_json_and_our_origin` |
| T8 | `self_service.rs` (une personne ne voit que ses teams) ; `selfservice_pass.rs` (deux lecteurs lisent les offres) |
| T9 | `self_service.rs` `thirty_renders_a_minute_per_user` |
| §6.P.1 | `self_service.rs` `the_offers_list_the_viewer_teams_and_a_team_is_required` ; `SelfServicePage.test.ts` |
| §6.P.2 | `self_service.rs` `render_gives_the_yaml_the_file_and_the_link_once_protected` |
| §6.P.3 | non rejouable sans cluster : le fichier est à la racine (`file_name`), l'objet passe le schéma du CRD (`the_schema_refuses_under_the_field`) |
| §6.P.4 | `domain` `the_schema_refuses_under_the_field` ; `self_service.rs` ; `SelfServicePage.test.ts` |
| §6.P.9 | `application` `branch_protection_follows_the_head_and_is_off_by_default` ; `forgejo_recorded.rs`, `github_recorded.rs`, `gitlab_recorded.rs` (`protected` lu avec la tête) |
| CI | `domain/tests/offers_match_crds.rs` (chemins, types, champs requis, dérive de la copie vendue du CRD `Component`) |
| T5, §6.P.7 | `self_service.rs` `phase2::the_pull_request_is_opened_under_the_person_and_the_token_never_leaks` (jeton et jeton de rafraîchissement absents des journaux, réponses, cookies ; seulement en `Authorization` vers Forgejo) ; `portal-auth` : réponse de jeton sans `Debug`, erreur d'analyse jetée |
| T6, §6.P.8 | `phase2::admins_unknown_admins_and_other_logins_are_refused_before_any_write` (`is_admin` vrai, absent, autre `login` : aucune écriture) |
| T7 | `phase2::the_origin_guard_the_rate_and_the_protected_branch_hold` (origine absente, `null`, autre ; 6 par minute ; `main` non protégée ; phase 2 éteinte → 404) |
| T11, §6.P.10 | `phase2::a_tampered_state_another_session_or_a_wrong_verifier_write_nothing` (aucun échange de code ; code d'un autre flux refusé par Forgejo) ; `phase2::cancelled_expired_and_signed_out_flows_say_so` |
| T14 | `phase2::a_branch_prepared_by_someone_else_is_refused` |
| T15 | `phase2::a_pull_request_url_outside_the_forge_is_not_shown` ; `SelfServicePage.test.ts` |
| Reprise, PR existante, déjà déclaré, Forgejo muet, 403 | `phase2::a_cut_between_the_two_writes_resumes_on_retry`, `an_existing_pull_request_is_returned_as_success`, `a_file_already_on_main_is_already_declared`, `forgejo_down_writes_nothing_and_says_so`, `forgejo_refusing_the_write_is_said` |
| Identifiants absents, cookie trop gros, double clic | `phase2::missing_credentials_disable_phase_two_only`, `a_flow_cookie_over_4000_bytes_is_refused_up_front`, `a_double_click_makes_two_flows` ; UI : `SelfServicePage.test.ts` (un seul envoi pendant la requête) |
| T4 (corps de PR) | `forge.rs` `a_fence_outlasts_any_backtick_run_in_the_text` |
| Chart | `chart_config.rs` `phase_two_mounts_the_oauth2_secret_optionally_and_parses` |
| Config | `operator` `self_service_is_closed_at_start`, `the_chart_renders_a_self_service_config_that_parses` ; `portal-http` `self_service_parses_and_refuses_what_section_4_3_lists` |

## Écarts avec la RFC

- **`teamRepo.protected` par team** (`teams[].teamRepo`), pas une fois par
  offre : le dépôt « team » est `{team}/platform`, un par team.
- **`observedAt`** est l'heure du dernier changement du `status` (écrit
  seulement s'il change) ; la fraîcheur est le battement `self-service` de
  `catalog-index`, comme pour `WorkspaceUsage`.
- **Appartenance** : lister les `Component` de `team-<team>` (limite 1), la
  règle du reste du portail (RFC 0007 §5.4), et non un `get` du namespace,
  que les membres n'ont pas.
- **Onglet** affiché quand la feature est allumée, même sans offre (la page
  le dit) : savoir s'il existe une offre coûterait une lecture à chaque page.
- **`server_set`** : seul `spec.ownerRef` d'un `ForgejoOrganization` est posé
  par le portail, par la règle `forgejo-org.owner` depuis la RFC 0020 ;
  toute autre valeur ferme l'offre `InvalidOffer`.
- **Métriques** : à l'origine des champs de journal seulement ; depuis, la
  jauge des offres et le compteur des demandes existent
  (`docs/metriques.md`).
- **Phase 2, issue `login_mismatch`** : la page nomme le login de la
  session, pas celui du compte Forgejo autorisé : la redirection ne porte
  que `selfservice` et `pr`.
- **Phase 2, lien de la PR** : construit par la page sur `forge_url`, le
  dépôt et le numéro ; le numéro n'est passé que si l'URL renvoyée par
  Forgejo commence par `forge_url` (T15).
- **Phase 2, reprise** : le cookie du flux est gardé sur `forge_down` et
  « Réessayer » repasse par la même autorisation ; « le commit du flux » est
  vérifié par l'auteur (login), le message (qui porte le suffixe), le contenu
  et `last_commit_sha` = tête de la branche.
- **Phase 2, CA de Forgejo** : celui de `[auth] ca_file` (pas de clé dédiée).
- **Phase 2, chemin du cookie du flux** : `Path=/`, imposé par le préfixe
  `__Host-` ; il voyage donc avec chaque requête pendant ses 10 minutes.
- **Phase 2, métriques** : le champ de journal (`action="pull_request"`,
  `outcome`) est doublé par
  `weebo_portal_selfservice_pull_requests_total{target,outcome}` (RFC 0012) ;
  l'alerte `invalid_client` est écrite dans `docs/metriques.md` (« Alertes
  à brancher ») ; reste à la poser dans l'outil d'alerte de weebo-si.
- **Phase 3, `NoForgejoUser`** : refus 409 `no_forgejo_user` au rendu (et
  `offer_closed` au retour de Forgejo), pas une raison affichée dans la liste
  des offres : la calculer par team coûterait une lecture de plus par team à
  chaque page.
- **Phase 3, règle de casse** (décision 20, renversée par l'exploitant le
  2026-11-29) : pas de règle CEL sur `spec.name` ni `spec.username`, qui
  cassait l'adoption des comptes existants (`Alice_X`) ; weebo-forgejo
  compare les noms d'organisation et d'utilisateur sans casse. `portail-B`
  est donc accepté comme un nom `portail-*`, et refusé par un `Deny` de
  `portail-b`.
- **Phase 3, copie du CRD `ForgejoOrganization`** : pas de test de dérive
  (la source est dans un autre dépôt) ; à recopier quand weebo-forgejo
  change ce CRD.
- **Phase 3, membres** : `teams.<team>.members` de `catalog-teams` est une
  table `login: utilisateur Kubernetes`, à tenir à la main à côté des
  `WeeboSiUser`.
