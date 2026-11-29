# Les projets d'une team (lot 2, RFC 0007 phase 2)

Ce que le lot 2 ajoute aux lots 0 et 1 : la CRD `Component`, l'opérateur
qui confirme chaque déclaration sur sa forge et en tire des droits de
lecture, et le portail qui montre les projets avec le jeton de
l'utilisateur.

## Ce qui tourne

```mermaid
flowchart LR
    T["dépôt de déclaration<br/>(team/platform, Argo CD)"] -- "Component.spec" --> NS["team-x"]
    F["Forgejo<br/>(git.weebo.poc)"] -- "3 GET, jeton en lecture" --> O["catalog-operator"]
    M["ForgejoRepository<br/>(miroirs)"] -- "lit" --> O
    U["WeeboSiUser / WeeboSiTeam"] -- "lit" --> O
    O -- "status" --> NS
    O -- "RoleBinding catalog-team-readers,<br/>Role + RoleBinding catalog-share-*" --> NS
    O -- "Component découvert" --> UC["catalog-unclaimed"]
    O -- "battement forgejo, forgejo-cr" --> I["catalog-index"]
    W["portal"] -- "jeton de l'utilisateur :<br/>list, SelfSubjectRulesReview, get" --> NS
```

- **Une passe**, toutes les `resync_seconds` : d'abord les projets (si des
  `[[forges]]` sont configurées), puis les briques et l'index, qui reçoit
  les battements des sources et forges qui ont réussi.
- **Chaque `Component`** d'un namespace marqué `platform.weebo.io/team` (et
  pas `hardening.weebo.io/workspace-namespace`) est évalué :
  1. namespace de team ? sinon `NotATeamNamespace` ;
  2. chaque emplacement sur une forge configurée et dans `allowed_owners` ?
     sinon `LocationNotAllowed`, et **aucun appel** ;
  3. le premier emplacement : dépôt, puis `catalog-info.yaml` de la branche
     par défaut, puis (seulement s'il nomme la team) le commit de tête. Non
     confirmé : `OwnerNotConfirmed`, `status` vidé (seuls la condition et la
     team restent) ; illisible ou plus de 64 Kio : `DescriptorInvalid` ;
  4. les autres emplacements : confirmés un par un ; sinon
     `confirmed: false`, aucun champ, pas d'appel au commit de tête, et
     l'avertissement `LocationNotConfirmed` ;
  5. une team inconnue de `sharedWith` : avertissement `UnknownTeam`.
- **Table des réponses de forge** (§4.3) : `404` sur le fichier = non
  confirmé ; `404`/`401` sur le dépôt, `403` sans quota, `3xx`, `5xx`,
  délai = `ForgeUnreachable`, le dernier état est gardé ; `429` ou `403` avec
  `x-ratelimit-remaining: 0` = quota, plus aucun appel à cette forge avant
  `Retry-After` (ou `poll`).
- **Cadence** : une forge n'est lue qu'à son `poll` (900 s par défaut), le
  reste du temps depuis un cache. Un emplacement nouveau (une déclaration
  ajoutée entre deux `poll`) est lu une fois, tout de suite. Un `status`
  inchangé n'est pas réécrit.
- **Droits** (T6), par namespace de team, à chaque passe : `RoleBinding
  catalog-team-readers` → `ClusterRole catalog-reader` pour les
  `labsso:<e-mail>` des `WeeboSiUser` actifs de la team ; pour chaque projet
  **prêt** partagé, `Role catalog-share-<nom>` (`get` sur ce seul objet) et
  son `RoleBinding` vers les membres des teams connues de `sharedWith`, avec
  une référence de propriétaire vers le `Component`. Tout autre objet de
  l'opérateur (label `app.kubernetes.io/managed-by: catalog-operator`) est
  supprimé. Si la liste des utilisateurs ou des teams échoue, **aucun droit
  ne change**.
- **Miroirs** (`[features.forgejo-cr]`) : un `ForgejoRepository` qu'aucune
  team ne déclare devient `catalog-unclaimed/forgejo.<owner>.<repo>`, label
  `catalog.weebo.io/origin: discovered` ; il disparaît quand une team le
  déclare.
- **Portail.** `GET /api/v1/components` suit §5.4 avec le jeton de
  l'utilisateur : `catalog-public`, puis chaque namespace de l'index
  (`list`), et là où c'est refusé une `SelfSubjectRulesReview` puis un `get`
  par objet partagé. Une page coûte 200 lectures au plus ; au-delà (ou plus
  de 100 objets dans un namespace), `truncated: true`. `GET
  /api/v1/components/{namespace}/{name}` vérifie les deux noms (DNS), lit
  l'objet, puis la copie publique `catalog-public/<namespace>.<name>`, sinon
  `404`. Un projet `Ready=False` ne rend que sa raison et son message.
- **Pages** : `#/projets` (liste : état en motif + mot + teinte, projet,
  team, forges ou raison, « partagé avec vous ») et
  `#/projets/<namespace>/<nom>` (fiche : type, team, visibilité, partages,
  emplacements, avertissements, liens `https://`). Routes par fragment :
  le serveur ne sert que des fichiers.

## Configuration

| Où | Clé | Défaut |
| --- | --- | --- |
| TOML opérateur | `[[forges]]` `id`, `kind = "forgejo"`, `base_url` (https), `token_file`, `ca_file`, `allowed_owners`, `poll_seconds` | aucune forge |
| TOML opérateur | `[features.forgejo-cr]` `enabled`, `forge` | absent |
| chart | `operator.forges[]` `{id, kind, baseUrl, allowedOwners, pollSeconds}` | `[]` |
| chart | `operator.forgeSecret` (clés `<id>`, montées sous `/run/secrets/forges`) | `catalog-operator-forges` |
| chart | `operator.forgeCaConfigMap` / `forgeCaKey` | vide / `ca.crt` |
| chart | `operator.forgejoCr.{enabled,forge}` | `false`, `forgejo` |

Refusé au démarrage (§4.3) : `allowed_owners` vide, `base_url` hors
`https://`, deux forges au même hôte, un `kind` autre que `forgejo`, un id
en double, `poll_seconds` hors 60..86400, `forgejo-cr` vers une forge
inconnue, un `token_file` ou `ca_file` illisible.

## Droits (rendus par le chart)

| Objet | Pour | Droit |
| --- | --- | --- |
| `ClusterRole catalog-operator` | opérateur | en plus du lot 1 : lire `components`, `resources`, `weebosiusers`, `weebositeams`, `forgejorepositories` (si `forgejoCr`) ; `get/patch/update` `components/status` |
| `Role catalog-operator-writer` | opérateur | `resources` **et** `components` dans `catalog-public` et `catalog-unclaimed` |
| `ClusterRole catalog-operator-rbac` | — | `roles`, `rolebindings` ; **jamais lié par le chart** : chaque namespace de team le lie à l'opérateur (weebo-si). `assert-render.sh` refuse un `ClusterRoleBinding` vers lui |
| `CiliumNetworkPolicy catalog-operator` | opérateur | + Traefik (`git.weebo.poc`) quand une forge est configurée |

Le portail n'a toujours aucun droit.

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| T1, §6.P.7 | `portal-http/tests/projects.rs` : `mobile-test` demande le projet de `weebo` → `404`, et son propre client reçoit `403` |
| T5, §6.P.5 | `domain` `declaring_another_teams_repository_teaches_nothing`, `a_second_location_not_confirmed_is_listed_empty` ; `application` `an_unconfirmed_location_gets_no_status_call` ; `adapters-outbound/tests/components_pass.rs` (envtest, statuts réels, aucun appel au commit de tête) |
| T6, §6.P.8 | `domain` `grants_follow_shared_with_exactly` (chaque combinaison) ; `application` `shares_follow_the_declaration_and_survive_a_failed_listing`, `a_refused_declaration_loses_its_share` ; `components_pass.rs` (droits exacts, ajout et retrait, `SubjectAccessReview`) ; `projects.rs` (`200` puis `404`) ; `chart_rbac.rs` (politique) |
| T7 | `domain` `hostile_yaml_is_a_bounded_error` (alias, 65 Kio, 17 documents, profondeur) ; cible `fuzz/fuzz_targets/descriptor.rs` (`task fuzz`, 60 s, sans plantage au lot 2) ; `chart_rbac.rs` (pas de `cluster-admin`) |
| T8 | `slug` `traversal_queries_hosts_and_escapes_are_refused` ; `forgejo` `branch_names_that_could_move_the_path_are_refused`, `urls_stay_on_the_configured_host` ; `forgejo_recorded.rs` (`302` non suivi) |
| T10 | doctests `compile_fail` de `ForgeToken` (`Debug`, `Serialize`) ; `forgejo_recorded.rs` `a_failure_never_carries_the_token` |
| T11 | doctest `compile_fail` (client HTTP interne inaccessible) ; `forgejo_recorded.rs` (que des `GET`) |
| T13 | `domain` `outside_a_team_namespace_is_refused_without_reading` ; `components_pass.rs` (`NotATeamNamespace`, et l'opérateur ne peut pas écrire de droit dans un namespace de workspace) |
| T14 | `testkit/tests/team_quota.rs` (au-delà du `ResourceQuota`, `403 exceeded quota`) ; `application` `forges_are_read_at_their_cadence_and_unchanged_status_is_not_rewritten`, `a_quota_waits_and_keeps_the_last_state` |
| §6.P.2 | `components_pass.rs` et `projects.rs` (`Ready=True`, emplacements, commit) |
| §6.P.3 | `projects.rs` : le portail montre exactement ce que le client de l'utilisateur liste dans `team-weebo` et `catalog-public` ; `list -A` → `403` |
| §6.P.6 | `domain` `a_location_not_allowed_is_never_read` ; `components_pass.rs` (aucune requête vers `torvalds`) |
| §6.P.10 | `chart_rbac.rs` (lot 1) et `assert-render.sh` (`catalog-operator-rbac` jamais lié au cluster) |
| Table des réponses | `forgejo_recorded.rs` : 200, 304, 401, 403, 403 de quota, 404 dépôt, 404 fichier, 429, 502, 302, 65 Kio |

Réponses de forge enregistrées : `crates/testkit/fixtures/forgejo/`,
écrites d'après la documentation de l'API Forgejo (`/api/v1/repos/{o}/{r}`,
`/raw/{chemin}?ref=`, `/branches/{b}`), servies par
`testkit::forgejo::RecordedForgejo`. Aucune forge réelle n'est appelée.
Le monde envtest des deux teams est `testkit::world::phase2`.

## Écarts avec la RFC

- **`serde-saphyr` au lieu de `serde_yaml_bw`** (§8) : déjà lié par
  `kube-client`, il borne alias, ancres, documents et profondeur par son
  budget ; pas de second analyseur YAML dans le graphe.
- **Pas de contrôleur `watch` ni de finalizer** : la passe périodique du
  lot 1 porte aussi les projets. Le finalizer de §6.2 sert la copie
  publique, qui arrive en phase 3.
- **`visibility: Public` sans effet** (comme le dit §16) ; aucune copie
  dans `catalog-public`.
- **Pas de facettes** dans `status` (sources de briques : phases 3 et 4).
- **Lecture immédiate d'une déclaration nouvelle**, une fois, puis à la
  cadence `poll` (la RFC dit « n'est lue qu'à sa cadence »).
- **Pas de pagination** de `/api/v1/components` : une page de 100 par
  namespace et un budget de 200 lectures, signalés par `truncated`
  (`shortcut:` à lever quand une team dépassera 100 projets).
- **Projets à voir d'abord** : la liste met les projets refusés en tête,
  comme la page Briques.
- **Messages en anglais** dans les conditions, raisons en codes (§11).
- **`status.team`** ajouté : la team du namespace, écrite même quand la
  déclaration est refusée (elle ne vient pas du dépôt).

## Au réveil

1. Créer sur `git.weebo.poc` les organisations et dépôts `weebo/platform`
   et `mobile/platform` (publics), y copier
   `2.argo/helm/catalog-teams/declarations/<team>/` de weebo-si.
2. Créer un jeton Forgejo `read:repository` et l'écrire dans Vault
   `mv/portal/forges/forgejo`, propriété `token`.
3. Pousser `owner: weebo` dans les quatre `catalog-info.yaml` (GitHub), et
   attendre le miroir de `batleforc-org/WeeboDevImage` (8 h) ou le forcer.
4. Onboarder `mobile-test` (Authentik) ; noter qu'avec O7, seul
   `weebo_moderator` se connecte par Dex.
5. Jouer les observations 2, 3, 5, 6, 7, 8 et 10 du §6.P.
