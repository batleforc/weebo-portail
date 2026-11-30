# Où on en est (reprise du 2026-11-30)

Cette page est le relais entre deux sessions de travail : tout ce qu'une
nouvelle session doit savoir et qui ne se lit ni dans le code ni dans
l'historique git. À lire en premier ; à mettre à jour ou supprimer quand
son contenu est périmé.

## État des dépôts au moment de l'écriture

| Dépôt | Branche | État |
| --- | --- | --- |
| weebo-portail | `main` | v0.4.0 taguée ; `main` poussée avec la phase 1 de la RFC 0013 et cette page |
| weebo-si | `feat/portal-paths` | poussée (`422c09c4`), **non fusionnée**. Sur le poste d'origine restent 123 fichiers modifiés non commités de l'exploitant, qui ne suivent pas par git |

`develop` est la **branche de déploiement** de weebo-si : Argo CD la suit,
tout ce qui y est fusionné part en production.

## Ce qui attend un geste de l'exploitant

1. **Publier le brouillon de release v0.4.0** sur GitHub (images et chart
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
- Reste des revues de phase 1 : la liste envoie `reason`/`message` de
  chaque contrôle sans les afficher ; marques recalculées à chaque frappe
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
§6.P dans un vrai navigateur au premier déploiement (RFC §18). Ingress (§13) : weebo-si ne déploie pas encore le portail
(`51f3c2b`) ; sa future IngressRoute doit être une règle `Host` seule, sans
`PathPrefix`, pour que les liens profonds arrivent à `portal-http`.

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
