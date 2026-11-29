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

## Gestes du réveil

1. `task image:build TARGET=portal` et `TARGET=operator`, puis
   `task audit:image IMAGE=…` sur chacune.
2. Les sept sondes « à confirmer » de la RFC 0007 §15 : versions et avis du
   §8 ; `expiry.idTokens` de Dex et renouvellement de Che ; phrases de
   `SelfSubjectRulesReview` [R19] et état du cluster face à [R22] ; `aud`
   `weebo-kube` et scope `audience:server:client_id:portal` ; groupe
   autorisé par Dex (app `che` en `enabled: false`) ; validation stricte des
   champs par Argo CD ; `ValidatingAdmissionPolicy` servie en `v1`.
