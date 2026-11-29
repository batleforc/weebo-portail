# Implémentation de la RFC 0010 et travaux en cours — point de reprise

Écrit le 2026-11-29, avant un redémarrage. Une session qui reprend lit ce
fichier en entier, puis `docs/rfc/0010-self-service.md` (Accepted).

## État en une phrase

Tout est commité, signé et poussé le 2026-11-29, **sur des branches, rien
n'est fusionné ni déployé** :

| Dépôt | Branche | Commit |
| --- | --- | --- |
| weebo-portail | `feat/rfc-0007-0009` | phases 1-2 : `056650e`, `7b8d8a6`, `a3ae416`, `c457f99` ; phase 3 : le commit qui porte ce fichier |
| weebo-operator-kit | `feat/allow-list-patterns` | `ac8f4bc` (`Rule::patterned`, `pattern_matches`) |
| weebo-forgejo | `feat/organization-patterns` | `8a52ae2` (motifs `organizations`, noms sans casse, `ownerRef` exigé) |
| weebo-si | `feat/portal-catalog` | `e61cbc50` (tous les lots de la nuit, phases 1 à 3) |

weebo-forgejo vise le kit par `rev = "ac8f4bc…"` (le commit de la branche du
kit) : à remettre en `tag` quand le kit sera tagué.

## Ordre de livraison

1. weebo-operator-kit : fusionner, `cog bump` (changement cassant pour qui
   écrit un `Rule { … }` littéral : champ `patterned` à ajouter), tag.
2. weebo-forgejo : remplacer `rev` par le nouveau `tag` des sept
   `weebo-kit-*`, `cargo update`, `task test:all`, fusionner, release, image
   déployée.
3. weebo-si : fusionner `feat/portal-catalog` dans `develop` **déploie**
   (Argo CD suit la branche) : faire d'abord les gestes de
   `docs/rapport-nuit.md`, et vérifier le `[oauth2]` de Forgejo contre Che
   (voir plus bas). Puis `forgejoOrganizations.enabled: true`,
   `teams.<team>.members`, et l'offre dans `2.argo/helm/portal/values.yaml`.
4. weebo-portail : l'offre reste fermée `NotInAppProject` tant que 3 n'est
   pas posé. Le portail reste sur le kit `v0.33.0` : il évalue sans
   référence de nom, les motifs ne le concernent pas.

Les autres opérateurs (authentik, batlehub, angos, openbao, stalwart)
devront ajouter `patterned: BTreeSet::new()` à leurs `Rule` en montant le kit.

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
- `2.argo/helm/forgejo/templates/forgejo/app.yaml` : `[oauth2]`
  `ACCESS_TOKEN_EXPIRATION_TIME = 300`, `REFRESH_TOKEN_EXPIRATION_TIME = 1`,
  `INVALIDATE_REFRESH_TOKENS = true`.

**Risque avant de fusionner weebo-si** : le `[oauth2]` n'est pas conditionné
à la phase 2 ; il touche toute l'instance Forgejo (connexion de Che par
Forgejo comprise). Proposition : ne le fusionner qu'en allumant la phase 2,
après avoir vérifié que Che supporte des jetons de 5 min. L'Application
`portal` ne supprime pas : éteindre la feature ne supprime pas l'application
OAuth2, suppression à la main.

Phase 3 : voir le tableau plus haut.

## Ce qui reste

1. Fusionner et livrer dans l'ordre ci-dessus.
2. Amender la RFC 0010 (décision 20, §6.3, §6.P.11) puis la passer
   « Implemented » avec son §18.
3. Au réveil des RFC 0007-0009 : gestes listés dans `docs/rapport-nuit.md`.
