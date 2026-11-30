# Implémentation de la RFC 0010 et travaux en cours — point de reprise

Écrit le 2026-11-29, avant un redémarrage. Une session qui reprend lit ce
fichier en entier, puis `docs/rfc/0010-self-service.md` (Accepted).

## État en une phrase

Le 2026-11-29 : weebo-portail est **public**, tout est dans `main`, et la
**v0.1.0** est publiée (signatures vérifiées). Rien n'est
déployé sur le SI.

| Dépôt | État |
| --- | --- |
| weebo-portail | `main`, tag `v0.1.0` : images `ghcr.io/batleforc/weebo-portail` et `-operator`, chart `oci://ghcr.io/batleforc/charts/weebo-portail`, tous lisibles sans authentification |
| weebo-operator-kit | `main`, tag `v0.34.0` (`Rule::patterned`, `pattern_matches`) |
| weebo-forgejo | `main`, tag `v0.12.1` publié (`v0.12.0` : image `-static` seule) |
| weebo-authentik, weebo-batlehub, weebo-angos, weebo-openbao, weebo-stalwart, weebo-si-hardening | `main`, kit `v0.34.0` |
| weebo-si | `develop` = `67af4a3a` depuis le 2026-11-29 : déploiement parti, fonctions éteintes, synchro non observée |

Publier une version : `docs/release.md`.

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

Phase 3 (détail dans `docs/self-service.md`, « Écarts avec la RFC ») :
- **Décision 20 renversée par l'exploitant (2026-11-29)** : pas de règle CEL
  de casse sur `spec.name` / `spec.username` (elle cassait l'adoption de
  `Alice_X` par l'importer) ; comparaison sans casse dans weebo-forgejo.
  §6.3, §6.P.11 et la décision 20 de la RFC sont à amender.
- `NoForgejoUser` est un refus au rendu, pas une raison dans la liste.
- `members` de `catalog-teams` : table `login: utilisateur Kubernetes`.
- Pas de test de dérive pour la copie du CRD `ForgejoOrganization`.

### Non vérifié

- Phases 1 et 2 : rien contre le vrai Forgejo, le vrai cluster ni un vrai
  navigateur ; la revérification entre le clic et le retour n'est pas testée.
- Phase 3 : rien sur le cluster ; le sujet `User` du RoleBinding
  (`labsso:<e-mail>`) vient des tests du portail, pas du cluster ; qu'un
  `ForgejoUser` observé dans deux namespaces pour le même compte soit accepté
  par weebo-forgejo ; `task test:all` de weebo-forgejo (e2e kind, live) ; les
  autres opérateurs contre le nouveau kit.

## Fichiers écrits dans weebo-si (commités sur `feat/portal-catalog`, non appliqués)

Lots de la nuit (voir `docs/rapport-nuit.md`), plus :
- `2.argo/helm/catalog-teams/values.yaml` : étape « protéger `main` ».
- `2.argo/helm/portal/values.yaml` : blocs `selfService`, `checks`,
  `openPullRequests: false`, `oauthSecret`, ordre de rollback en commentaire.
- `2.argo/helm/portal/templates/forgejo-oauth.yaml` (nouveau) :
  `ForgejoOAuth2Application` `portal-forgejo-oauth` et `ForgejoUser` bot
  `portal-oauth-owner`, rendus seulement si `openPullRequests`.
- `2.argo/helm/forgejo/values.yaml` : règle de politique pour le namespace
  `portal`.
- `2.argo/helm/portal/templates/forge-reader.yaml` : le jeton de lecture
  du catalogue par CRD (`ForgejoUser` bot `portal-catalog-reader`,
  `ForgejoAccessToken` `read:repository`, écrit dans Vault
  `mv/portal/forges/forgejo`) ; plus rien à déposer à la main.

**Décision de l'exploitant (2026-11-29, RFC 0010 décision 26)** : la durée
de vie des jetons n'est jamais raccourcie ; le bloc `[oauth2]` de Forgejo
est retiré de weebo-si (`67af4a3a`). L'Application `portal` ne supprime
pas : éteindre la phase 2 ne supprime pas l'application OAuth2, suppression
à la main.

Phase 3 : voir le tableau plus haut.

## Premier déploiement (2026-11-29, soir)

weebo-si `develop` déploie le portail **`0.1.1`** ; les deux pods tournent,
l'opérateur fait ses passes sans erreur, `team-weebo` et `team-mobile` sont
synchronisées. Quatre défauts trouvés et corrigés en déployant :

1. `templates/secrets.yaml` du wrapper weebo-si n'était pas commité (règle
   `secrets.yaml` du `.gitignore`) : renommé `external-secrets.yaml`.
2. weebo-portail `0.1.0` liait deux fournisseurs rustls (`ring` par kube,
   `aws-lc-rs` par reqwest) et paniquait au premier client TLS : `0.1.1`
   en installe un au démarrage des deux binaires, avec un test.
3. Argo CD ne faisait pas confiance à `git.weebo.poc` : `inject-certs` sur
   le repo-server (`1.pulu-conf`, appliqué par `task puluconf:up`).
4. Cette injection remplace `/etc/ssl/certs` par le bundle seul et cassait
   `git` pour tous les dépôts : `GIT_SSL_CAINFO` sur le repo-server.

Faits par CRD dans weebo-si : jeton de lecture du catalogue, organisations,
teams et dépôts `<team>/platform` (`main` protégé). Décision 26 : la durée
des jetons n'est jamais raccourcie.

Lots allumés : 4 et 8 (« Mes workspaces », `workspaceUsage`, `0f13f7e4` ;
deux `WorkspaceUsage` écrits) et le self-service phase 1 avec l'offre
`component` (`8b31a367`). Observé sur le cluster : l'offre est `Ready`,
ouverte pour `weebo` et `mobile`, `teamRepo.protected: true` pour les deux
(donc le jeton de lecture par CRD et la protection de `main` par CRD
fonctionnent). Pas encore observé : le portail dans un navigateur.

Les dépôts `<team>/platform` sont **privés** par défaut (demande de
l'exploitant, `dbdab534`) : Argo CD les lit avec son propre bot
(`argocd-declarations`, jeton par CRD, identifiants `repo-creds` dans
`argocd`), le portail avec `portal-catalog-reader`, tous deux dans une team
`platform-readers` par organisation. Observé : accès anonyme refusé,
`team-weebo` resynchronisée après un rafraîchissement forcé, offre toujours
ouverte et `main` vu protégé à la passe suivante. Les déclarations sont des
fichiers YAML bruts à la racine du dépôt (pas de chart).
Le kubeconfig admin `weebo-si/0.config/kubeconfig.yaml` sert aux lectures.

Déjà là avant ce soir, sans lien : `che-user-batleforc-test` dégradée
(depuis le 2026-11-05), `eclipse-che-operator` `OutOfSync` (depuis le 18).

## RFC 0011 et suite du déploiement (2026-11-30)

- **weebo-portail `v0.3.0`** déployé (`v0.2.0` : page « Mon compte »,
  `#/me`). L'exploitant a corrigé lui-même les groupes hérités côté
  apiserver (weebo-si `c344ff90`).
- **RFC 0011 acceptée et livrée** (`docs/rfc/0011-creer-un-depot.md`) :
  champ `bool`, organisation bornée par `{team}` / `{team}-*`, offre
  « Créer un dépôt » ; dans weebo-si, `3.git-template/<nom>/` poussé vers
  `weebo-templates/<nom>` par le CronJob `template-sync`, politique par team
  (`forgejoRepositories`). Observé sur le cluster : modèle poussé, offre
  `Ready` et ouverte pour `weebo` et `mobile`, politique en place. Pas
  encore observé : une vraie création de dépôt (§6.P de la RFC 0011), et
  son §18 reste à écrire.
- **Délais** : passe de l'opérateur à 1 minute (`resyncSeconds: 60`), et un
  `ForgejoWebhook` par dépôt `platform` vers `argo.weebo.poc/api/webhook`
  (weebo-si `58390d48`), non encore vu fonctionner.
- **Logs de l'opérateur vides dans l'afficheur d'Argo CD** : ils existent
  (`kubectl logs`), le serveur Argo CD les renvoie ; cause côté afficheur non
  trouvée (hypothèse : fenêtre de temps, l'opérateur écrit peu).

## Ce qui reste

État au 2026-11-29 au soir : tout est publié (weebo-portail `v0.1.0`,
weebo-operator-kit `v0.34.0`, weebo-forgejo `v0.12.1` : images, chart,
release GitHub). La RFC 0010 est « Implemented » avec son §18 et la
décision 25 (`8d18bbf`). weebo-si `feat/portal-catalog` (`67af4a3a`) pointe
sur le chart weebo-forgejo `0.12.1`.

1. **Avant le 2026-12-05**, weebo-forgejo : deux exceptions datées expirent
   et `task audit` échoue de lui-même après. RUSTSEC-2026-0620 dans
   `deny.toml` (revoir `cargo info ssh-key`) et `pam-libs` CVE-2026-137898
   dans `.grype.yaml` (revoir le dernier digest de `hi/core-runtime`).
2. Geste qui reste à la main : les premières déclarations (fichiers de
   `catalog-teams/declarations/<team>/`, par pull request). L'organisation,
   la team, le dépôt `<team>/platform` et la protection de `main` sont
   déclarés par CRD (`2.argo/helm/forgejo`, `operator.declarationTeams`) ;
   les membres viennent de `groupTeamMap` (groupe `batleforc`, seul membre
   pour l'instant ; des groupes par team viendront du CRD Authentik) ;
   `declarationApprovals: 0` tant qu'une team n'a qu'un membre.
   Idée ouverte : un dépôt modèle (`isTemplate` / `fromTemplate`) pour
   amorcer les dépôts de team et les projets.
3. Non vérifié sur le cluster (validé seulement contre les schémas des CRD
   `v0.12.1`) : le bot `portal-catalog-reader` et son jeton, la lecture de
   `FORGEJO_TOKEN` par l'ExternalSecret, la création des dépôts de team ; si
   `weebo` ou `mobile` existe déjà dans Forgejo, voir si l'opérateur
   l'adopte. 
4. **Fusionné dans `develop` le 2026-11-29** (`67af4a3a`, avance rapide,
   accord de l'exploitant) : le déploiement est parti, tout éteint. La
   synchro d'Argo CD n'a pas été observée (pas de contexte kubectl dans la
   session). Reste à allumer lot par lot
   (`docs/rapport-nuit.md`), jusqu'au self-service phases 1, 2, 3
   (`forgejoOrganizations.enabled`, `teams.<team>.members`, l'offre).
5. Au déploiement : faire les observations du §6.P de la RFC 0010 et
   reporter tout écart dans son §18.
6. Dette : hooks git du portail à réinstaller (`cog install-hook -a -o`),
   images `linux/amd64` seulement, PR Dependabot `mise-action` en échec,
   test de la revérification entre le clic et le retour de Forgejo.
