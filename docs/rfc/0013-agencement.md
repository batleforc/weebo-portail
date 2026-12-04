# RFC 0013 — Agencement : retrouver ses objets

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Accepted (2026-11-30) — phases 1 à 3 livrées ; preuve §6.P sur le portail réel à faire |
| Short       | Agencement                                                    |
| Settles     | Comment le portail range et montre les objets d'une personne : coquille, accueil, listes, fiches |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Fable 5.2                                              |
| Created     | 2026-11-30                                                    |
| Supersedes  | —                                                             |
| Revised by  | RFC 0015 pour la forme des adresses (`#/…` devient un chemin) |
| Touches     | `ui`, `crates/portal-http` (`ProjectSummary`), docs           |
| Risk        | low                                                           |

---

## 1. Summary

Le portail garde son style (Proof Sheet) et change d'agencement : une
**baie** à gauche, toujours visible, liste les collections de la personne
avec leur compte ; l'accueil montre **ses objets** avant ses problèmes ;
les listes se filtrent, se trient et se regroupent par team ; une fiche
devient un **carrefour** (fil d'Ariane avec l'état, bande d'état par
dimension, objets liés).

Aucune donnée nouvelle n'est lue dans les forges : la liste des projets
expose plus de ce que le `Component` porte déjà, et l'état du Build que
l'opérateur tient déjà à jour dans son objet.

### Before / after

```text
# aujourd'hui
ACCUEIL | PROJETS | BRIQUES | SELF-SERVICE          4 onglets, sans compte
accueil      : ce qui bloque, mes workspaces        mes projets absents
projets      : 3 lignes de 4 colonnes sur 1440 px   ni filtre, ni tri
briques      : « … 2 autres » derrière « Afficher » les saines cachées
fiche projet : 5 onglets, une colonne               aucun objet lié

# avec cette RFC
ACCUEIL | CATALOGUE | SELF-SERVICE                  + baie à gauche, comptes
accueil      : verdict, mes projets, ce qui bloque, workspaces, briques
catalogue    : facettes, filtre, état, tri, groupes par team, légende
fiche projet : fil d'Ariane + état, bande d'état, objets liés
```

```mermaid
flowchart LR
    subgraph A["aujourd'hui : rangé par nature"]
        H1["Accueil"] ; P1["Projets"] ; B1["Briques"] ; S1["Self-service"]
    end
    subgraph N["avec cette RFC : rangé par ce qui me concerne"]
        BAY["baie : vue, team, plateforme<br/>(chaque ligne a son compte)"]
        BAY --> H2["Mon périmètre"]
        BAY --> C2["Catalogue (projets, briques, workspaces)"]
        C2 --> F2["Fiche"]
        F2 -->|"team, liens, déploiements"| C2
    end
```

Chaque objet mène à un autre : la fiche renvoie à sa team et au catalogue
filtré, la baie renvoie partout.

---

## 2. Motivation

Relevé sur le portail lancé avec ses données factices [R1], puis comparé à
batlehub et weebo-notify-v2, qui partagent le style [R2].

1. **L'accueil ne montre pas les objets de la personne.** `HomeQueue` rend
   « Ce qui bloque » et `WorkspacesRail` les workspaces [R3] ; les projets
   et les briques n'y sont pas.
2. **Des objets sains sont cachés.** `BricksTable` replie les briques
   `Synced / Healthy` derrière « Afficher » [R3].
3. **Aucune liste ne se filtre, ne se trie ni ne se regroupe.** Le seul
   outil transversal est `CommandBar` (« Aller à… »).
4. **Une ligne de projet dit quatre choses** (état, nom, team, forges) :
   `ProjectSummary` n'expose ni la description, ni les contrôles, ni le
   commit, que le `Component` porte pourtant [R4].
5. **Le portail n'applique pas l'agencement de son système de design**,
   qui prescrit une feuille à deux colonnes avec une baie de 232 px et un
   compte par ligne [R5]. Les deux autres applications l'appliquent [R2].
6. **Une fiche ne mène nulle part** : la page de la team n'est atteinte
   que par un lien dans la fiche d'un projet.

---

## 3. Goals / non-goals

**Goals**

- Une personne voit ses projets, ses workspaces et les briques dès
  l'accueil, sans clic.
- Toute collection est à un clic, avec son compte, depuis toute page.
- Une ligne de liste suffit à dire si l'objet demande une action.
- Aucun objet lisible n'est caché par défaut.

**Non-goals**

- **Changer le style.** Jetons, polices, marques d'état : inchangés.
- **Les relations entre composants**, **la révision déployée comparée au
  commit**, **le lien d'un workspace à un projet**, **weebo-si comme
  projet** : dessinés « proposé » dans les maquettes, ils demandent des
  données nouvelles et auront leurs RFC.
- **L'onglet Self-service** : seul son en-tête rejoint la coquille.
- **Un tableau de bord de chiffres** : le système de design refuse la
  rangée de tuiles [R5] ; le résumé est une phrase.
- **Le mobile comme cible première** : la feuille se replie en une
  colonne, sans maquette dédiée.

---

## 4. User-facing design

### 4.1 Configuration

Aucune clé nouvelle. `features.dashboard` éteint : l'accueil est le
catalogue, comme l'accueil est aujourd'hui la liste des briques.

### 4.2 Behaviour rules

- **Navigation** : Accueil, Catalogue, Self-service. `#/projets` et
  `#/briques` restent valides et ouvrent le catalogue sur leur facette.
- **Baie** : « Mon périmètre », « Ce qui bloque », puis par team lisible
  « Projets », « À faire de la team » ; « Workspaces » ; « Briques ». Un
  compte par ligne. Un compte illisible s'affiche « — », jamais 0.
- **Catalogue** : filtre sur le texte de la ligne, état (Tous, À traiter,
  Sains), tri (état, nom), regroupement par team. La légende du tableau
  dit le compte et le tri. Filtre sans résultat : une phrase et « Effacer
  le filtre ».
- **Tout est affiché** : plus de repli des briques saines.
- **Fiche** : le fil d'Ariane garde l'état à l'écran ; la bande d'état a
  une case par dimension, qui mène à sa section ; les cinq sont chargées
  à l'ouverture (question 5).
- **Liste tronquée, catalogue périmé** : les bandeaux actuels, inchangés.

### 4.3 Validation

Aucune : pas d'entrée nouvelle hors le texte du filtre, qui ne quitte pas
le navigateur.

### 4.4 API surface

| Method | Path | Auth | Who may call | Limit |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/components` (réponse : six champs de plus par projet) | session | inchangé | inchangée |

`ProjectSummary` gagne `description`, `type`, `lifecycle`, `head` (commit
du premier emplacement confirmé) et `checks` (`ProjectCheck`, déjà exposé
par `TodoProject` [R4]), tous du `status` du `Component` déjà lu pour la
liste. Il gagne aussi `build` (`statuses`, `failed`, `pending`), lu dans
les `CatalogBuild` du namespace de la team : **une lecture de plus par
team, jamais par projet** (`list_builds`, déjà utilisé par l'accueil
[R6]). `build` vaut `null` pour un projet partagé ou public d'une autre
team : son Build ne se lit pas par ce chemin.

### 4.5 Mocks

Trois maquettes HTML, construites sur les jetons de `batlehub-design` :

- [Accueil : mon périmètre](assets/0013-accueil.html)
- [Catalogue : la liste des projets](assets/0013-catalogue.html)
- [Fiche d'un projet](assets/0013-fiche-projet.html)

**Accueil**

```text
WEEBO-SI [ACCUEIL|CATALOGUE|SELF-SERVICE] [Chercher…      Ctrl K] max@…
MON PÉRIMÈTRE
team weebo · 3 projets · 4 workspaces · 3 briques · mis à jour à 14:26
┌ 8 points demandent votre attention : 4 à faire, 4 à surveiller. ──────┐
VUE              │ MES PROJETS                      3 · urgents d'abord
 Mon périmètre 10│ ÉTAT      PROJET         CODE   DÉPLOIEMENT  COMMIT
 Ce qui bloque  8│ ▚ REFUSÉ  dev-cli        …
TEAM WEEBO       │ ▚ À FAIRE weebodevimage  …
 Projets        3│ CE QUI BLOQUE            4 à faire · 4 à surveiller
 À faire        5│ MES WORKSPACES                       4 · 1 en marche
PLATEFORME       │ BRIQUES DE LA PLATEFORME                3 · 1 à voir
 Briques        3│
```

Décide : le verdict et les objets avant la file des problèmes.

**Catalogue — nominal, puis filtre sans résultat**

```text
NATURE           │ [Filtrer…        ] [TOUS|À TRAITER|SAINS] Tri [État ▾]
 Projets        5│ 5 projets · regroupés par team · triés par état
 Briques        3│ TEAM WEEBO · 3 PROJETS · 2 À TRAITER
 Workspaces     4│ ▚ REFUSÉ  dev-cli   non confirmé : le dépôt ne nomme…
TEAM             │ …
 weebo          3│
                 │ Aucun projet ne correspond à « xyz ». [EFFACER LE FILTRE]
```

Décide : facettes à gauche, outils au-dessus du tableau, deux états vides
distincts (rien de lisible, rien qui corresponde).

**Fiche**

```text
Catalogue / team weebo / weebodevimage  ▚ À FAIRE  2 à faire · 1 à surveiller
WEEBO DEV IMAGE
service · production · team weebo · 2 emplacements · visibilité interne
┌ CODE ───────┬ BUILD ──────┬ INTERFACES ─┬ DÉPLOIEMENT ┬ EXPLOITATION ┐
│▦ À SURVEILLER│▚ EN ÉCHEC   │▦ PUBLIÉES   │▚ DÉGRADÉ    │▚ RÉSERVÉ     │
EMPLACEMENTS  2 · 1 en retard            │ TEAM            weebo
TECHNOLOGIES  2                          │ LIENS               1
```

Décide : l'état de chaque dimension se lit avant d'ouvrir quoi que ce
soit ; les objets liés ont leur colonne.

**Erreur** : les panneaux actuels (`role="alert"`, « Réessayer »),
inchangés, dans la colonne de droite ; la baie reste affichée.

---

## 5. Architecture

### 5.1 Une coquille, des collections lues une fois

```mermaid
flowchart TD
    APP["App.vue : coquille"] --> BAY["SheetBay : collections et comptes"]
    APP --> PAGE["page courante"]
    STORE["collections (projets, briques, workspaces, accueil)"] --> BAY
    STORE --> PAGE
    API["GET /components, /resources, /workspaces, /home"] -->|"une lecture par collection et par navigation, pas par composant"| STORE
```

Invariant : **parce que la baie et la page lisent le même état, un compte
de la baie ne contredit jamais la liste qu'il annonce.** Les routes ne
changent pas de forme ; seules les facettes s'ajoutent en requête de
fragment (`#/catalogue?nature=briques&team=weebo`).

---

## 6. Detailed design

### 6.1 `portal-http`

- `ProjectSummary` (`routes/projects.rs`) : les champs du §4.4, remplis
  dans `summary` depuis `status.descriptor`, `status.locations` et
  `status.checks`, seulement quand le projet est `Ready`, comme `title` ;
  `build` depuis le `CatalogBuild` du projet (`build_of`), une liste par
  namespace de team, comptée dans le budget de lectures.

### 6.2 `ui`

- `App.vue` : la coquille (en-tête à trois entrées, baie, colonne), l'état
  des collections.
- `SheetBay.vue` (nouveau) : la baie ; sous 900 px, une rangée
  défilante [R5].
- `CataloguePage.vue` (nouveau) : remplace `ProjectsTable` et
  `BricksTable` ; filtre, état, tri, groupes, légende.
- `HomeQueue.vue` : « Ce qui bloque » en tableau ; l'accueil gagne « Mes
  projets » et les briques.
- `ProjectCard.vue`, `BrickCard.vue` : fil d'Ariane, bande d'état,
  colonne « objets liés ».
- `health.ts` : l'état d'une dimension depuis ses contrôles (existe pour
  la fiche ; réutilisé par les lignes).

### 6.P Proof against a real client

Client : Chrome sur le portail avec ses données factices (`task
ui:stub`), puis sur `portal.weebo.poc`. Suites : vitest (`ui/src/*.test.ts`),
`crates/portal-http/tests/projects.rs`.

1. Accueil, session de `max` : « Mes projets » liste 3 projets sans clic ;
   la baie affiche « Projets 3 », « Briques 3 », « Workspaces 4 ».
2. Catalogue, facette Briques : 3 lignes, aucune derrière un bouton.
3. Filtre « dev » : 1 ligne, légende « 1 projet sur 3 » ; filtre « xyz » :
   la phrase du vide filtré et « Effacer le filtre ».
4. Refus : un membre de `mobile` n'a ni ligne ni compte pour un projet de
   `weebo` non partagé ; `GET /api/v1/components` ne le rend pas (inchangé,
   `each_viewer_sees_what_the_apiserver_grants_them` de `projects.rs`).
5. `#/projets` et `#/briques` ouvrent le catalogue sur la bonne facette.
6. Fiche : la case « Déploiement » de la bande mène à la section, l'état
   du fil d'Ariane reste visible en défilant.

**Deliberately untouched**, so reviewers do not go looking:

- `crates/operator`, `catalog-api`, les CRD — rien de nouveau n'est lu.
- `ui/src/styles/tokens.css` — le style ne change pas.
- `SelfServicePage.vue` — hors sa place dans la coquille.
- Les droits : chaque lecture reste faite avec le jeton de la personne.

---

## 7. Security

**Rating:** low — aucune route, aucun droit, aucune entrée nouvelle ; une
réponse existante expose plus de champs d'objets que le même appelant lit
déjà un par un.

### 7.1 Threat model

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Divulgation : la liste rend la description ou les contrôles d'un projet que la personne ne lit pas | `summary` | la liste ne contient que des `Component` lus avec le jeton de la personne (RFC 0007 §5.4) ; les champs viennent du même objet | aucun |
| T2 | Divulgation : l'état du Build d'un projet dont la personne ne lit pas le Build | `list_components` | `status.checks` n'en porte jamais (RFC 0008, T1 [R4]) ; les comptes viennent de `list_builds` fait avec le jeton de la personne, dans les seuls namespaces qu'elle liste ; un partage ou une copie publique n'en reçoit pas | aucun |
| T3 | Injection : une description hostile du `catalog-info.yaml` | lignes | rendue en texte par Vue, bornée par le CRD ; liens par `safeHref` | aucun |
| T4 | Divulgation : un compte de la baie révèle l'existence d'objets illisibles | baie | les comptes sont la taille des listes déjà rendues à la personne | aucun |

### 7.2 Authentication and authorisation

Inchangées : session, jeton de la personne pour chaque lecture.

### 7.3 Input handling and injection

Le filtre est comparé en mémoire, jamais envoyé ni interprété comme une
expression régulière.

### 7.4 Secrets and cryptography

Aucun secret touché.

### 7.5 Abuse and resource exhaustion

La baie fait lire trois collections au chargement au lieu d'une ; chacune
garde sa borne (100 par namespace, pages de briques). Voir §10.3.

### 7.6 Existing defences that still hold

RBAC par team, objets séparés par onglet, CSP, `safeHref`.

---

## 8. Supply chain

Aucune dépendance, image, action ni outil nouveau ; `task audit` est
inchangé.

---

## 9. Data and privacy

Aucune donnée nouvelle n'est lue, stockée ni envoyée : des champs du
`Component` déjà lisibles par la personne apparaissent dans une liste. Le
filtre reste dans le navigateur, sans stockage.

---

## 10. Operability

### 10.1 Observability

Aucune métrique nouvelle : `weebo_portal_http_requests_total` par route
montre déjà le coût des lectures de l'accueil.

### 10.2 Failure modes

| Failure | Detected by | Behaviour (fail open / closed) | Recovery |
| --- | --- | --- | --- |
| une collection illisible (apiserver, 503) | la page | son compte vaut « — », sa section un panneau d'erreur ; les autres s'affichent | « Réessayer » |
| catalogue périmé | bandeau existant | inchangé | attendre l'opérateur |

### 10.3 Performance and capacity

L'accueil lit quatre réponses (`home`, `components`, `resources`,
`workspaces`) au lieu de deux. Elles partent en parallèle et sont gardées
pour la baie pendant la navigation ; une page ne relit que sa propre
collection. La réponse de `components` grossit d'environ cinq champs et
de ses contrôles (liste bornée par le CRD), pour 100 projets au plus par
namespace.

---

## 11. Other concerns

- **Accessibility** : la baie est un `nav` nommé, sa ligne courante porte
  `aria-current` ; le groupe d'état est un `role="group"` à
  `aria-pressed` ; la légende est un `<caption>` ; l'ordre de tabulation
  suit baie puis contenu, avec le lien d'évitement existant vers le
  contenu ; chaque marque d'état garde son mot (Three Channel) ; les
  contrastes sont ceux des jetons.
- **Internationalisation** : le portail n'a que le français.
- **Compliance** : aucun contrôle touché.
- **Licensing** : inchangé.
- **Documentation** : `docs/readme.md` et les pages qui décrivent les
  écrans ; `DESIGN.md` du projet si un composant s'ajoute au système.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Ne rien faire | les six constats du §2 restent ; chaque fonction nouvelle arriverait sur un agencement à refaire |
| Changer de style | l'exploitant aime celui de batlehub et weebo-notify-v2 ; le défaut est l'agencement [R2] |
| Garder quatre onglets, ajouter filtres et tris | ne règle ni l'accueil sans objets ni l'absence de comptes |
| Liste et détail côte à côte, comme weebo-notify-v2 | une fiche de projet est plus large qu'une notification : elle a besoin de la largeur |
| Une rangée de tuiles chiffrées en tête d'accueil | refusée par le système de design [R5] |

---

## 13. Rollout and compatibility

- **Default behaviour** : l'agencement change pour tous à la mise à jour ;
  aucun réglage.
- **Migration** : aucune donnée. Les adresses `#/projets`, `#/briques`,
  `#/projets/<ns>/<nom>[/<onglet>]` restent valides.
- **Operator prerequisites** : aucun.
- **Rollback** : revenir à la version précédente du chart ; l'API reste
  compatible (champs ajoutés seulement).
- **Feature flag** : aucun ; un agencement en double coûterait deux jeux
  de tests.

---

## 14. Test plan

- **Unit** (`ui`) : tri, filtre et regroupement du catalogue ; l'état
  d'une dimension depuis ses contrôles ; les comptes de la baie.
- **Integration** (`ui/src/*.test.ts`) : les six observations du §6.P sur
  les composants montés ; `crates/portal-http/tests/projects.rs` : les
  cinq champs, absents tant que le projet n'est pas `Ready`.
- **Proof** : §6.P.
- **Security** : T1, T4 (`projects.rs` : un projet d'une autre team n'est
  ni rendu ni compté) ; T2 (aucun contrôle `ci` ni `lint` dans les
  contrôles d'un projet de la liste) ; T3 (une description `<script>` est du
  texte).
- **Audit** : `task audit` inchangé.
- **Existing suites** : `App.test.ts`, `HomeShell.test.ts`,
  `ProjectsPage.test.ts` sont réécrites avec l'agencement ; le contrat
  OpenAPI (`openapi_contract.rs`, `openapi_drift.rs`).

---

## 15. Decisions and open questions

### Resolved

L'exploitant a validé les trois maquettes le 2026-11-30.

1. **Navigation à trois entrées** (Accueil, Catalogue, Self-service) :
   **oui** ; projets, briques et workspaces deviennent des facettes.
2. **Bande d'état à la place des onglets de la fiche** : **oui**.
3. **Densité des maquettes** : **convient**.

4. **La colonne « Build » dans les listes** : **oui**, contre la
   recommandation du brouillon, qui la croyait coûter une lecture par
   ligne. L'opérateur tient déjà l'état des CI dans `CatalogBuild`, et le
   portail le liste par namespace [R6]. **Pas de Redis** : le cache est
   déjà dans le cluster, et le portail reste sans état ni privilège.
5. **Les cinq dimensions sont chargées à l'ouverture de la fiche** :
   **oui**, contre la recommandation du brouillon (Build et Exploitation
   au clic). Deux lectures de plus, en parallèle ; un build en échec se
   voit sans clic. Une dimension illisible dit « réservé ».
6. **« Objets liés » est construit avec ses cinq emplacements** (team,
   workspaces, utilise, utilisé par, liens) ; **un emplacement sans donnée
   n'est pas affiché**. Workspaces et relations se rempliront avec la
   RFC 0014 (relations entre composants et page graphe).
7. **Les workspaces sont une facette du catalogue** : **oui**, avec leurs
   lignes et leurs gestes d'aujourd'hui ; la légende dit que ce sont ceux
   de la personne. Leur fiche ne change pas.

### Still open

Aucune.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | `ProjectSummary` enrichi ; la coquille (trois entrées, baie, comptes) ; le catalogue des projets (filtre, état, tri, groupes, facette par team) ; les briques toutes affichées. Les fiches et l'accueil gardent leur contenu, dans la nouvelle coquille |
| 2 | L'accueil « mon périmètre » : verdict, mes projets, ce qui bloque en tableau, workspaces, briques ; les workspaces et les briques en facettes filtrables du catalogue |
| 3 | Les fiches : fil d'Ariane, bande d'état, objets liés |

Chaque phase laisse les tests verts et le portail utilisable.

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | Captures du portail (`task ui:stub`, Chrome sans tête, 1440 px, thème clair) : accueil, projets, briques, self-service, fiche d'un projet | weebo-portail `bde2925`, 2026-11-30 | §2 |
| R2 | batlehub `ui/src` (`pages/PackageCatalog.vue:37`, `pages/HomePage.vue`, `pages/AdminRegistry.vue:305-364`, `components/ui/facet/Facet.vue`) ; weebo-notify-v2 `web/src` (`views/AppLayout.vue:242-262`, `components/layout/AppSidebar.vue`) | lus le 2026-11-30 dans les copies locales, sans les lancer | §2, §12 |
| R3 | `ui/src/components/HomeQueue.vue`, `WorkspacesRail.vue`, `BricksTable.vue`, `ProjectsTable.vue`, `ProjectCard.vue` ; `ui/src/App.vue` (navigation) | weebo-portail `bde2925` | §2, §6.2 |
| R4 | `crates/portal-http/src/routes/projects.rs:45-59` (`ProjectSummary`), `:419` (`summary`) ; `routes/teams.rs:23` (`TodoProject.checks`) ; `crates/catalog-api/src/lib.rs:215-253` (`ComponentStatus` : « Never Build's (threat T1) »), `:470` (`Descriptor`), `:499` (`LocationStatus.head`) ; `crates/domain/src/build.rs:45-51` (un objet par onglet) | weebo-portail `bde2925` | §2, §4.4, T2, questions 4 et 5 |
| R6 | `crates/portal-http/src/relay.rs:156` (`list_builds`), `routes/workspaces.rs:431` (l'accueil liste les `CatalogBuild` par namespace), `routes/teams.rs:49` (`build_of`) | weebo-portail `bde2925` | §4.4, T2, question 4 |
| R5 | `.claude/skills/batlehub-design/DESIGN.md` : « The sheet » (baie de 232 px), « The registry bay is a ranked list », « Don't introduce a card, a tile, or a stat row » | instantané de batlehub `2336695` | §2, §3, §6.2 |

---

## 18. Revision against the tree (2026-11-30)

Phases 1 à 3 ; la RFC n'est pas `Implemented` : la preuve du §6.P sur
`portal.weebo.poc` n'est pas faite, seulement sur les données factices.

**Phase 3, livré** : `ProjectCard.vue` et `BrickCard.vue` sans onglets. Un
fil d'Ariane collant porte l'état ; une bande d'état (cinq cases pour un
projet, trois pour une brique) mène chacune à sa section ; toutes les
sections sont sur la page, lues en une seule réponse (`build` et
`operations` font déjà partie de `Project`), donc **aucune lecture de
plus** (question 5). Les adresses à onglet (`…/deploiement`) restent
valides : elles mettent le focus sur la section, sans relire. Une colonne
« Objets liés » montre la team et les liens.

**Phase 3, écarts**

| Texte ou maquette | Dans l'arbre | Pourquoi |
| --- | --- | --- |
| objets liés : workspaces, utilise, utilisé par | absents | aucune donnée ; un emplacement vide n'est pas affiché (question 6), la RFC 0014 les remplira |
| bande : « Interfaces publiées [n] routes » | l'état des contrôles d'interface, ou « Non jugé » | le compte de routes n'est pas une donnée du projet |
| bande : révision déployée dans Déploiement | l'état des contrôles de déploiement | donnée nouvelle (RFC suivante) |
| sections titrées par dimension | Build, Interfaces, Exploitation gardent leur titre (« Statuts du dernier commit », « Interfaces déclarées », « Supervision ») ; Déploiement reste « Briques du projet » | composants réutilisés tels quels |
| fiche d'une brique : objets liés | absents | rien à y mettre aujourd'hui |

**Phase 2, livré** : `HomePage.vue` (« Mon périmètre » : ligne de
périmètre, verdict en une phrase, Mes projets, Ce qui bloque, Mes
workspaces, Briques) ; `queue.ts` (la file en fonction pure, lue par le
tableau, le verdict et la baie) ; `HomeQueue.vue` en un seul tableau ;
`ListTools.vue` (filtre, état, tri, région `status` permanente), partagé
par projets, briques et workspaces ; `WorkspacesTable.vue` remplace
`WorkspacesRail.vue` ; `#/workspaces` (facette) et `#/ce-qui-bloque`
(l'accueil, focus sur la file) ; la baie gagne « Ce qui bloque » et son
compte.

**Phase 2, écarts avec la maquette**

| Maquette | Dans l'arbre | Pourquoi |
| --- | --- | --- |
| « Ce qui bloque » : colonne « Où » (Che, Forgejo, Argo CD) | absente ; le geste dit où il mène | la forge d'une CI en échec n'est pas dans `FailingCi` |
| « Mes workspaces » : colonne « Projet lié » | absente | aucune donnée ne relie un workspace à un projet (RFC 0014) |
| Briques : « Révision déployée » | colonnes Sync, Santé, Lien d'aujourd'hui | donnée nouvelle, RFC suivante |
| baie : compte de « Mon périmètre » | sans compte | une somme d'objets de natures différentes ne dit rien |
| pas de meme | le meme du jour reste, en bas de l'accueil | fonction existante, non retirée sans décision |
| baie : « Ce qui bloque » compté partout | « — » tant que l'accueil n'a pas été ouvert | la file se calcule depuis les lectures de l'accueil ; ailleurs elle demanderait deux lectures de plus |

L'accueil lit ses quatre listes en parallèle (workspaces, accueil,
projets, briques) ; la baie n'en relit aucune. Ailleurs, la baie lit les
collections qui lui manquent **une fois par session**, au premier
chargement : une route `GET /api/v1/counts` n'économiserait que ce
premier chargement, elle n'est pas faite.

**Livré** : `ProjectSummary` (six champs) ; `ui/src/catalogue.ts` (marques
par dimension, filtre, tri, groupes, teams de la baie) ; `SheetBay.vue` ;
`ProjectsTable.vue` réécrit ; la coquille à trois entrées dans `App.vue` ;
`BricksTable.vue` sans repli ; `#/projets?team=<team>`.

**Écarts avec le texte**

| § | Texte | Dans l'arbre | Pourquoi |
| --- | --- | --- | --- |
| §6.2 | `CataloguePage.vue` remplace les deux tableaux | `ProjectsTable.vue` et `BricksTable.vue` restent, chacun sur sa route | les adresses `#/projets` et `#/briques` existent déjà : la baie les relie, sans page de plus |
| §4.2 | facettes en requête de fragment `#/catalogue?nature=…` | `#/projets[?team=…]`, `#/briques` | même raison |
| §4.2 | baie : « Mon périmètre », « Ce qui bloque » | « Mon périmètre » seulement | « Ce qui bloque » devient une ancre de l'accueil en phase 2 |
| §4.2 | baie : « Workspaces » ouvre une facette | ouvre l'accueil, qui les liste | la facette vient en phase 2 |
| §4.2 | filtre, état et tri sur toute liste | sur les projets ; les briques sont triées et toutes visibles | phase 2 |
| §10.3 | une page ne relit que sa collection | vrai ; au premier chargement la baie lit les deux autres collections en parallèle | — |
| §1 | la baie renvoie partout | partout sauf Self-service (2026-12-03) | ses entrées sont celles du catalogue, aucune ne parle des offres ; l'onglet Catalogue et « Aller à… » y ramènent |

**Menaces : le test qui les prouve**

| # | Test |
| --- | --- |
| T1, T4 | `projects.rs` `each_viewer_sees_what_the_apiserver_grants_them` (inchangé : une autre team n'est ni rendue ni comptée) ; `catalogue.test.ts` (la baie ne compte ni partages ni copies publiques comme teams) |
| T2 | `projects.rs` (ni `ci` ni `lint` dans les contrôles d'une ligne) ; `catalogue.test.ts` (le Build ne se lit jamais dans les contrôles du projet) |
| T3 | `ProjectsPage.test.ts` « a hostile description is text in the row, never markup » (ni `<img>` ni `<script>` dans la ligne) |

**§4.5** : comparé au rendu réel par captures (Chrome sans tête, 1440 et
420 px, thème clair, données factices). Le catalogue correspond à la
maquette, moins les facettes « Nature » et « Accès » de la baie, que la
baie de l'arbre remplace par « Catalogue » et une section par team.

Non vérifié : le thème sombre, un lecteur d'écran, le portail réel.
