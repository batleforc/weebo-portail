# Implémentation de la RFC 0010 et travaux en cours — point de reprise

Écrit le 2026-11-29, avant un redémarrage. Une session qui reprend lit ce
fichier en entier, puis `docs/rfc/0010-self-service.md` (Accepted).

## État en une phrase

Branche `feat/rfc-0007-0009` (jamais poussée, commits jusqu'à `7bf6b7a`
signés) ; **tout ce qui suit est non commité** : refonte de l'accueil,
« du jour », correctif des CRD, RFC 0010, phases 1 et 2 de la RFC 0010. La
barrière complète est verte à la fin de la phase 2 (rejouée par
l'orchestrateur) : `task lint`, `task test`, `task audit`, `task chart:test`,
`task recu` sans diff ; `cargo clean` fait.

## Ce qui est fait, non commité

| Bloc | Contenu | Doc |
| --- | --- | --- |
| Correctif CRD | `crdgen` écrit des bornes entières (`minimum: 0`) ; trivy lit enfin toutes les CRD | — |
| Mode stub | `task ui:stub` sert l'UI sur des données factices typées (`ui/src/stub/`), serveur de dev seulement | — |
| Refonte de l'accueil (impeccable) | barre « Aller à… » (Ctrl K), bande « Du jour », file « Ce qui bloque », rail « Mes workspaces », meme du jour, icônes `DotIcon` ; `PRODUCT.md`, `DESIGN.md`, `.impeccable/` | `DESIGN.md` |
| « Du jour » (serveur) | `[features.daily]`, `GET /api/v1/daily`, images de meme servies en même origine, chart (ConfigMap) | `docs/du-jour.md` |
| RFC 0010 | `Accepted`, décisions 1 à 24 ; RFC 0007 Q26 amendée (renvoi) | `docs/rfc/0010-self-service.md` |
| RFC 0010 phase 1 | `SelfServiceOffer`, passe `offers`, routes `offers` et `render`, onglet Self-service, offre `Component`, lien Forgejo `_new`, contrôle `branch-protection` (éteint par défaut) | `docs/self-service.md` |
| RFC 0010 phase 2 | flux OAuth2 Forgejo (`portal-auth/src/forgejo.rs`), client d'écriture (`portal-http/src/forge.rs`), `POST /self-service/pull-requests`, `/auth/forgejo/callback`, cookie de flux, reprise | `docs/self-service.md` |

### Écarts avec la RFC 0010, à reporter au §18 quand elle sera « landed »

Phase 1 :
- `teamRepo.protected` est par team (`teams[].teamRepo`), pas par offre.
- `observedAt` = dernière modification ; la fraîcheur vient d'un battement
  `self-service` dans `catalog-index`.
- Appartenance = « peut lister les `Component` du namespace de la team »
  (règle du reste du portail), pas `get` du namespace.
- L'onglet apparaît dès que la feature est allumée, même sans offre.
- Offre avec `server_set` → `InvalidOffer` tant que la phase 3 n'existe pas.
- Pas de métriques Prometheus (le dépôt n'en a pas) : champs de journal.
- Pas de « N offres » au démarrage du portail.
- `format` du schéma va aussi dans `notChecked` ; `kind.plural` optionnel.
- **Raccourci** : l'onglet sonde au plus 64 namespaces de team à chaque
  chargement, sans cache (`shortcut:` dans le code).

Phase 2 :
- Le message « mauvais compte » nomme le login de la session, pas le compte
  Forgejo autorisé.
- Après une panne de Forgejo, le cookie de flux est gardé pour que
  « Réessayer » reprenne.
- « Commit écrit par ce flux » = auteur, message (avec le suffixe), contenu,
  tête de branche ; 502/503/504 = Forgejo en panne.
- Au-delà de 8 retours simultanés : « Forgejo ne répond pas » au lieu
  d'attendre.
- La CA de Forgejo réutilise `[auth] ca_file`.
- Alerte `invalid_client` non branchée ; métriques en champs de journal.
- L'API des offres renvoie en plus `forgeUrl`, `pullRequests.ready`, `login` ;
  `Viewer` gagne `sub`.
- Stub : noms `admin-`, `autre-`, `deja-`, `panne-` → refus ou panne ; sinon
  PR n°12.

### Non vérifié

- Rien contre le vrai Forgejo, le vrai cluster ni un vrai navigateur ; les
  réponses Forgejo sont des fixtures écrites d'après la v16.0.7.
- La revérification (team, offre) entre le clic et le retour : codée, non
  testée.
- Si un `ForgejoUser` bot `restricted` peut posséder l'application OAuth2.
- §6.P.3 (PR fusionnée appliquée par Argo CD) : demande le cluster.
- Contraste et lecteur d'écran réels.

## Fichiers écrits dans weebo-si (non commités, non appliqués)

Lots de la nuit (voir `docs/rapport-nuit.md`), plus :
- `2.argo/helm/catalog-teams/values.yaml` : étape « protéger `main` ».
- `2.argo/helm/portal/values.yaml` : blocs `selfService`, `checks`,
  `openPullRequests: false`, `oauthSecret`, ordre de rollback en commentaire.
- `2.argo/helm/portal/templates/forgejo-oauth.yaml` (nouveau) :
  `ForgejoOAuth2Application` `portal-forgejo-oauth` et `ForgejoUser` bot
  `portal-oauth-owner`, rendus seulement si `openPullRequests`.
- `2.argo/helm/forgejo/values.yaml` : règle de politique pour le namespace
  `portal`.
- `2.argo/helm/forgejo/templates/forgejo/app.yaml` : `[oauth2]`
  `ACCESS_TOKEN_EXPIRATION_TIME = 300`, `REFRESH_TOKEN_EXPIRATION_TIME = 1`,
  `INVALIDATE_REFRESH_TOKENS = true`.

**Risque avant de fusionner weebo-si** : le `[oauth2]` n'est pas conditionné
à la phase 2 ; il touche toute l'instance Forgejo (connexion de Che par
Forgejo comprise). Proposition : ne le fusionner qu'en allumant la phase 2,
après avoir vérifié que Che supporte des jetons de 5 min. L'Application
`portal` ne supprime pas : éteindre la feature ne supprime pas l'application
OAuth2, suppression à la main.

## Ce qui reste

1. **Commiter** (l'exploitant signe) : proposé en plusieurs commits.
2. **Phase 3** : weebo-operator-kit (motifs par dimension déclarée),
   weebo-forgejo (motifs `organizations`, règle de casse sur `spec.name` et
   `username`, `ownerRef` exigé, `check_admin_credentials` en noms exacts),
   chart `catalog-teams` de weebo-si (politique et `Deny` générés, quota,
   `ForgejoUser`), puis offre `forgejo-organization` et `NoForgejoUser`.
   **Touche deux autres dépôts : accord de l'exploitant à demander avant de
   lancer.**
3. Au réveil des RFC 0007-0009 : gestes listés dans `docs/rapport-nuit.md`.

## Messages de commit proposés

À passer avec `git commit -S --signoff -F <fichier>` ; l'exploitant choisit le
découpage (`git add -p` par bloc) :

```text
fix(crd): write integral schema bounds so trivy scans the CRDs, and add a stub UI mode

schemars wrote `minimum: 0.0` for unsigned integers; trivy's Kubernetes
parser rejected catalogbuild, component and workspaceusage and skipped
them. crdgen now writes integral bounds, and its drift test refuses a float
bound. `task ui:stub` serves the UI with typed stub answers
(ui/src/stub/data.ts), dev server only, never bundled.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

```text
feat(ui): rebuild the home around what blocks me, with a command bar and the daily band

The home page now opens on « Ce qui bloque »: one triaged queue of
workspaces, failing CI and project checks, à faire in crimson before à
surveiller in copper, one gesture per row. « Mes workspaces » moves to a
compact rail with the meme of the day. The header gains « Aller à… », a
Ctrl K combobox over every project, workspace and brick the viewer can
read. A « Du jour » band shows the admin's message and its author.

Backend: [features.daily] (message, its author, memes with required alt
text; no GIF), GET /api/v1/daily behind the session, each listed meme
served same-origin with a private one-day cache, and the chart values to
fill it from a ConfigMap. Glyph icons are replaced by DotIcon on the dot
grid. DESIGN.md records the extension of batlehub-design; PRODUCT.md
records the product context.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

```text
docs(rfc): add RFC 0010, self-service, and amend RFC 0007 Q26

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

```text
feat(self-service): offers, render and the Self-service tab (RFC 0010 phase 1)

SelfServiceOffer published by the operator's offers pass (AppProject, CRD
schema copy, namespace policies via weebo-kit-domain, team repo main
protection), render validated against the converted CRD schema with
jsonschema, origin guard and rate limit, the Self-service tab with the
team choice and the Forgejo new-file link, and the branch-protection check
behind its own flag. No write anywhere.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

```text
feat(self-service): open the pull request under the developer's Forgejo identity (RFC 0010 phase 2)

Forgejo OAuth2 flow in portal-auth (state, PKCE, session sub, admin and
login refusals), a per-flow encrypted cookie, the callback with its own
timeouts and limits, two writes (file on its own branch, then the pull
request) with a safe resume, and every outcome shown on the page. The
token is never stored, logged or returned.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```
