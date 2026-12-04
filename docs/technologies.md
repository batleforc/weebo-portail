# Les technologies (lot 6, RFC 0008 phase 2)

Ce que le lot 6 ajoute aux lots 0 à 5 : les technologies d'un projet, lues
dans son dépôt, leur fin de vie lue chez endoflife.date, et les deux
contrôles de l'onglet Code qui en sont tirés, `runtime-pinned` et
`runtime-eol`.

## Ce qui tourne

```mermaid
flowchart LR
    F["forges<br/>(arbre + 16 fichiers au plus,<br/>au commit de tête)"] --> O["catalog-operator"]
    E["endoflife.date<br/>(1 lecture par produit et par jour)"] --> O
    O -- "status.technologies,<br/>runtime-eol, runtime-pinned" --> C["Component (team-x)"]
    W["portal"] -- "jeton de l'utilisateur" --> C
```

- **`[features.technologies]`** dans la configuration de l'opérateur, éteint
  par défaut (chart : `operator.technologies.enabled`). `eol_url`
  (`https://` seulement), `eol_refresh` (24h), `eol_max_age` (7d),
  `eol_grace` (90d), `eol_kind` (`endoflife` ; RFC 0020 §6.3 : ou le kind
  d'un plugin activé qui en apporte un). Refusé au démarrage : `eol_url`
  hors `https://`, aucune forge, une durée illisible, un `eol_kind` que ni
  le cœur ni un plugin activé n'apporte.
- **Lecture** (RFC 0014 phase 3). Pour un projet confirmé, sur son
  **premier** emplacement, au **commit de tête** : l'arbre du dépôt
  (GitHub 1 appel ≤ 8 Mio, Forgejo ≤ 5 pages de 1 000, GitLab ≤ 20 pages
  de 100, page suivante reconstruite avec le seul `page_token`), puis les
  fichiers dont le **dernier segment** est l'un de six noms exacts
  (`TechFile`) : `mise.lock`, `mise.toml`, `.mise.toml`, `Containerfile`,
  `Dockerfile`, `package.json`.
  - **Profondeur** : la racine et jusqu'à **trois dossiers** en dessous.
  - **Dossiers exclus** : `node_modules`, `vendor`, `target`, `dist`,
    `build`, `examples`, `example`, `test`, `tests`, `testdata`,
    `fixtures`, `docs`, et tout dossier commençant par un point.
  - Fichiers ordinaires seulement (modes `100644`, `100755` : un lien
    symbolique est écarté), chemin accepté par `RepoPath`.
  - Les **16** plus proches de la racine, puis par ordre alphabétique ;
    au-delà, avertissement `TechFilesTruncated`.
  - Arbre trop grand : les six noms à la racine, avertissement
    `TreeTruncated`. Quota ou panne : rien ne change.

  64 Kio par fichier. Le résultat est gardé par `(dépôt, commit)` : relu
  seulement quand le commit de tête bouge. Une forge en échec garde les
  dernières technologies, les derniers contrôles et les derniers
  avertissements. Un fichier refusé (`4xx`) est dit illisible, les autres
  gardés.
- **Analyse** (`catalog_domain::technologies`) :
  - `mise.lock` : `[[tools.<nom>]]`, son `version` ;
  - `mise.toml` / `.mise.toml` : `[tools]`, chaîne, tableau (le premier),
    table avec `version` ; `core:` retiré, `pipx:x[extra]` lu `pipx:x` ;
  - `FROM` : l'image et son tag, pour une image de Docker Hub d'un langage
    connu seulement (`rust`, `node`, `python`, `golang`, `ruby`, `php`) ;
    alias d'étape, `scratch`, variables, `@@gabarit@@`, autres registres
    ignorés ; sans tag : `latest` ; épinglé par condensat : `digest` ;
  - `package.json` : `packageManager` (`pnpm@10.33.0+sha512.…` →
    `pnpm 10.33.0`) et `engines.node` ; une version exacte de node est
    jugée, un intervalle (`>=20`) listé « non jugé (intervalle) » ;
  - annotation `endoflife.date/products: rust@1.84` du descripteur, huit
    produits au plus, produits de la table seulement.
- **Fusion** : l'annotation d'abord, qui l'emporte pour son produit (les
  autres entrées de ce produit sont listées, non jugées) et n'est jamais
  coupée ; puis dossier par dossier, la racine d'abord : `mise.lock` à ses
  versions exactes, les outils du `mise.toml` **du même dossier** qu'il ne
  tient pas, les images, `package.json`. 64 entrées au plus, chacune avec
  sa source et, hors racine, son chemin (`ui/package.json`), que la fiche
  et les messages des contrôles affichent.
- **Fichier illisible ou trop gros** : ignoré, avertissement
  `FileUnreadable` (`Ready` reste vrai).
- **Fin de vie** : `GET {eol_url}/api/v1/products/{produit}` pour les
  produits rencontrés (`rust`, `nodejs`, `python`, `go`, `ruby`, `php`), une
  fois par `eol_refresh`, requête conditionnelle, 512 Kio au plus, réponse
  refusée si `schema_version` n'est pas `1.x`. Un échec garde le dernier
  relevé et réessaie après 5 min, puis 10, … jusqu'à `eol_refresh`. Au-delà
  de `eol_max_age`, plus de relevé : « inconnu ». En mémoire : relu après
  un redémarrage avant le premier `runtime-eol`.
- **Contrôles** (onglet Code, dans `Component.status.checks`) :

  | Contrôle | Valeur | Raison |
  | --- | --- | --- |
  | `runtime-pinned` | à surveiller | `Unpinned` : un outil `latest` absent de `mise.lock`, ou une image `latest` |
  | `runtime-pinned` | bon | `Pinned` |
  | `runtime-eol` | à faire | `EolPastGrace` : fin de vie depuis plus de `eol_grace` |
  | `runtime-eol` | à surveiller | `EolWithinGrace` (ou fin de vie sans date) |
  | `runtime-eol` | inconnu | `NoAnswer` (source muette) ou `UnknownVersion` (aucun cycle) |
  | `runtime-eol` | bon | `Maintained` |

  Sans technologie lue d'un fichier, pas de `runtime-pinned` ; sans
  technologie jugeable (produit connu, version qui commence par un
  chiffre), pas de `runtime-eol`. Chaque technologie jugée porte `support`
  (`Maintained`, `Eol`, `Unknown`) et `eolFrom`.
- **Portail.** `GET /api/v1/components/{ns}/{nom}` rend `technologies`
  (nom, version, source en nom de fichier, produit, `support`, `eolFrom`)
  et `eolShown`. Onglet Code : le tableau des technologies (« non épinglé »
  à côté d'un `latest`), « Technologies inconnues : … » sans rien, et les
  phrases des deux contrôles.
- **Licence des données d'endoflife.date** : le dépôt
  `endoflife-date/endoflife.date` est sous licence MIT (« Copyright 2020
  endoflife.date contributors », README « Licensed under the MIT
  License ») ; les descriptions de produits, que le portail n'utilise pas,
  sont en CC BY-SA 3.0. Aucune condition n'est écrite pour l'API, et la
  page de l'API n'a pas pu être lue cette nuit (DNS). Hypothèse fermée :
  **affichage éteint** (`[catalog] show_eol = false`, chart
  `portal.showEol: false`). L'opérateur calcule tout ; le portail retire
  `support`, `eolFrom` et `runtime-eol` de ses réponses (fiche et page « à
  faire »). Allumé, la fiche montre la colonne « Fin de vie » et crédite
  endoflife.date (lien, licence MIT).
- **Chart** : `operator.technologies` rend `[features.technologies]` et, si
  des forges sont configurées, une sortie FQDN de plus vers l'hôte de
  `eolUrl`, 443 seulement.

## Tests : menaces et « fini quand »

| Ligne | Test |
| --- | --- |
| §6.P.1 | `portal-http/tests/technologies.rs` (envtest, compte de l'opérateur, Forgejo et endoflife.date enregistrés) : les 13 outils du `mise.lock` de weebo-base à leur version exacte, une entrée par image du `Containerfile`, et la fiche du portail qui montre les mêmes ; `application` `technologies_follow_the_head_commit` ; `domain` `every_lock_tool_and_image_is_listed_once` ; `ProjectsPage.test.ts` |
| §6.P.2 | même test envtest (`FROM rust:latest` → `runtime-pinned` à surveiller) ; `domain` `runtime_pinned_watches_latest` |
| §6.P.4 | `application` `the_annotation_of_dev_cli_is_judged` (descripteur réel de dev-cli → rust 1.84, `runtime-eol` à faire) ; `domain` `the_annotation_is_judged_past_its_grace`, `the_real_descriptors_parse` |
| §6.P.12 | `application` `a_cut_source_turns_unknown_at_max_age_never_good` (aucune écriture avant `eol_max_age`, puis « inconnu », jamais bon) ; `technologies::tests::a_cut_source_keeps_its_last_answer_until_max_age` ; `domain` `no_answer_is_unknown_never_good` |
| T6 | `domain` `hostile_files_are_bounded_errors` (65 Kio, non UTF-8, TOML imbriqué 30 000 fois, 200 outils, version de 65 caractères, 100 `FROM`) ; cibles de fuzz `mise_toml`, `mise_lock`, `containerfile` |
| T8 | `domain` `a_lying_or_hostile_answer_is_refused` (invalide, géante, `2.0.0`, sans `isEol`, imbriquée) ; `adapters-outbound/tests/eol_recorded.rs` (schéma 2.x, 600 Kio, HTML, redirection, 503, 404, nom de produit hostile) ; cible de fuzz `eol` |
| T9 | `portal-http/tests/technologies.rs` : un membre de `mobile` reçoit `404` sur la fiche et sur la page « à faire » de `weebo`, et son propre client `403` |
| T13 | `domain` `technologies_are_bounded` ; CRD `maxItems: 64` |
| Config | `operator` `technologies_are_closed_at_start`, `the_chart_renders_a_config_that_parses` |
| Licence | `portal-http` `eol_data_is_left_out_unless_shown` ; envtest (`eolShown: false`, pas de `runtime-eol`) |

Réponses enregistrées : `crates/domain/tests/fixtures/eol-rust.json` et
`eol-nodejs.json`, écrites d'après la forme de l'API v1 que la RFC a lue
[R8] (aucun appel réel), servies par `testkit::eol::RecordedEol`. Les
fichiers mise sont ceux de weebo-base [R1].

Fuzz : `task fuzz TARGET=mise_toml|mise_lock|containerfile|eol`.

## Écarts avec la RFC

- **Pas de trait `CheckProvider` ni de `StatusWriter::for_tab`** (§5.1) :
  comme au lot 3, les contrôles sont des fonctions pures du domaine, appelées
  par la passe. Le trait vient avec le lot 7, quand un second objet
  (`CatalogBuild`) en a besoin.
- **Les fichiers sont lus au commit de tête**, gardés par commit : la RFC
  compte 5 lectures par passe (§10.3), ici 5 par commit nouveau.
- **Images jugées : Docker Hub et une table fermée de langages** ; une
  image d'un autre registre est ignorée, même si son nom finit par `rust`.
  `runtime-pinned` ne regarde que ces images (`FROM ubuntu:latest` ne
  compte pas).
- **L'annotation ne nomme que des produits de la table** : un nom choisi
  par un contributeur ne part jamais vers la source (RFC §9).
- **Fin de vie sans date** : « à surveiller », jamais « à faire ».
- **Métriques** `weebo_catalog_eol_up` et
  `weebo_catalog_eol_last_sync_seconds` depuis le 2026-12-03 ; pas encore
  de `catalog_file_errors_total` : les échecs de lecture vont dans les
  erreurs de la passe (journal).
- **Pas de battement** `endoflife` dans `catalog-index` : une source de fin
  de vie muette ne doit pas faire passer tout le catalogue pour périmé. La
  RFC n'en demande pas (§6.6 ne date que les forges) ; son âge se lit dans
  `weebo_catalog_eol_last_sync_seconds` (RFC §10.1).
- **`show_eol`** est une configuration du portail, que la RFC ne prévoit pas
  (« le portail n'a aucune configuration nouvelle ») : c'est le garde de la
  licence.

## Au réveil

1. Confirmer la licence des données de l'API d'endoflife.date (page
   `https://endoflife.date/docs/api/v1/`, injoignable cette nuit), puis
   `portal.showEol: true` dans `weebo-si/2.argo/helm/portal`.
2. `operator.technologies.enabled: true` dans les mêmes values, et vérifier
   que Cilium laisse sortir vers `endoflife.date:443`.
3. Observations §6.P.1, 2, 4 et 12 sur le cluster (pour la 12 : une règle
   réseau qui coupe `endoflife.date`, attendre `eol_max_age`).
