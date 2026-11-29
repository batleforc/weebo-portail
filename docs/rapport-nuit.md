# Rapport de nuit — RFC 0007, 0008, 0009

Branche `feat/rfc-0007-0009`, jamais poussée. Suivi du protocole de
`docs/plan-implementation.md`.

## Démarrage (2026-11-29, 02:03)

- Disque : 124 Gio libres sur `/var/mnt/data`.
- Test de la clé `25D243AB4B6AC9E7` : **échec** (« Pas de pinentry »). Les
  commits sont faits avec `--no-gpg-sign --signoff`. Au réveil :
  `git rebase --signoff -S main`.
- Hooks git non installés (`cog install-hook` jamais lancé) : `cog verify`
  et `gitleaks` sont lancés à la main avant chaque commit.
- Écart : les commits portent `Co-Authored-By: Claude Opus 5.5` (le modèle
  qui tourne cette nuit) et non `Claude Fable 5.2` écrit dans le plan.
- `2a229cb` docs(rfc) : les trois RFC et le plan.
- 02:25 : la clé répond désormais ; les deux premiers commits ont été
  re-signés par `git rebase --signoff -S main` (branche jamais poussée).

## Lots

| Lot | État | Commit | `du -sh target` |
| --- | --- | --- | --- |
| 0 — Socle | vert | `b082b37` | 1,6 Gio |
| 1 — Briques | vert, **non signé** (clé sortie du cache) | `8f56b4b` | 7,1 Gio |

### Lot 0 — Socle

- Barrière rejouée : `lint`, `test` (envtest : usurpé → 403), `chart:test`,
  `recu` sans diff verts ; `audit` rouge une fois (réseau vers GitHub), vert
  au second essai. `pnpm audit` : 2 avis *moderate*, sous le seuil high.
- Écarts : crates hexagone nommées `catalog-domain`… (le nom `domain` porte
  un avis RUSTSEC sur crates.io) ; dépendances du §8 fixées dans la RFC mais
  ajoutées au `Cargo.toml` à leur premier usage ; `js-yaml` forcé en 4.3.2
  dans `ui/` (dépendance de HeyApi touchée par 3 avis high) ;
  `ui/tsconfig.json` exclut `src/client` (HeyApi 0.99 et
  `exactOptionalPropertyTypes`) — à trancher au lot 1 ; chart autonome sans
  `weebo-operator-lib`.
- Image non construite (DNS de Docker Hub en échec dans podman).
- Détail : `docs/socle.md`.

### Lot 1 — Briques

- Barrière rejouée : tout vert du premier coup (30 suites Rust dont 5
  envtest, 11 vitest ; chart : 25 objets, 15/15 violations du self-test).
  Aucune mention d'usurpation hors `testkit`.
- Écarts : **pas d'`openidconnect`** (tire `rsa`, RUSTSEC-2023-0071 sans
  correctif) → flux OIDC écrit à la main sur `reqwest` + `jsonwebtoken`,
  `aud`/`azp` vérifiés (règle le fait 4 du §15) ; pas de `trybuild`
  (`compile_fail` doctests) ; client HeyApi en `// @ts-nocheck`, plus exclu
  du tsconfig ; `public_readers_group` est une valeur du chart.
- Reporté : élection de leader (1 réplique), métriques `catalog_*` /
  `portal_*`, cache par session et pool de clients (`shortcut:` dans
  `relay.rs`), sélecteur de thème, Spectral.
- weebo-si (non commité) : client Dex `portal` + `trustedPeers`,
  `2.argo/helm/portal/`, `2.argo/app/templates/portal.yaml`, `AppProject`
  `portal`, label public sur auth/che/forgejo/angos/batlehub/mail/monitoring,
  `2.terra/vault/terra-map/portal.tf`, namespace `portal` dans `auth-read`,
  docs authflow/netflow régénérées, `graphify-out/` réécrit.
- Détail : `docs/briques.md`.

## Gestes du réveil

1. `task image:build TARGET=portal` et `TARGET=operator`, puis
   `task audit:image IMAGE=…` sur chacune.
2. Les sept sondes « à confirmer » de la RFC 0007 §15 : versions et avis du
   §8 ; `expiry.idTokens` de Dex et renouvellement de Che ; phrases de
   `SelfSubjectRulesReview` [R19] et état du cluster face à [R22] ; `aud`
   `weebo-kube` et scope `audience:server:client_id:portal` ; groupe
   autorisé par Dex (app `che` en `enabled: false`) ; validation stricte des
   champs par Argo CD ; `ValidatingAdmissionPolicy` servie en `v1`.
3. weebo-si, lot 1 : `terraform apply` sur `2.terra/vault` **avant** la
   synchro de Dex (sinon Dex, réplique unique, ne redémarre pas et Che et
   `kubectl` perdent la connexion) ; publier le chart `weebo-portail`
   (`oci://ghcr.io/batleforc/charts`) ; observations 1, 9, 11, 12, 13 du
   §6.P ; connexion Che et `kubectl` OIDC.
4. Signer les commits non signés : `git rebase --signoff -S main`.
