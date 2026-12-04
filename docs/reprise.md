# Où on en est (reprise du 2026-12-03)

Cette page est le relais entre deux sessions de travail : tout ce qu'une
nouvelle session doit savoir et qui ne se lit ni dans le code ni dans
l'historique git. À lire en premier ; à mettre à jour ou supprimer quand
son contenu est périmé.

## État des dépôts au moment de l'écriture

| Dépôt | Branche | État |
| --- | --- | --- |
| weebo-portail | `main` | v0.7.0 taguée (`0427d71`), release GitHub encore en **brouillon** (v0.6.0 est « Latest ») ; PR #2 (RFC 0018 et 0019) **fusionnée**, CI verte (`b8b7fd5`) |
| weebo-portail | PR #1 (dependabot, mise-action 5.3.0) | ouverte, non regardée |
| weebo-portail | `feat/rfc-0017-phase-0` (ici) | phases 0 à 4 de la RFC 0017, leurs docs et les deux retouches de la baie (RFC 0013) **commitées** (9 commits), **non poussées** ; le worktree `.claude/worktrees/agent-ab2aec8dc15c938e7` est à supprimer |
| weebo-si | `feat/portal-deploy-versions` (worktree `weebo-si-wt-deploy`) | phase 0 de la RFC 0017, **non commitée** (message `/tmp/commit-weebo-si-0017.txt`) |
| weebo-si | `feat/portal-paths` | poussée (`422c09c4`), **non fusionnée** dans `develop`. Sur le poste d'origine restent 123 fichiers modifiés non commités de l'exploitant, qui ne suivent pas par git |

`develop` est la **branche de déploiement** de weebo-si : Argo CD la suit,
tout ce qui y est fusionné part en production.

## État de la CI (2026-12-03)

Verte sur `main` depuis `b8b7fd5`. Les trois correctifs, à connaître si
ça recasse :

- cog 7.0.0 (mise suit `latest`) lit `user.name` dans `cog verify` et
  panique sans identité git (exit 134) : le pas « Conventional commits »
  pose `git config user.name/user.email`.
- cross-spawn 7.0.6 (GHSA-ghv9-86vm-4v8m), épinglé par `@hey-api/shared`
  0.5.0 : surcharge pnpm à 7.1.2 (`ui/pnpm-workspace.yaml`), à retirer
  quand hey-api suit.
- `pin-project-lite` 0.2.18, retiré de crates.io : passé en 0.2.19.

## Ce qui attend un geste de l'exploitant

**Toutes les observations sur le cluster** des RFC 0007 à 0019 sont
rassemblées, avec leur commande et le résultat attendu, dans
`docs/verifications-cluster.md` (2026-12-03), à jouer en une séance.
Les exceptions d'audit de weebo-forgejo : pam-libs retirée
(`fix/audit-exceptions`), RUSTSEC-2026-0620 repoussée au 2026-12-12.

Revue du 2026-12-03 (branche `feat/rfc-gaps-0007-0019`, sur
`feat/rfc-0018-0019`) : constats de la PR #2 corrigés, élection de leader
de l'opérateur (`Lease` `catalog-operator`), `weebo_catalog_source_up`,
Spectral (`task openapi:lint`), alerte `invalid_client` écrite, tests T2
et `every_shipped_path_matches_its_offers`, `catalog-info.yaml` de ce
dépôt.

Seconde passe du même jour : les métriques §10.1 des RFC 0007 à 0009
(`components`, `grants`, `checks`, `eol_up`, `eol_last_sync_seconds`,
`logins`, `kube_requests`, `log_reads`, `diagnostics` ;
`docs/metriques.md`), le sélecteur de thème (Système / Clair / Sombre), le
dépôt d'un workspace dans « Mes workspaces », et le test de dérive des CRD
de weebo-forgejo (`crds_vendored_from_weebo_forgejo_have_not_drifted`,
`task crds:vendor` ; il ne compare que là où un clone de weebo-forgejo
existe, jamais en CI). Écartés, avec leur raison dans les pages de lot :
la colonne `angos` (remplacée par la colonne Déploiement de la RFC 0013) et
un battement `endoflife` dans l'index (décision de `docs/technologies.md`).
Reste non émis : `catalog_forge_requests_total`, `catalog_file_errors_total`,
`catalog_status_writes_total`, `catalog_workspace_usage_last_sync_seconds`.

L'exception RUSTSEC-2026-0620 de weebo-forgejo expire le **2026-12-12** :
passé cette date, son `task audit` échoue seul.

1. **Publier le brouillon de release v0.7.0** sur GitHub (images et chart
   sont déjà sur `ghcr.io` ; `docs/release.md`).
2. **Fusionner `feat/portal-paths` de weebo-si dans `develop`** : c'est la phase 3 de la RFC 0012 (chart 0.4.0, parcours
   « Nouveau projet », `includesAllRepositories` sur `platform-readers`,
   `devfile.yaml` du modèle). C'est un déploiement.
   Ce commit embarque cinq fichiers de documentation générés par le hook
   de pre-commit de weebo-si (diagrammes de flux réseau et
   d'authentification) qui décrivent le travail en cours de l'exploitant ;
   décision du 2026-11-30 : on laisse tel quel.
3. **Regarder la phase 1 de la RFC 0013** à l'écran (`task ui:stub`,
   `http://localhost:5173`) avant la phase 2.

## Chantiers ouverts

### RFC 0020, plugins : acceptée, phases 0 à 5 faites (2026-12-04)

Phase 0 commitée (`e8ba1ed`, `feat/rfc-0020-phase-0`, non poussée) ;
phase 1 sur `feat/rfc-0020-phase-1` : `runbook` et `branch-protection`
sont des plugins (crochet `component_checks`), `[features.checks]` et
`operator.checks.*` en sont des alias. Phase 0 : crate `crates/plugins` (manifeste, registre `PLUGINS` vide,
`configure` qui valide `[plugins.*]`), lu par l'opérateur au démarrage ;
CRD `CatalogPanel` (inutilisée) ; clés `<plugin>.<onglet>` dans
`Component.spec.tabs` (16 au plus) ; chart générique (`plugins.*` :
TOML, `ClusterRole` par plugin, egress, Secret), exercé par
`tests/plugin-fixture.yaml`. Rendu par défaut identique à `main`. Écarts :
§18 de la RFC. Phase 1 commitée ; phase 2 sur `feat/rfc-0020-phase-2`
(table des `kind` dans `crates/plugins/kinds.yaml`, sources de plugins
derrière `OpenAlertSource` / `OpenEolSource`). Phases 1 et 2 commitées
et poussées (`88e5d9c`). Phase 3 sur `feat/rfc-0020-phase-3`, **non
commitée** : le socle des onglets de plugin (écrivain et balayage de
`CatalogPanel`, droits `catalog-panel-reader` / `catalog-tab-<clé>-*`,
route `/components/{ns}/{nom}/panels/{plugin}/{onglet}`, `/me.plugins`,
`PanelTab.vue`), exercé par un plugin de test (`tests/panels.rs`) ;
commitée et poussée (`ac960cc`). Phase 4 sur `feat/rfc-0020-phase-4`,
commitée et poussée (`9945b13`) : `OfferBehavior` et le plugin
`forgejo-org` (règle `owner`), `behavior` sur les offres, alias pour
l'offre d'organisation. Phase 5 sur `feat/rfc-0020-phase-5`. PR
empilées #4 (la RFC) à #9 (phase 5), à fusionner dans l'ordre. Phase 5 : `docs/plugins.md` et la section générée de
`docs/metriques.md` (`task plugins:doc`), retrait des alias annoncé pour
0.10.0. **Avant 0.10.0, dans weebo-si** : `behavior: forgejo-org.owner` sur
l'offre d'organisation, `plugins.forgejo-org.enabled: true`, et
`plugins.*` au lieu de `operator.checks.*` s'ils sont posés.
**Décision 8 rouverte** : weebo-si coupe les rapports de Kyverno, il n'y
a pas de `PolicyReport` ; le premier plugin réel est à choisir. Écarts :
§18 de la RFC. Suite : choisir ce premier plugin ; en 0.10.0, retirer les alias.

### RFC 0012, « Nouveau projet » : acceptée, phases 1 et 2 livrées (v0.4.0)

- Phase 3 : prête dans weebo-si, voir ci-dessus.
- Phase 4, sur le cluster, rien n'est fait. Première observation : ouvrir
  un dépôt privé dans Che par le lien du parcours
  (`https://cde.dev.weebo.poc/#https://git.weebo.poc/<team>/<nom>`), dont
  la forme n'a jamais été essayée. Puis les observations du §6.P, et la
  relecture des deux mesures 30 jours après (`docs/metriques.md`).
- **L'écriture vers Forgejo a changé pour toutes les offres** (un commit à
  plusieurs fichiers, `POST /repos/{o}/{r}/contents`) : vérifiée contre le
  source de Forgejo 16.0.7 et le faux Forgejo des tests, jamais contre le
  vrai.
- Les valeurs de collecte des métriques (`podAnnotations`,
  `networkPolicy.metricsFrom`, `docs/metriques.md`) ne sont pas posées
  dans weebo-si.

### RFC 0013, agencement : acceptée, phase 1 livrée

L'exploitant trouve le portail vide et ses objets difficiles à retrouver,
mais aime le style (celui de batlehub et weebo-notify-v2). La cause
retenue : le portail n'appliquait pas l'agencement de son système de
design. Les maquettes validées sont dans `docs/rfc/assets/0013-*.html`.

- Phase 1 (faite) : baie avec comptes, navigation à trois entrées,
  catalogue des projets filtrable, briques toutes visibles.
- Phase 2 (faite) : l'accueil « Mon périmètre », les
  facettes filtrables workspaces et briques, « Ce qui bloque » dans la
  baie. Écarts avec la maquette au §18 de la RFC.
- Phase 3 (faite, non poussée) : les fiches, fil d'Ariane avec l'état,
  bande d'état, sections empilées, objets liés. Reste la preuve §6.P sur
  le portail réel, puis le passage à `Implemented`.
- Fin de phase 1 (faite) : thème sombre vérifié en capture ; test T3 ;
  revues accessibilité et écoconception passées, leurs constats majeurs
  corrigés (région `status` permanente du filtre, compte inconnu et « non
  jugé » dits au lecteur d'écran, baie en listes sans `h2`, placeholder
  contrasté, `color-scheme` suivant le thème forcé, titre par team).
- Reste des revues de phase 1 : ~~la liste envoie `reason`/`message`~~
  (la liste n'envoie plus que `name` et `value`, 2026-12-03) ; marques
  recalculées à chaque frappe
  (négligeable sous 200 projets). `GET /api/v1/counts` écarté (RFC §18).
  Jamais essayé avec un vrai lecteur d'écran.

Un commit signé par phase ; pousser quand l'exploitant le dit.

### RFC 0014, relations et graphe : acceptée

`docs/rfc/0014-relations-et-graphe.md`. Relations déclarées
(`dependsOn`, `consumesApis`, `providesApis`) gardées brutes par
l'opérateur et résolues par le portail avec la liste de la personne ;
page Graphe et sa vue Tableau ; détection des technologies dans l'arbre
du dépôt (profondeur 3, 16 fichiers) et `package.json`. Tracé du graphe
maison, sans dépendance ; maquette `docs/rfc/assets/0014-graphe.html`.
Trois phases (§16) ; **phase 1 faite** (relations, fiche « Utilise » /
« Utilisé par », `docs/relations.md`), à publier seule avant la phase 3.
La vérification du CRD au démarrage (§6.3) lit son propre CRD par son
nom (décision 10). **Phase 2 faite** (`facets`, page Graphe et vue
Tableau, entrée « Graphe » de la baie). **Phase 3 faite** (arbre sur les
trois forges, `package.json`, `docs/technologies.md`) : à publier dans une
version **après** celle de la phase 1 (§13). §6.P.5 mesuré sur GitHub
(RFC §18 : `MAX_TREE` porté à 8 Mio) ; Forgejo et GitLab restent à
mesurer depuis un poste qui les joint. La revue finale du 2026-11-30 a
rouvert deux questions, tranchées le même jour (§15, décisions 8 et 9) ;
la phase 3 part dans une version distincte de la phase 1 (§13).

### RFC 0015, graphe à l'échelle et adresses réelles : implémentée

`docs/rfc/0015-graphe-a-l-echelle-et-adresses.md`. Vue d'ensemble agrégée
par team ou `system`, vue centrée sur un projet (24 voisins par côté,
profondeur 1 ou 2), adresses réelles servies par un repli vers
`index.html`, anciens liens `#/…` réécrits, retour à la page demandée après
connexion (phase 3). Décisions 2 à 4 du 2026-11-30. **Phase 1 faite**
(les deux vues) et **phase 2 faite** (adresses réelles, repli de
`portal-http`, `navigation.ts`, anciens liens réécrits) et **phase 3
faite** (`/auth/login?next=`, `safe_return`). Reste : les observations du
§6.P dans un vrai navigateur au premier déploiement (RFC §18). Ingress (§13) : `develop` de weebo-si déploie le chart 0.3.0 et
son IngressRoute est une règle `Host` seule, sans `PathPrefix` : les liens
profonds arrivent à `portal-http`.

### RFC 0016, briques et workspaces dans le graphe : implémentée

`docs/rfc/0016-briques-et-workspaces-dans-le-graphe.md`. Une brique déclare
ses liens par l'annotation `catalog.weebo.io/depends-on` de son Application ;
les workspaces de la personne entrent dans son graphe (hébergé par Che,
image, miroir BatleHub). Décisions 2 à 4 du 2026-11-30. **Phase 1 faite**
(relations des briques, `docs/relations.md`) ; écart : les références
écartées vont dans `Resource.spec.relationWarnings`, pas dans une condition
(la status est écrite par la passe Build). **Phase 2 faite** (workspaces :
hébergé par, image, miroir ; RFC §18). Reste : la §6.P.7 sur un cluster
(RBAC des ConfigMap, paire de labels du durcissement).

Hors de la 0014, à écrire dans la **RFC 0017** (annoncée d'abord comme 0015, puis 0016) : corrélation
déploiement et révision (révision déployée contre dernier commit),
weebo-si comme composant d'administration, tableau de bord des
composants. Et toujours sans RFC : lier un workspace à un projet.

### Besoins d'exploitation (SRE), demandés le 2026-11-30 : plan

Le besoin : qu'un SRE, devant un composant, sache **qui appeler, où
regarder, ce qui a changé et ce qui sonne**, et ait une page du matin pour
toutes les teams. Quatre lots, dans cet ordre : le moins cher et le moins
risqué d'abord ; le seul qui fait entrer un nouveau privilège en dernier.

#### Lot A : RFC 0018, « Exploitation : liens, runbook, contact »

Aucun nouvel appel sortant, aucun nouveau droit : on étend l'onglet
Exploitation (`CatalogOperations`, `docs/interfaces-et-exploitation.md`),
qui construit déjà **un** lien paramétré (`dashboard_url`, `{component}`,
`crates/domain/src/interfaces.rs` `dashboard_url`) sans rien appeler.

1. **Liens paramétrés** : `dashboard_url` devient une liste `links` de
   modèles `{title, url}` dans la configuration de l'opérateur (Grafana,
   Loki, ClickStack…). Variables, seulement ce que l'opérateur connaît
   déjà : `{component}`, `{team}`, `{namespace}`, `{argocdApp}`,
   `{repo}`. Mêmes refus au démarrage que `dashboard_url` et que les
   parcours du self-service (`https://<hôte>` fixe, ni `@` ni `{…}` dans
   l'hôte, valeurs encodées en pourcentage), au plus 8 liens, un lien dont
   une variable manque est retiré. `status.links` dans `CatalogOperations`.
   `dashboard_url` reste lu (il devient le premier lien) : pas de rupture
   de configuration.
2. **Runbook** : un lien de premier rang, depuis `metadata.links` du
   descripteur (titre réservé `runbook`) ou un modèle du point 1. Une
   vérification `runbook` (avertissement, jamais une erreur) quand il
   manque sur un composant `lifecycle: production` qui a une santé Argo CD.
3. **Contact de la team** : à côté du propriétaire, partout où il
   s'affiche (fiche, vérification en échec). Une déclaration par team,
   pas par dépôt. Source à trancher dans la RFC (question 1).

Fini quand : sur `task ui:stub`, la fiche d'un projet montre ses liens
remplis, son runbook ou l'avertissement, et le contact de sa team ; les
refus de modèle sont testés (menace T9, liens).

#### Lot B : vue « à regarder », toutes les teams

Une page qui rassemble ce que le portail juge déjà : vérifications en
échec, fin de vie, dérive Argo CD, puis le runbook manquant (lot A). Part
de `needsAttention` (UI). Ne montre que ce que la personne a le droit de
lire : un SRE voit toutes les teams par un rôle de lecture plateforme, pas
par un privilège du portail (question 3). Changement visible, donc ses
maquettes dans la RFC 0018 ou une RFC courte à part.

#### Lot C : RFC 0017, « ce qui a changé » (déjà annoncée)

La révision déployée contre le dernier commit, la date de la dernière
synchro, et **le changelog** entre les deux : lu sur la forge par la
lecture de fichiers qui existe déjà pour les trois forges
(`read_files`, `crates/application/src/components.rs`), borné, rendu
en texte (jamais en HTML). Source à trancher (question 4).

#### Lot D : RFC 0019, alertes en cours par composant

Alertmanager d'abord, d'autres sources ensuite (question 2). Lecture
seule, mais c'est un **nouvel appel sortant** avec un droit à lui : il se
confronte au « sans privilège » de la RFC 0007, d'où une RFC à part et le
dernier rang. En attendant, les liens du lot A mènent déjà aux alertes.

#### Décisions de l'exploitant (2026-11-30)

1. **Contact** : une annotation sur le namespace de la team
   (`platform.weebo.io/contact`), posée par weebo-si. La team reste la
   source de vérité ; rien dans la configuration du portail.
2. **Alertes** : Alertmanager, Grafana alerting, Gatus / Uptime Kuma et
   ClickStack, derrière **un port hexagonal** (`AlertSource` dans
   `application`, un adaptateur par source dans `adapters-outbound`) pour
   qu'ajouter une source soit un adaptateur de plus. Et **un webhook
   entrant** pour qu'une source pousse un événement au lieu d'être
   interrogée. À traiter dans la RFC 0019 : l'authentification du webhook
   (secret partagé, signature HMAC), son débit, et où l'événement est
   gardé, puisque le portail reste sans état (« pas de Redis ») : dans un
   objet de l'opérateur, comme l'état des CI dans `CatalogBuild`.
3. **Vue « à regarder »** : pour tout le monde, bornée à ce que chacun
   lit ; un SRE voit toutes les teams par son rôle de lecture plateforme.
4. **Changelog** : les deux, `CHANGELOG.md` à la révision déployée
   d'abord, la release de la forge sinon.

RFC écrites le 2026-11-30, en `Draft` : la **0018** (lots A et B,
`docs/rfc/0018-exploitation-liens-runbook-contact.md`) et la **0019** (lot D,
`docs/rfc/0019-alertes-par-composant.md`). Le lot B s'est réduit en route :
`/me/dashboard` lit déjà toutes les teams que la personne peut lister ; il
ne manque que les briques et un filtre dans « Ce qui bloque ». Prochaine
étape : trancher les questions ouvertes (§15 de chacune), puis la revue.

**Lots A et B livrés** par la RFC 0018 (phases 1 à 4, PR #2 fusionnée
dans `main`) : liens paramétrés, contact de team, runbook et son
contrôle, filtre de team et briques sous « plateforme » ; voir
`docs/interfaces-et-exploitation.md` et `docs/contact-de-team.md`. Reste
pour 0.9.0 : refuser `dashboard_url` et retirer `dashboardUrl` de l'API.

**Lot D livré** par la RFC 0019 (phases 1 à 5, même branche) :
Alertmanager, Grafana, Gatus et Uptime Kuma derrière le port `AlertSource`,
webhook entrant qui ne fait que réveiller la passe ; voir
`docs/interfaces-et-exploitation.md`. ClickStack n'est pas livré (décision
6 : pas d'API de liste confirmée, §6.P) ; le chemin Grafana et la forme de
la réponse de Gatus restent à constater sur un vrai cluster (RFC 0019 §18).
**Lot C : RFC 0017 écrite le 2026-12-03, en `Draft`**
(`docs/rfc/0017-deploiements-et-revisions.md`). Décisions de l'exploitant
du jour : version déployée par commit quand l'Application lit le dépôt du
projet, sinon par tag d'image (les Applications de weebo-si lisent des
dépôts GitOps, pas les dépôts des projets) ; les trois sujets (lot C,
weebo-si comme composant, page Déploiements) ; changelog dans
`CatalogOperations`. Questions A à D tranchées le même jour (§15,
décisions 8 à 11 : propositions retenues). Revue faite le même jour
(deux relectures, §18 de la RFC) : phase 0 ajoutée (weebo-si est lu par
Argo CD sur `git.batleforc.fr`, inconnu du portail ; weebo-portail est
déployé par son chart OCI, sans label ni `Component`), version tirée de
`status.history`, chart du projet comme artefact. Questions E et F
tranchées (décisions 14 et 15 : forge `git.batleforc.fr` ajoutée au
portail, chart du projet compté comme artefact). **Phase 0 faite le 2026-12-03**
(branche `feat/rfc-0017-phase-0` ici, `feat/portal-deploy-versions` de
weebo-si dans le worktree `weebo-si-wt-deploy`) : portes du §6.P.0 jouées
en lecture seule (71 Applications, 34 lisent weebo-si ; la version d'un
chart OCI est `history[-1].source.targetRevision`) ; clé `external` d'une
forge `forgejo` dans le chart ; dans weebo-si : forge `batleforc`
**en commentaire**, miroir de weebo-portail, label sur l'Application
`weebo-portail`, déclarations `weebo-si.yaml` et `weebo-portail.yaml`.
Gestes de l'exploitant, dans cet ordre : jeton `read:repository` sur
git.batleforc.fr dans Vault `mv/portal/forges/batleforc` (propriété
`FORGEJO_TOKEN`) ; release de weebo-portail avec la clé `external` ;
fusion de la branche de weebo-si dans `develop` ; décommenter la forge
`batleforc` ; copier les deux déclarations dans `weebo/platform`.
**Phases 1 à 4 faites le 2026-12-03, commitées le 2026-12-04** (écarts
au §18 de la RFC) sur `feat/rfc-0017-phase-0`, dans l'ordre : `.gitignore`,
docs, chart de la phase 0, phase 1, phase 2, phase 3, phase 4, puis hors RFC 0017 la
baie retirée de Self-service (écart noté au §18 de la RFC 0013) et la
baie collante au défilement au-delà de 900 px. L'état final a passé
`task recu` (sans écart), `task lint`, `task test` et `task chart:test`
le 2026-12-04. Reste le commit de weebo-si (`/tmp/commit-weebo-si-0017.txt`).
Revues accessibilité, écoconception et de code de la phase 4 intégrées
(2026-12-03) ; la revue de code a laissé un choix assumé : une
Application nommée par deux projets n'a qu'une ligne, au premier (§18).
La page Déploiements n'a pas été vue dans un navigateur (`task ui:stub`).
Reste après les commits : pousser la branche, PR (approbation par
`request_pr_approval`), puis les gestes de l'exploitant ci-dessus.

**Numérotation** : la prochaine nouvelle RFC est la **0020**
(`docs/rfc/README.md`).

## Décisions de l'exploitant à ne pas rediscuter

- **Pas de Redis** : l'état des CI est déjà gardé dans `CatalogBuild` ; le
  portail reste sans état et sans privilège propre.
- **Le premier déploiement d'une team** est hors de la RFC 0012, porté par
  la RFC 0016 de weebo-si-hardening (`WeeboSiProject`).
- **Pas de CI dans le modèle de dépôt** : aucun runner n'existe pour
  `git.weebo.poc`.
- **Les durées de vie des jetons ne sont jamais raccourcies** ; comptes et
  jetons Forgejo passent par les CRD.

## Faits utiles, trouvés en chemin

- Les dépôts voisins sont sous `/var/mnt/data/git/` : `weebo-si`,
  `weebo-notify-v2`, `proxy-cache` (c'est batlehub : son UI est dans
  `proxy-cache/ui`), et les opérateurs sous `weebo-si-operator/`.
- `task version:set` met désormais à jour le `Cargo.lock` de `fuzz/` ;
  sans cela le job `check` échouait à chaque release.
- Un style `scoped` de `App.vue` qui cible un nom de balise (`nav`)
  atteint la racine d'un composant enfant : cibler une classe.
- Le hook de pre-commit de weebo-si régénère des diagrammes depuis
  l'arbre de travail et les ajoute au commit dès qu'un chart y figure.
- Pour voir le portail sans cluster : `task ui:stub`, puis
  `google-chrome --headless=new --screenshot=… "http://localhost:5173/#/projets"`.
