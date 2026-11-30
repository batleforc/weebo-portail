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
- **Phase 2 (à faire)** : l'accueil « mon périmètre » (verdict, mes
  projets, « ce qui bloque » en tableau, workspaces, briques) ; facettes
  filtrables pour workspaces et briques ; « Ce qui bloque » dans la baie.
- **Phase 3 (à faire)** : les fiches. Fil d'Ariane qui garde l'état,
  bande d'état à cinq cases **toutes chargées à l'ouverture**, colonne
  « objets liés » construite avec ses cinq emplacements (team, workspaces,
  utilise, utilisé par, liens), un emplacement vide n'étant pas affiché.
- Fin de phase 1 (faite) : thème sombre vérifié en capture ; test T3 ;
  revues accessibilité et écoconception passées, leurs constats majeurs
  corrigés (région `status` permanente du filtre, compte inconnu et « non
  jugé » dits au lecteur d'écran, baie en listes sans `h2`, placeholder
  contrasté, `color-scheme` suivant le thème forcé, titre par team).
- Reste de ces revues, pour la phase 2 : la baie lit des listes entières
  pour n'en garder que des comptes (un `GET /api/v1/counts` à envisager,
  c'est le seul constat qui pèse sur l'apiserver) ; la liste envoie
  `reason`/`message` de chaque contrôle sans les afficher (à garder si
  « Ce qui bloque » en a besoin) ; marques recalculées à chaque frappe
  (négligeable sous 200 projets). Jamais essayé avec un vrai lecteur
  d'écran.

Un commit signé par phase ; pousser quand l'exploitant le dit.

### RFC 0014, à écrire : relations entre composants et page graphe

Demandes de l'exploitant du 2026-11-30, pas encore en RFC :

1. **Relations entre composants** : qui utilise qui, et par quelle
   interface. L'opérateur ne lit aujourd'hui ni `dependsOn` ni
   `consumesApis` / `providesApis` des `catalog-info.yaml`. Des liens sont
   déjà connus sans déclaration : un projet et ses Applications Argo CD,
   un projet et les briques où il a des objets.
2. **Une page graphe** de toutes les applications et de leurs
   dépendances. À comparer dans la RFC : bibliothèque de tracé ou tracé
   maison ; prévoir une vue en tableau des mêmes relations
   (accessibilité). Sa place : une entrée de la baie, sous « Vue ».
3. **Détection récursive** des `Dockerfile`, `Containerfile`,
   `mise.lock`, `package.json`, etc. Aujourd'hui l'opérateur lit quelques
   fichiers à la racine ; descendre multiplie les appels aux forges
   (quotas GitHub et GitLab) : borner profondeur et nombre de fichiers.
4. **Corrélation déploiement et révision** : comparer la révision déployée
   au dernier commit ; déclarer weebo-si comme composant d'administration ;
   un tableau de bord des composants et de leur état (l'accueil de la
   RFC 0013 en est le socle).
5. **Lier un workspace à un projet** : rien ne les relie aujourd'hui.

Découpage proposé, non tranché : une RFC pour relations, graphe et
détection récursive ; une autre pour déploiements et révisions.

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
