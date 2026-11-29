# GitHub, GitLab et le public (lot 5, RFC 0007 phase 3)

Ce que le lot 5 ajoute aux lots 0 à 4 : les forges `github` (GitHub App) et
`gitlab`, les emplacements qu'un projet gagne au-delà de sa déclaration,
l'écart de miroir et le contrôle `mirror` (RFC 0008), et la copie publique
d'un projet `Public`, avec son finalizer et son balayage.

## Ce qui tourne

```mermaid
flowchart LR
    GH["api.github.com<br/>(GitHub App)"] -- "JWT → jeton d'installation (lecture)<br/>puis 3 GET" --> O["catalog-operator"]
    GL["gitlab.com"] -- "3 GET, jeton en lecture" --> O
    FJ["git.weebo.poc"] -- "3 GET" --> O
    M["ForgejoRepository<br/>(cloneAddr)"] -- "relation de miroir" --> O
    O -- "status : emplacements, behind, mirror" --> NS["team-x/Component"]
    O -- "finalizer catalog.weebo.io/public-copy" --> NS
    O -- "copie team-x.nom<br/>(origin: published)" --> P["catalog-public"]
    W["portal"] -- "jeton de l'utilisateur" --> P
```

- **Forge `github`** (`crates/adapters-outbound/src/github.rs`). L'App signe
  un JWT RS256 de 9 minutes (`jsonwebtoken`, moteur aws-lc-rs, sans la
  crate `rsa`), trouve l'installation du propriétaire
  (`GET /repos/{o}/{r}/installation`, gardée en mémoire), crée un jeton
  d'installation (`POST /app/installations/{id}/access_tokens`) **restreint
  à `contents: read` et `metadata: read`** quoi que l'App détienne, le garde
  jusqu'à 5 minutes de son expiration, puis fait les trois `GET` de toute
  forge : le dépôt, `contents/catalog-info.yaml` (brut), la branche par
  défaut. Ce `POST` est la seule requête qui n'est pas un `GET` (T11). Une
  App désinstallée ou absente d'un dépôt répond `404` : `ForgeUnreachable`,
  le dernier état est gardé (§4.3). La clé privée vient d'un fichier
  (`app_private_key_file`), PEM PKCS#1 (`RSA PRIVATE KEY`, le format que
  GitHub remet), lue dans `AppKey`, sans `Debug` ni `Serialize`, prouvée
  par une signature au démarrage ; une clé illisible arrête l'opérateur.
- **Forge `gitlab`** (`gitlab.rs`) : `/api/v4/projects/{owner%2Frepo}`,
  `repository/files/catalog-info.yaml/raw?ref=`, `repository/branches/{b}`.
  Le slug et la branche restent un seul segment (`%2F`). `internal` compte
  comme `private`. Jeton facultatif (dépôt de test public, décision Q11).
- **Socle commun** (`http.rs`) : hôte de la configuration seulement,
  redirections non suivies, 10 s, 64 Kio pour le descripteur, requêtes
  conditionnelles, table des réponses (quota par `x-ratelimit-remaining`,
  `ratelimit-remaining` de GitLab, `Retry-After`), erreurs réduites à un code.
  `AnyForge` réunit les trois `kind` dans la passe des projets.
- **Emplacements rattachés** (RFC 0007 §4.2, « Un dépôt sur plusieurs
  forges »). Après la confirmation du premier emplacement, un projet peut
  gagner jusqu'à 8 emplacements :
  - l'autre côté d'une relation de miroir d'un emplacement déclaré
    (`ForgejoRepository.spec.migrate.cloneAddr` dont l'hôte est celui d'une
    forge configurée) ;
  - l'annotation Backstage `github.com/project-slug` du descripteur (vers
    la forge d'hôte `github.com`) ;
  - l'annotation `catalog.weebo.io/locations: "<forge>:<slug>,…"`.

  Chacun doit être dans `allowed_owners` (sinon ignoré, jamais demandé à la
  forge) et **confirmé par son propre descripteur** ; un emplacement
  rattaché non confirmé n'est pas listé du tout (T5). Il est lu une fois par
  `poll`, par le cache de la forge.
- **Écart de miroir et contrôle `mirror`** (onglet Code). Chaque
  emplacement confirmé est comparé à sa source de miroir si elle est
  confirmée, sinon au premier emplacement. `status.locations[].mirrorOf` et
  `behind` le disent ; le contrôle vaut `Watch` (`NotSameCommit`) dès qu'un
  emplacement n'est pas au même commit, `Ok` (`SameCommit`) sinon, rien en
  dessous de deux commits connus.
- **Copie publique** (§5.5, §6.2, V4, V11). Un `Component` `Public`, dans un
  namespace de team, au descripteur confirmé (gardé si la forge ne répond
  pas) reçoit d'abord le finalizer `catalog.weebo.io/public-copy`, puis sa
  copie `catalog-public/<namespace>.<nom>` : `spec` et `status` seuls,
  labels `origin: published`, `source: <namespace>.<nom>`, `managed-by`,
  aucune annotation ni référence de propriétaire. Écrite seulement si elle
  change. À chaque passe, toute copie absente de la liste voulue est
  balayée ; une déclaration qui n'est plus publiée perd son finalizer une
  fois sa copie partie. Une déclaration supprimée (élagage d'Argo CD)
  attend : la passe supprime la copie, puis retire le finalizer.
- **Portail.** Une copie de `catalog-public` est montrée comme sa
  déclaration (`team-x/nom`), une seule fois ; la fiche lue par la copie
  porte le namespace d'origine. La fiche affiche sous le commit
  « miroir · en retard sur github », « miroir · à jour » ou « pas au même
  commit que github », et l'onglet Code liste le contrôle `mirror` (l'onglet
  Déploiement ne garde que `argocd`).

## Configuration

| Où | Clé | Défaut |
| --- | --- | --- |
| TOML opérateur | `[[forges]]` `kind = "github"`, `app_id`, `app_private_key_file` (pas de `token_file`) | — |
| TOML opérateur | `[[forges]]` `kind = "gitlab"`, `token_file` facultatif | — |
| chart | `operator.forges[]` `{id, kind: github, baseUrl, appId, allowedOwners, pollSeconds}` ; la clé `<id>` du Secret est la clé PEM de l'App | — |
| chart | `kind: gitlab` : la clé `<id>` est le jeton | — |

Refusé au démarrage : `github` sans `app_id` ou sans clé, `github` avec un
`token_file`, `app_id` sur une autre forge, une clé qui n'est pas RSA, un
`kind` inconnu. L'API de `https://github.com` est `https://api.github.com`,
celle d'un GitHub Enterprise `<base>/api/v3`. Le CA interne
(`forgeCaConfigMap`) n'est donné qu'aux forges `forgejo`.

## Droits et réseau (rendus par le chart)

| Objet | Changement |
| --- | --- |
| `ClusterRole catalog-operator` | + `patch` sur `components` (le finalizer) ; ni `update` ni `delete` |
| `ValidatingAdmissionPolicy catalog-operator-components` (+ liaison `Deny`) | hors `catalog-public` et `catalog-unclaimed`, l'opérateur ne crée ni ne supprime un `Component`, et une mise à jour ne change ni `spec`, ni labels, ni annotations, ni les autres finalizers. `failurePolicy: Fail` |
| `CiliumNetworkPolicy catalog-operator` | `toFQDNs` vers `api.github.com` et l'hôte GitLab, port 443 ; DNS par le proxy de Cilium ; Traefik seulement si une forge `forgejo` est configurée |
| `assert-render.sh` | la politique existe, échoue fermée, est liée en `Deny` ; une sortie FQDN de l'opérateur est un `matchName` sur 443 (self-test : 20 violations) |

Le portail n'a toujours aucun droit.

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| §6.P.4 | `application` `the_mirror_gap_follows_the_heads_of_both_forges` (déclaré sur GitHub, miroir Forgejo rattaché, « en retard » puis « à jour ») ; `domain` `the_mirror_check_follows_the_heads` ; `ProjectsPage.test.ts` (« miroir · en retard sur github », « miroir · à jour ») |
| §6.P.14 | `adapters-outbound/tests/public_copy.rs` (envtest, compte de l'opérateur, droits du chart : deux teams → deux copies, lisibles par le groupe des lecteurs ; supprimé de Git → copie supprimée puis objet parti) ; `application` `public_copies_follow_the_declarations_and_their_deletion`, `two_teams_one_name_two_copies` ; `portal-http/tests/projects.rs` (le public vu une fois, fiche par la copie) |
| T5 | `domain` `an_attached_location_is_listed_only_once_confirmed` ; `application` `the_mirror_gap…` (aucun appel au commit de tête d'un emplacement rattaché non confirmé) |
| T6 | `public_copy.rs` : repassé en `Team` → copie balayée et finalizer retiré ; copie orpheline balayée ; l'opérateur ne peut changer ni `spec` ni labels ni supprimer un `Component` de team (`catalog-operator-components`) ; `domain` `copies_are_named_per_namespace_and_only_for_confirmed_public_projects` |
| T7 | App installée sur des dépôts choisis : `github_recorded.rs` (une installation par propriétaire, `repository_selection: selected` ; propriétaire sans installation → `404`) ; jeton restreint à la lecture ; cible de fuzz `descriptor` étendue aux annotations (60 s, 318 441 exécutions, aucun plantage) |
| T8 | `domain` `a_clone_url_is_a_location_of_a_configured_forge_only`, `candidates_come_from_mirrors_and_annotations_and_are_allowed` ; `descriptor` `annotations_name_locations_and_nothing_else` ; `github_recorded.rs` (`301` non suivi), `gitlab_recorded.rs` (`302` non suivi) ; `http` `an_encoded_slash_is_kept_and_the_host_too` |
| T10 | doctest `compile_fail` de `AppKey` (`Debug`) ; `github_recorded.rs` `a_failure_never_carries_a_credential` ; `gitlab_recorded.rs` (jeton absent de l'erreur) ; jetons d'installation en `HeaderValue` sensible |
| T11 | `github_recorded.rs` : tout est `GET` sauf la création du jeton, dont le corps demande exactement `contents: read`, `metadata: read` ; `gitlab_recorded.rs` : `GET` seulement ; doctests `compile_fail` (client HTTP inaccessible) |
| Table des réponses | `github_recorded.rs`, `gitlab_recorded.rs` : 200, 304, 404 dépôt, 404 fichier, 65 Kio, 403 de quota, 429, 502, redirection, App désinstallée, JWT d'une autre clé (`401`) |
| Config | `operator` `github_and_gitlab_forges_are_closed_at_start`, `the_chart_renders_a_config_that_parses` |

Réponses enregistrées : `crates/testkit/fixtures/github/` et
`fixtures/gitlab/`, écrites d'après la documentation REST de GitHub
(version `2022-11-28`) et de GitLab (`/api/v4`), servies par
`testkit::github::RecordedGithub` (qui vérifie le JWT : RS256, la clé de
l'App, `iss`, 10 min au plus) et `testkit::gitlab::RecordedGitlab`. La clé
d'App des tests est générée à l'exécution (aws-lc-rs) : aucune clé privée
dans le dépôt. Aucune App n'est créée, aucune forge réelle appelée.

## Écarts avec la RFC

- **Un miroir se confirme comme les autres** (hypothèse fermée) : la RFC le
  dit confirmé par construction tant que les admins écrivent les
  `ForgejoRepository` ; ici son descripteur doit nommer la team. Un miroir en
  retard sur le changement `owner:` n'est donc pas rattaché avant sa passe.
- **Un emplacement rattaché hors `allowed_owners` est ignoré**, pas
  `LocationNotAllowed` : la team ne l'a pas déclaré, refuser tout le projet
  pour une annotation serait plus large que la règle.
- **Pas de contrôleur** : le finalizer est posé et retiré par la passe
  périodique ; une suppression attend jusqu'à un `resync` (10 min).
- **`patch` sur `components`** pour le finalizer, borné par une seconde
  politique d'admission (`catalog-operator-components`) que la RFC ne
  nomme pas.
- **Une source de miroirs en échec** fait perdre, le temps de la panne, les
  emplacements rattachés par miroir (ils reviennent à la passe suivante).
- **Le partage et la copie publique en `ForgeUnreachable`** : la copie est
  gardée (dernier état, aucun droit ne change, §10.2) ; les partages, eux,
  suivent toujours `Ready=True` (comportement du lot 2, inchangé).
- **Clé d'App PKCS#1 seulement** : `jsonwebtoken` sans sa fonction PEM (une
  dépendance de moins) ; une clé PKCS#8 est refusée au démarrage.

## Au réveil

1. Créer la GitHub App (`Contents: read`, `Metadata: read`, sans webhook),
   l'installer sur les **dépôts choisis** des propriétaires de
   `allowedOwners`, écrire sa clé privée dans Vault
   `mv/portal/forges/github` (propriété `private_key`) et son id dans
   `weebo-si/2.argo/helm/portal/values.yaml` (`appId`).
2. Créer le dépôt de test public sur gitlab.com (Q11), un jeton
   `read_api`/`read_repository` dans Vault `mv/portal/forges/gitlab`
   (propriété `token`).
3. Décommenter les forges `github` et `gitlab` dans les values du portail
   (weebo-si) **après** les deux écritures Vault : le Secret
   `catalog-operator-forges` est tout ou rien.
4. Vérifier que le cluster sert `ValidatingAdmissionPolicy` en `v1` et que
   Cilium a son proxy DNS (règles `toFQDNs`).
5. Observations §6.P.4 (commit poussé sur GitHub avant la passe du miroir)
   et §6.P.14 (un `Component` `Public` supprimé de Git ; deux teams, même
   nom).
