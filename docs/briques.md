# La page Briques (lot 1, RFC 0007 phase 1)

Ce que le lot 1 ajoute au socle : la CRD `Resource`, l'opérateur qui la
remplit depuis Argo CD, le chart qui borne ses droits, et le portail qui la
montre avec le jeton de l'utilisateur.

## Ce qui tourne

```mermaid
flowchart LR
    A["Applications Argo CD<br/>(argocd)"] -- "lit, compte de l'opérateur" --> O["catalog-operator"]
    O -- "Resource" --> P["catalog-public<br/>(label visibility: public)"]
    O -- "Resource" --> U["catalog-unclaimed<br/>(le reste, admins)"]
    O -- "battement" --> I["ConfigMap catalog-index"]
    B["navigateur"] -- "cookie __Host-portal" --> W["portal"]
    W -- "jeton de l'utilisateur" --> P
    W -- "jeton de l'utilisateur" --> I
```

- **Opérateur.** Toutes les `resync_seconds` (600 par défaut), une passe :
  chaque `Application` devient un `Resource` (même nom) dans `catalog-public`
  si elle porte exactement `catalog.weebo.io/visibility: public`, sinon dans
  `catalog-unclaimed`. Un `Resource` dont l'`Application` a disparu, ou a
  changé de côté, est supprimé (sélection par
  `app.kubernetes.io/managed-by=catalog-operator,catalog.weebo.io/source=argocd`).
  Puis il écrit l'index : la liste des namespaces `platform.weebo.io/team`
  et le battement de la source `argocd`. Une source en échec garde son
  ancien battement, même après un redémarrage (l'index est relu à la
  première passe).
- **Portail.** `/auth/login` → Dex (PKCE S256, `state`, `nonce`, scope
  `audience:server:client_id:weebo-kube`) → `/auth/callback` → cookie
  chiffré `__Host-portal` qui contient le jeton Dex et expire avec lui.
  Chaque requête revérifie le jeton (signature RS256, `iss`, `exp`, `aud`
  contient `weebo-kube`, `azp` vaut `portal`). `/api/v1/resources` lit
  `catalog-public` et `catalog-index` **avec ce jeton** ; un refus de
  l'apiserver devient un `404`. `stale` est vrai quand le plus vieux
  battement a plus de trois `resync` (ou qu'il n'y en a pas).
- **Page.** Briques à surveiller d'abord (tout ce qui n'est pas
  `Synced`/`Healthy`), les autres repliées ; bandeau « Catalogue périmé » ;
  panneaux pour non connecté, refus de Dex (`?login=denied`), échec de
  connexion, cluster injoignable, `404`. Design system batlehub-design
  (tokens vendus dans `ui/src/styles/tokens.css`, polices dans
  `ui/public/fonts`).

## Configuration

| Où | Clé | Défaut |
| --- | --- | --- |
| chart | `catalog.publicReadersGroup` | `labsso:weebo_user` |
| chart | `catalog.resyncSeconds` | `600` |
| chart | `operator.argocd.{namespace,url}` | `argocd`, `https://argo.weebo.poc` |
| chart | `operator.clusterSecrets` | `false` (`true` fait échouer le rendu) |
| chart | `portal.auth.{issuer,clientId,kubeAudience}` | `https://dex.weebo.poc`, `portal`, `weebo-kube` |
| chart | `portal.auth.{oidcSecret,sessionSecret}` | Secrets `portal-oidc` (clé `client_secret`) et `portal-session` (clé `key`, 64 octets au moins) |
| chart | `portal.auth.caConfigMap` / `caKey` | vide (racines système) / `ca.crt` |
| chart | `networkPolicy.traefik` | namespace `traefik`, port `8443` |

Les TOML de l'opérateur et du portail sont rendus par le chart
(`_helpers.tpl`) ; une clé inconnue fait refuser le démarrage.

## Droits (rendus par le chart)

| Objet | Pour | Droit |
| --- | --- | --- |
| `ClusterRole catalog-reader` + `RoleBinding` dans `catalog-public` | groupe `publicReadersGroup` | `get/list/watch` `components`, `resources` |
| `Role catalog-index-reader` + `RoleBinding` | même groupe | `get` sur `configmaps/catalog-index` |
| `ClusterRole catalog-operator` | opérateur | lire `applications.argoproj.io` et `namespaces` ; aucun `Secret` |
| `Role catalog-operator-writer` (les deux namespaces) | opérateur | écrire `resources` |
| `Role catalog-index-writer` | opérateur | `get/patch` sur `catalog-index` (le chart crée la ConfigMap : `create` n'est jamais donné) |
| `ValidatingAdmissionPolicy catalog-operator-grants` | compte de l'opérateur | refuse tout `Role` autre que lecture du catalogue (ou `get` de l'index), tout `RoleBinding` autre que vers `catalog-reader` ou un `Role catalog-share-*`, tout RBAC de cluster ; `failurePolicy: Fail` |
| `ValidatingAdmissionPolicy catalog-operator-grants-delete` | compte de l'opérateur | ne le laisse supprimer que les `Role` et `RoleBinding` qu'il a écrits (`app.kubernetes.io/managed-by=catalog-operator`) : ceux d'une team ne sont pas à lui ; `failurePolicy: Fail` |
| `Role catalog-operator-applications` (namespace d'Argo CD) | compte de l'opérateur | lit les `Application` là seulement, plus dans tout le cluster |
| compte `portal` | — | **aucun**, pas de jeton monté ; CA du cluster lue dans `kube-root-ca.crt` |

`CiliumNetworkPolicy` : le portail sort vers l'apiserver, kube-dns et
Traefik (pour Dex) seulement ; l'opérateur vers l'apiserver et kube-dns.

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| §6.P.1 | `portal-http/tests/session.rs` `without_a_session_the_api_answers_401` |
| §6.P.9, T4 | `testkit/tests/chart_rbac.rs` (le compte `portal`, usurpé, n'a que les revues de soi) ; `assert-render.sh` ; doctest `compile_fail` de `relay::KubeClient` (client interne inaccessible, lectures seules) |
| §6.P.11 | `assert-render.sh` : aucune sortie FQDN, CIDR, `world` pour le portail ; CNP de l'opérateur présente |
| §6.P.12, T3 | `portal-auth/tests/oidc.rs` (state, code rejoué, nonce, PKCE, `azp: che-cluster`, `aud`, `iss`, expiré, autre clé, `alg`) ; `session.rs` (jeton Che dans un cookie scellé ou en clair → `401`) |
| §6.P.13 | `portal-http/tests/relay.rs` (battement vieux de 31 min, index vide, retour) ; `catalog-api` (seuil 3 × resync) ; `application` (source en échec garde son battement) ; `App.test.ts` (bandeau) |
| T2 | `session.rs` : attributs du cookie, cookie modifié, jeton en clair, jeton expiré scellé → `401`, déconnexion |
| T9 | CRD (`link` `^https://`, refusé par l'apiserver dans `relay.rs`), `safe_link` (API et domaine), `vue/no-v-html`, `App.test.ts` |
| T15 | `relay.rs` : même requête, même portail, deux identités, deux réponses (200 / 404). L'audit lui-même : §6.P.7, sur le cluster |
| T16 | `portal-auth` doctests `compile_fail` (`Secret` sans `Debug`, `Display`, `Serialize`, `Clone`) ; `portal-http/tests/logs.rs` (ni jeton, ni cookie, ni code dans les logs après des refus) |
| V2 / T6 | `chart_rbac.rs` : RBAC ouvert en grand pour l'opérateur, la politique seule refuse `update components`, `secrets`, `cluster-admin` |

L'usurpation n'existe que dans `crates/testkit` : `chart.rs` rend et
applique le chart, `oidc.rs` est l'émetteur factice (clé RSA générée au
démarrage), les tests du portail fournissent un `ClientSource` déjà usurpé.

## Écarts avec la RFC

- **`openidconnect` n'est pas utilisé** (§8). Il tire `rsa`, sous
  RUSTSEC-2023-0071 sans correctif, ce que `cargo audit` refuse. Le flux
  est écrit sur `reqwest` et `jsonwebtoken` (backend `aws_lc_rs`, déjà lié
  par rustls) : environ 200 lignes dans `portal-auth`, toutes testées.
  Cela règle aussi le fait 4 de §15 : `aud` est vérifié à la main.
- **`trybuild` n'est pas utilisé** : les tests « ne compile pas » (T10,
  T16, T4) sont des doctests `compile_fail`, sans dépendance.
- **`public_readers_group` est une value du chart**, pas une clé du TOML
  de l'opérateur : en phase 1 seules les liaisons statiques du chart s'en
  servent.
- **Chart autonome**, sans `weebo-operator-lib` : la bibliothèque suppose
  un opérateur piloté par ses CR et une dépendance OCI. Le nom de la clé
  `clusterSecrets` est gardé pour la migration.
- **Élection de leader** (depuis le 2026-12-03) : le `Lease` `catalog-operator`
  du namespace du chart, par `weebo-kit-runtime::leader` ; rôle
  `catalog-operator-leader` (créer un `Lease`, lire et renouveler le sien
  seul), jauge `weebo_catalog_leader`. Toujours une réplique, stratégie
  `Recreate` : une seconde réplique attendrait sans écrire.
- **Une `Application` qui déploie un projet connu** reste un `Resource` :
  les projets arrivent au lot 2.
- **Métriques `catalog_*` et `portal_*`** (§10.1) : exposées depuis le
  2026-12-03 (`docs/metriques.md`), `catalog_source_up` et
  `catalog_forge_up` en une seule série ; reste
  `catalog_forge_requests_total`. Les logs du portail nomment le gabarit
  de route, jamais le chemin.
- **Pas de cache par session** (§6.3) et un client Kubernetes par requête
  (`shortcut:` dans `relay.rs`).
- **Thème** (depuis le 2026-12-03) : sélecteur Système / Clair / Sombre
  dans l'en-tête (`ThemeMenu.vue`), règle « Stored Preference » du système
  de design : la préférence est gardée dans le navigateur, jamais sa
  valeur résolue, et `public/theme.js` la pose sur `<html>` avant le
  premier affichage (un fichier et non un script en ligne : la CSP est
  `script-src 'self'`).
- **Client HeyApi** : les fichiers générés portent `// @ts-nocheck`
  (option `output.header`), car le runtime axios de HeyApi 0.99 ne compile
  pas sous `exactOptionalPropertyTypes`. Notre code garde l'option, et
  `ui/tsconfig.json` n'exclut plus `src/client` : les types générés
  (`Brick`, `BrickPage`, signatures du SDK) typent chaque appel.
- **Scalar** (`/scalar`) : bundle `@scalar/api-reference` 1.85.0 copié
  dans `dist/assets/scalar` par le build (4,7 Mo, servi compressé, chargé
  seulement sur `/scalar`).

## Au réveil

Les observations 1, 9, 11, 12 et 13 de §6.P sur le cluster, puis une
connexion à Che et un `kubectl` OIDC (le client Dex `portal` touche la
configuration de Dex). Les fichiers de weebo-si sont décrits dans
`docs/rapport-nuit.md`.
