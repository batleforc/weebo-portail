# Build et accès par onglet (lot 7, RFC 0008 phase 3, RFC 0009 blocs 2 et 3)

Ce que le lot 7 ajoute aux lots 0 à 6 : la CRD `CatalogBuild` (l'onglet
Build d'un projet ou d'une brique), les statuts du commit de tête lus sur
les trois forges, les contrôles `ci` et `lint`, `spec.tabs` et les droits
d'onglet, le Build des briques avec la confirmation du dépôt par son
descripteur, `catalog-platform`, la fiche d'une brique, deux permissions de
plus sur la GitHub App ; puis les blocs « À faire sur mes projets » et « CI
en échec » de l'accueil.

## Ce qui tourne

```mermaid
flowchart LR
    F["forges<br/>(statuts du commit de tête)"] -- "1 ou 2 GET par poll" --> O["catalog-operator"]
    O -- "ci, lint, statuts" --> B["CatalogBuild<br/>team-x/component.nom"]
    O -- "mirror, runtime-*, argocd" --> C["Component"]
    O -- "catalog-team-build-readers,<br/>catalog-tab-build-nom" --> R["RBAC de team-x"]
    O -- "copie component.ns.nom" --> P["catalog-public"]
    O -- "resource.app (brique globale)" --> G["catalog-platform"]
    W["portal"] -- "jeton de l'utilisateur" --> B
    W -- "jeton de l'utilisateur" --> C
```

- **`[features.build]`** (opérateur), éteint par défaut (chart
  `operator.build.enabled`). `lint_contexts` (défaut `lint`, `clippy`,
  `eslint`, `fmt`). `[catalog] platform_namespace` (`catalog-platform`) et
  `platform_app_projects` (vide : aucune brique globale n'a de Build).
  Refusé au démarrage : `build` sans forge, `lint_contexts` vide ou avec un
  mot vide.
- **Lecture** (`Forge::commit_statuses`) : sur le premier emplacement d'un
  projet confirmé, au commit de tête. Forgejo
  `GET …/commits/{sha}/status` ; GitHub `…/commits/{sha}/status` et
  `…/check-runs` ; GitLab `…/repository/commits/{sha}/statuses`. 1 Mio par
  réponse. Relu à chaque `poll` de la forge (un statut change sans que le
  commit bouge), depuis un cache entre deux. Un `403` hors quota est
  `ForgePermissionMissing` (condition du `CatalogBuild`, pas de statut) ;
  une forge muette garde le dernier `CatalogBuild`.
- **Analyse** (`catalog_domain::build`, pure, cible de fuzz
  `commit_statuses`) : un statut par nom, 64 au plus, nom texte de 128
  caractères sans caractère de contrôle, date de 64, lien gardé seulement
  en `https://` sur l'hôte de la forge (sans `user@`). États : succès,
  échec (`failure`, `error`, `failed`, `timed_out`), en attente (run non
  terminé, `pending`, `running`, `created`, `manual`…), le reste « autre »,
  jamais succès.
- **Contrôles**, écrits **dans le `CatalogBuild` seulement** (T1) par
  `StatusWriter::for_tab(Tab::Build)` :

  | Contrôle | Valeur | Raison |
  | --- | --- | --- |
  | `ci` (statuts hors lint) | à faire / à surveiller / bon | `Failing` / `Pending` / `Passing` |
  | `lint` (nom qui contient un mot de `lint_contexts`) | à faire / bon | `Failing` / `Passing` |

  Sans statut d'une sorte, pas de ligne. `status.failed`, `status.pending`
  donnent les colonnes `Failed` et `Pending` de `kubectl get catalogbuild`.
- **`CheckProvider` et `StatusWriter`** (§5.1) : `BuildChecks` est le
  premier fournisseur ; les contrôles des lots 3 et 6 passent aussi par
  `StatusWriter` (`Tab::Code`, `Tab::Deployment`), qui ne rend au
  `Component` que les contrôles de ses onglets.
- **`spec.tabs`** du `Component` : `build`, `operations`, rien d'autre
  (règle CEL sur une table à clés libres) ; `visibility: Public` refusé sur
  un projet `Team` (CEL) ; 16 teams par `sharedWith`. Droits
  (`tab_access`, pure) :
  - toujours : les membres de la team lisent ses `CatalogBuild`
    (`RoleBinding catalog-team-build-readers` → `catalog-build-reader`) ;
  - par team de `tabs.build.sharedWith` **qui lit le projet** (projet
    public, ou team de `spec.sharedWith`) : `Role catalog-tab-build-<nom>`
    (`get` sur `component.<nom>`) et son `RoleBinding` ;
  - une team qui ne lit pas le projet : rien, et l'avertissement
    `TabWiderThanProject` sur le `Component` ;
  - `tabs.build.visibility: Public` sur un projet public : une copie
    `catalog-public/component.<namespace>.<nom>`, balayée sinon.
  Seulement pour un projet confirmé (`Ready=True`) : T3.
- **Briques** (§4.2, V1, T14) : le dépôt de l'`Application` (premier
  `repoURL`) doit être sur une forge configurée et un propriétaire permis.
  Labellisée `catalog.weebo.io/owner: <team>` : lue pour cette team comme
  un projet (descripteur qui nomme la team) ; confirmée → `resource.<app>`
  dans le namespace de la team ; non confirmée → aucun appel de statut,
  aucun objet, `OwnerNotConfirmed` dans `Resource.status` (nouvelle
  sous-ressource). Globale : seulement si `spec.project` est dans
  `platform_app_projects`, objet dans `catalog-platform`.
- **Écritures** : un `CatalogBuild` n'est écrit que si son `status`
  change ; tout `CatalogBuild` de l'opérateur qui n'est plus voulu est
  balayé à chaque passe — feature éteinte : tous, et les droits de Build
  avec (§6.6, §6.P.15).
- **Portail** :
  - `GET /api/v1/components/{ns}/{nom}` rend `build` quand l'apiserver
    laisse lire `ns/component.<nom>` (ou la copie publique) ; refusé,
    absent : l'onglet n'est pas montré et ses contrôles ne comptent pas ;
  - `GET /api/v1/components/{ns}/{nom}/build` : l'onglet, ou `404` ;
  - `GET /api/v1/resources/{ns}/{nom}` : la fiche d'une brique, et son
    Build dans `team-<propriétaire>` ou `[catalog] platform_namespace` ;
  - `GET /api/v1/teams/{team}/todo` ajoute `ci` et `lint` des
    `CatalogBuild` que l'appelant peut lister ;
  - `GET /api/v1/me/dashboard` (tableau de bord allumé) : bloc 2, les
    contrôles à faire et à surveiller des projets des namespaces de team
    que l'appelant peut lister, et des projets publics dont un emplacement
    est le dépôt d'un de ses workspaces ; bloc 3, les statuts en échec de
    ses `CatalogBuild`, absent si aucun n'a pu être lu. 200 lectures au plus.
- **Pages** : onglet Build de la fiche (`/projets/<ns>/<nom>/build`,
  cadenas avec son texte « accès restreint »), fiche d'une brique
  (`/briques/<ns>/<nom>[/build]`, liée depuis la page Briques), blocs 2 et
  3 sous « Mes workspaces ».

## Droits (rendus par le chart)

| Objet | Changement |
| --- | --- |
| CRD `catalogbuilds.catalog.weebo.io` ; `Resource` gagne `status` | `task recu` |
| `ClusterRole catalog-build-reader` | `get/list/watch` `catalogbuilds` ; lié par le chart à `publicReadersGroup` dans `catalog-public` et à `platformOwnerGroup` dans `catalog-platform` |
| `ClusterRole catalog-operator` | + lire `catalogbuilds` partout (balayage, et ce qui lui permet de lier `catalog-build-reader`) |
| `ClusterRole catalog-operator-rbac` | + écrire `catalogbuilds` et leur `status` : seulement dans les namespaces de team qui le lient |
| `Role catalog-operator-writer` | aussi dans `catalog-platform` ; + `catalogbuilds`, `catalogbuilds/status`, `resources/status` |
| `catalog-operator-grants` | un `Role` peut aussi ne lire que `catalogbuilds` ; un `RoleBinding` peut viser `catalog-build-reader` ou un `Role catalog-tab-build-*` |
| GitHub App | le jeton d'installation demande `contents`, `metadata`, et, **seulement quand `[features.build]` est allumé**, `statuses` et `checks`, tous en `read` (GitHub refuse un jeton qui demande une permission que l'App n'a pas) |

Le portail n'a toujours aucun droit.

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| T1, §6.P.7 | `domain` `build_checks_never_reach_the_component` ; `application` `build_checks_live_in_the_catalog_build_only` ; `portal-http/tests/build.rs` (le `Component` et sa copie publique, lus par `kubectl`, sans nom de statut ni `ci`/`lint`) |
| T2, §6.P.5 | `domain` `a_tab_is_read_by_its_team_then_by_what_it_says_never_wider` (chaque branche de §5.2) ; `application` `build_rights_follow_the_tab_never_wider_than_the_project` (ajout, retrait) ; `build.rs` (mobile lit, C reçoit `403`) ; `chart_rbac.rs` (politique : rôle d'onglet en écriture ou mixte refusé, `catalog-tab-build-*` en lecture admis ; `catalog-platform` lu par `weebo_moderator` seul) |
| T3 | `application` `tabs_of_an_unconfirmed_project_give_nothing` |
| T7 | `domain` `a_hostile_name_is_text_and_a_foreign_link_is_dropped`, `answers_and_names_are_bounded` ; cible `commit_statuses` (60 s, 5 097 359 exécutions, aucun plantage) ; `portal-http` `a_build_tab_passes_text_and_https_links_only` ; `BuildTab.test.ts` |
| T10 | `statuses_recorded.rs` : aucune requête vers un log, un job, un run ou un artefact, sur les trois forges |
| T11 | `statuses_recorded.rs`, `github_recorded.rs` : `GET` seulement, et le jeton d'App ne demande que des lectures |
| T14, §6.P.14 | `domain` `which_brick_has_a_build` ; `application` `a_brick_has_a_build_only_once_its_repository_confirms` ; `build.rs` `a_brick_labelled_for_another_team_reads_no_ci` (envtest : aucun `CatalogBuild`, aucun `/commits/`, `OwnerNotConfirmed` sur la `Resource`) |
| §6.P.3 | `build.rs` (`failed: 1`, lien du portail vers le run sur `git.weebo.poc`) ; `statuses_recorded.rs` |
| §6.P.6 | `build.rs` : la fiche de C sans `build` ni `ci`, `/build` → `404` |
| §6.P.8 | `build.rs` : `Component` `Team` avec un onglet `Public`, ou clé `biuld`, → `422` |
| §6.P.11 | le lien n'est gardé que vers l'hôte de la forge (`forge_link`), qui applique ses droits : `statuses_recorded.rs`, domaine T7 |
| §6.P.13 | `build.rs` (mêmes `resourceVersion` du `Component` et du `CatalogBuild` après une seconde passe) ; `application` (une écriture pour deux passes) |
| §6.P.15 | `build.rs` (feature éteinte : aucun `CatalogBuild`, aucune liaison de Build) ; `application` `the_feature_off_sweeps_every_build_and_right` |
| RFC 0009 blocs 2 et 3, T1/T10 | `build.rs` : l'accueil de `max` montre le projet et le statut en échec ; ceux de `mobile` et de C n'en montrent rien ; `BuildTab.test.ts` ; `dashboard` `repository_urls_meet_on_host_owner_repo` |
| Config | `operator` `build_is_closed_at_start`, `the_chart_renders_a_config_that_parses` ; `assert-render.sh` (`catalog-build-reader`, 21 violations au self-test) |

Réponses enregistrées : `crates/testkit/fixtures/forgejo/statuses.json`,
`github/status.json`, `github/check-runs.json`, `gitlab/statuses.json`,
écrites d'après les documentations REST [R6][R7][R10]. Aucune forge réelle.

## Écarts avec la RFC

- **`CatalogOperations` non créé** : l'onglet Exploitation est la phase 5
  (lot 11) ; `catalog-operations-reader` et sa part de politique viennent
  avec lui. `Tab::Operations` existe déjà dans le domaine.
- **Statuts de Forgejo par `/status` seul** (le combiné, un statut par
  contexte) : la RFC cite aussi `/statuses`, qui n'apporte rien de plus.
- **`ci` ne compte pas les statuts de lint** ; un lint en attente n'est
  pas « à surveiller » (la table ne lui donne pas cette ligne).
- **Valeurs de GitLab** (§15, « À confirmer » 3) : hypothèse fermée
  ci-dessus, tout inconnu est « autre ».
- **Brique** : seul le premier `repoURL` compte ; le namespace de la team
  propriétaire est trouvé par son label `platform.weebo.io/team` (opérateur)
  et par la convention `team-<nom>` (portail). Une team sans namespace : pas
  de Build. L'avertissement `OwnerNotConfirmed` n'est écrit que si la
  `Resource` existe déjà (passe suivante sinon) et n'est pas effacé quand la
  feature est éteinte.
- **Bloc 3 absent** quand aucun `CatalogBuild` n'est lisible, faute de
  savoir côté portail si la source est allumée. Les projets partagés par nom
  n'entrent pas dans « mes projets » ; l'adresse du dépôt d'un workspace
  s'affiche en texte dans le bloc 1 depuis le 2026-12-03.
- **`[catalog] platform_namespace` côté portail** : la RFC ne donne au
  portail aucune configuration nouvelle, mais il doit savoir où lire le
  Build d'une brique globale.
- **Sans contrôleur** : un statut nouveau attend le `poll` de la forge
  (15 min) et la passe (`resync`).

## Au réveil

1. Ajouter à la GitHub App « Commit statuses » et « Checks » en lecture
   (§15, « À confirmer » 2), puis l'accepter sur l'installation.
2. weebo-si : créer `catalog-platform` (fichiers écrits, non appliqués),
   confirmer quels `AppProject` sont réservés aux admins [R13], puis
   `operator.build.enabled: true`.
3. Observations §6.P 3, 5 à 8, 11, 13 à 15 de la RFC 0008 sur le cluster
   (une team C, un commit qui casse la CI, une `Application` labellisée pour
   `mobile` sur un dépôt de `weebo`, `features.build` éteint puis relancé).
