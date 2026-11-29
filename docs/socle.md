# Le socle (lot 0, RFC 0007 phase 0)

Ce que le dépôt contient avant la première fonctionnalité, et les commandes
qui le gardent vert. Rien ne tourne encore : les deux binaires sont vides.

## Organisation

| Chemin | Rôle |
| --- | --- |
| `crates/catalog-api` | types des CRD `catalog.weebo.io`, partagés (vide) |
| `crates/domain`, `application`, `adapters-inbound`, `adapters-outbound` | hexagone de l'opérateur (vides). Paquets nommés `catalog-domain`, etc. : `cargo audit` compare les crates locales par leur nom, et `domain` existe sur crates.io avec un avis de sécurité |
| `crates/operator` | binaire `catalog-operator` (vide) |
| `crates/crdgen` | écrit les CRD dans `deploy/crd/` (aucune avant le lot 1) |
| `crates/portal-auth` | connexion Dex et session du portail (vide) |
| `crates/portal-http` | binaire `portal` ; `portal dump-spec` écrit la spec OpenAPI (utoipa) |
| `crates/testkit` | envtest et clients usurpés, **pour les tests seulement** |
| `ui/` | Vue 3, TypeScript strict, Vite, pnpm ; client HeyApi (axios) généré dans `ui/src/client/` (ignoré par git) |
| `deploy/charts/weebo-portail` | chart : les deux comptes de service et Deployments, aucun droit |
| `deploy/crd` | CRD générées (vide) |
| `Containerfile` | deux images, `--target portal` et `--target operator` |

## Commandes

| Tâche | Fait |
| --- | --- |
| `task lint` | shellcheck, `cargo fmt --check`, clippy `-D warnings`, gardes RFC 0007 (`rust:guard`), vue-tsc et eslint, hadolint, actionlint |
| `task test` | `cargo test --workspace` (envtest compris) puis vitest |
| `task chart:test` | `helm lint --strict`, `helm template`, kubeconform, assertions sur le rendu et leur auto-test |
| `task audit` | `cargo audit`, `cargo deny`, `pnpm audit --audit-level high`, Trivy sur l'image (`IMAGE=…`, sinon sauté bruyamment) et `trivy fs` |
| `task recu` | spec OpenAPI (`ui/openapi.json`), client HeyApi, CRD |
| `task image:build TARGET=portal\|operator` | construit une image (podman par défaut, `ENGINE=docker` en CI) |

## Ce que les gardes tiennent

- **Le portail n'a pas de client à lui** (RFC 0007 §5.1). `crates/portal-auth/clippy.toml`
  et `crates/portal-http/clippy.toml` interdisent `kube::Client::try_default`,
  et `disallowed_methods = "deny"` dans `Cargo.toml` en fait une erreur. Vérifié
  à la main au lot 0 : un appel ajouté dans `portal-auth` échoue à
  `task lint` (« use of a disallowed method »). Clippy ignore un chemin qu'il
  ne résout pas : la règle mord dès que la crate dépend de `kube`, c'est-à-dire
  dès qu'elle pourrait appeler ce constructeur. `rust:guard` vérifie que la
  règle reste en place.
- **L'usurpation n'existe que dans `crates/testkit`**, et `testkit` n'est
  qu'une dépendance de test : `rust:guard` échoue si une crate en dépend hors
  `[dev-dependencies]`, ou si le mot apparaît ailleurs dans `crates/`.
- **Le chart ne donne aucun droit au portail** : `tests/assert-render.sh`
  refuse tout `Role`/`ClusterRole` qui porte `secrets`, le verbe
  `impersonate` ou `*`, toute liaison qui nomme le compte `portal`, et tout
  montage de jeton pour le portail. `--self-test` prouve que chaque
  vérification peut échouer (la fixture n'est pas commitée : Trivy la
  refuserait, à juste titre).

## envtest

Le kit (`weebo-kit-testkit`, étiquette `v0.33.0`) démarre un vrai
`kube-apiserver` et `etcd`. Il les prend dans `KUBEBUILDER_ASSETS` s'il y
trouve les deux binaires, sans rien télécharger. `task test:envtest-assets`
lie ceux de mise (`etcd` 3.7.4, `kube-apiserver` 1.37.3) dans
`target/envtest-assets`, que le Taskfile exporte. La crate `envtest` génère
des liaisons Go à la compilation : Go (mise) et `libclang.so` (Fedora :
`clang-libs`, `LIBCLANG_PATH=/usr/lib64` par défaut) sont nécessaires.

`EnvTestCluster::client_as_user(user, groups)` construit un client depuis
`EnvTestCluster::kubeconfig()` du kit, avec `Impersonate-User` et
`Impersonate-Group` : il remplace les jetons OIDC par utilisateur, qu'envtest
ne sait pas émettre. Le test `crates/testkit/tests/socle.rs` prouve le
socle : l'admin liste les `ConfigMap`, un utilisateur usurpé sans droit
reçoit `403 Forbidden`.

## Dépendances

Versions choisies : RFC 0007 §8. Une crate entre dans
`[workspace.dependencies]` avec son premier usage (cargo signale les
entrées inutilisées). Dans `ui/`, `js-yaml` est forcé en 4.3.2
(`ui/pnpm-workspace.yaml`) : `@hey-api/json-schema-ref-parser` 1.4.4, la
dernière, épingle 4.2.0, touché par trois avis *high*.

## Reste ouvert après le lot 0

- `ui/tsconfig.json` exclut `src/client` : le code généré par HeyApi 0.99
  ne compile pas avec `exactOptionalPropertyTypes`. Le lot 1, qui importera
  le client, devra trancher (option du générateur, ou contrôle relâché pour
  ce dossier seul).
- Pas encore de route, donc ni Scalar, ni Spectral, ni test de contrat des
  corps de réponse : ils arrivent avec la première route (lot 1).
- Le chart n'utilise pas encore `weebo-operator-lib` : il arrive avec les
  droits de l'opérateur (lot 1).
- Pas de cible de fuzz : aucun analyseur avant le lot 2 (descripteur).
