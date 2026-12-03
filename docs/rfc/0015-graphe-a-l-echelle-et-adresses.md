# RFC 0015 — Un graphe qui tient à l'échelle, et des adresses réelles

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Implemented (2026-11-30 ; phases 1 à 3 : `e208476`, `9fa4d9d`, et le commit de la phase 3) |
| Short       | Graphe à l'échelle, adresses réelles                          |
| Settles     | Comment lire les relations d'une plateforme de soixante projets et plus, et quelles adresses le portail donne à ses pages |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5                                               |
| Created     | 2026-11-30                                                    |
| Supersedes  | RFC 0014 §4.2 « Graphe » et §5.3 pour la page Graphe ; RFC 0013 §4.2 pour la forme des adresses |
| Touches     | `ui` (`route.ts`, `App.vue`, `GraphPage.vue`, `graph.ts`, `layout.ts`, liens), `crates/portal-http` (repli vers `index.html`, `ProjectSummary.system`, redirections d'`auth` et du self-service), docs |
| Risk        | medium                                                        |

> Document de référence (~5 000 mots, tableaux et code compris) : le §1 et le §15
> suffisent pour décider ; le reste sert à construire et à relire.

---

## 1. Summary

Le graphe de la RFC 0014 dessine **tous** les projets lisibles et leurs liens
sur une seule page. À l'échelle de weebo-si (61 Applications Argo CD [R1]), il
devient une colonne de plus de 4 800 pixels sous un seul nœud « Argo CD ».
Cette RFC le remplace par deux vues : une **vue d'ensemble agrégée** (un nœud
par team, ou par `system`, et des arêtes qui comptent les relations entre
eux) et une **vue centrée** sur un projet ou une brique (ce qu'il utilise, qui
l'utilise, sur un ou deux niveaux, au plus 24 voisins par côté). Un clic sur un
nœud recentre. Le tableau reste la vue complète. Au passage, le portail quitte
les adresses en `#/…` pour de vraies adresses (`/projets/team-weebo/weebodevimage`),
que le serveur sert en renvoyant `index.html`.

### Before / after

```text
# aujourd'hui
https://portal.weebo.poc/#/graphe?team=weebo            tout, en un dessin
https://portal.weebo.poc/#/projets/team-weebo/weebodevimage

# avec cette RFC
https://portal.weebo.poc/graphe                           un nœud par team
https://portal.weebo.poc/graphe?par=system                un nœud par system
https://portal.weebo.poc/graphe/team-weebo/weebodevimage  centré, 1 niveau
https://portal.weebo.poc/graphe/team-weebo/weebodevimage?profondeur=2
https://portal.weebo.poc/projets/team-weebo/weebodevimage
https://portal.weebo.poc/#/projets/team-weebo/weebodevimage   → réécrite, sans requête
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        B1["navigateur"] -->|"GET / : le fragment ne part jamais"| S1["portal-http : ServeDir"]
        S1 --> I1["index.html"]
    end
    subgraph W["avec cette RFC"]
        B2["navigateur"] -->|"GET /projets/team-weebo/weebodevimage"| S2["portal-http"]
        S2 -->|"fichier présent"| F["le fichier"]
        S2 -->|"/api, /auth, /scalar, /assets absents"| N["404, jamais index.html"]
        S2 -->|"toute autre adresse"| I2["index.html (repli)"]
    end
```

Le repli ne s'applique jamais aux préfixes de l'API, de l'authentification,
de la documentation ni aux assets : un client de l'API qui se trompe d'adresse
reçoit un 404, pas une page HTML.

---

## 2. Motivation

1. **Le graphe ne tient pas à l'échelle de la plateforme.** `layout.ts` range
   les nœuds en colonnes de pas 80 px (`H = 44`, `GAP_Y = 36`,
   `GraphPage.vue:53-56` [R2]). Si les 61 Applications de weebo-si [R1] sont
   des projets déployés par Argo CD, elles forment une colonne unique de
   4 880 px qui converge vers un seul nœud. En dessous de `MAX_DRAWN = 150`
   (`graph.ts:12` [R2]), rien ne l'empêche.
2. **Le filtre Team ne réduit rien autour d'une brique centrale.** Il garde
   « les nœuds de la team et leurs voisins directs » (RFC 0014 §4.2 [R3]) :
   une team dont un projet est déployé par Argo CD ramène Argo CD, et avec lui
   rien de plus, mais un projet utilisé par toutes les teams les ramène
   toutes.
3. **La question réelle est centrée sur un projet.** « Qui utilise
   `weebodevimage` avant que je le change » (RFC 0014 motivation 1 [R3]) n'a
   besoin que de ses voisins, pas de la plateforme entière.
4. **Les adresses ne partent jamais au serveur et se lisent mal.** Le
   fragment `#/…` n'est pas envoyé au serveur (RFC 9110 §4.2.4 [R4]) : un
   lien partagé passe, mais aucun outil côté serveur (journal, redirection
   après connexion, aperçu de lien) ne voit la page demandée.
   `route.ts:1-2` [R2] justifiait ce choix par l'absence de repli à
   configurer ; ce repli tient en quelques lignes (§6.2).

---

## 3. Goals / non-goals

**Goals**

- Une vue d'ensemble dont la taille dépend du nombre de **teams** (ou de
  `system`), pas du nombre de projets.
- Une vue centrée sur un projet ou une brique, de taille bornée quelle que
  soit la plateforme, où un clic recentre.
- Le tableau reste la représentation complète, filtrable, de chaque vue.
- Des adresses réelles pour toutes les pages, servies par `portal-http`, et
  les anciennes adresses `#/…` réécrites sans requête.

**Non-goals**

- **Zoom et déplacement dans le dessin** : la vue centrée borne la taille au
  lieu de la subir ; un SVG à déplacer resterait illisible au clavier.
- **Une bibliothèque de graphe** (cytoscape, elkjs, dagre) : la RFC 0014
  décision 4 l'a écartée ; les deux vues ci-dessous n'ont pas besoin de
  routage d'arêtes.
- **Un graphe calculé côté serveur** : même liste, même jeton, rien de plus
  sûr (RFC 0014 §12).
- **Les adresses du tableau de bord Che** (`/dashboard/#/ide/…`,
  `dashboard.rs:176` [R2]) : c'est l'application de Che, pas la nôtre.
- **Les relations entre workspaces et projets** : non-goal déjà posé par la
  RFC 0014 §3.

---

## 4. User-facing design

### 4.1 Configuration

Aucune clé nouvelle côté portail ni côté chart. Le repli vers `index.html`
n'existe que lorsque `portal-http` sert l'UI (`static_dir` présent,
`lib.rs:263-265` [R2]) ; sans UI servie, rien ne change. Les bornes de la vue
centrée (`MAX_SIDE = 24`, profondeur 1 ou 2) sont des constantes du code,
comme `MAX_DRAWN` aujourd'hui.

### 4.2 Behaviour rules

**Adresses.**

| Page | Adresse |
| --- | --- |
| Accueil | `/` (`/ce-qui-bloque` pour la file) |
| Briques | `/briques`, `/briques/<ns>/<nom>[/build\|/exploitation]` |
| Projets | `/projets[?team=<team>]`, `/projets/<ns>/<nom>[/<onglet>]` |
| Graphe, vue d'ensemble | `/graphe[?par=team\|system][&vue=tableau]` |
| Graphe, vue centrée | `/graphe/<ns>/<nom>[?profondeur=2][&vue=tableau]` (projet), `/graphe/briques/<ns>/<nom>` (brique) |
| Workspaces | `/workspaces`, `/workspaces/<nom>` |
| À faire d'une team | `/teams/<team>/a-faire` |
| Self-service | `/self-service[/<offre>]` |
| Compte | `/me` |

- La grammaire est celle d'aujourd'hui, sans le `#` (mêmes expressions `DNS`
  et `TEAM`, `route.ts:37-39` [R2]). **Changement** : aujourd'hui
  `parseRoute` retombe sur la page des briques pour un fragment inconnu ;
  comme le serveur sert désormais `index.html` pour toute adresse, une faute
  de frappe ouvrirait les briques sans le dire. Une adresse hors grammaire
  ouvre donc le panneau « introuvable » existant.
- **Ancienne adresse** `/#/projets/…` : au démarrage, l'UI lit le fragment,
  le passe à `parseRoute`, et remplace l'adresse par celle que le
  constructeur de cette route produit (`history.replaceState`), sans requête
  ni rechargement. Un fragment qui ne commence pas par `#/` (le lien
  d'évitement `#main`) n'est pas touché.
- **Navigation** : un clic sur un lien interne (même origine, adresse dans la
  grammaire, sans touche de modification, sans `target`, sans `download`)
  change l'adresse par `history.pushState` sans recharger ; Précédent et
  Suivant fonctionnent par `popstate`. Clic du milieu, Ctrl+clic, « ouvrir
  dans un nouvel onglet » : le navigateur fait ce qu'il fait d'habitude, et
  le serveur sert la page.

**Vue d'ensemble** (`/graphe`).

- Un nœud par **groupe** : la team du projet (`par=team`, par défaut) ou son
  `system` (`par=system` ; les projets sans `system` forment le groupe « sans
  système »). Les briques et sources touchées restent des nœuds à part, une
  par nom.
- Une arête par paire (groupe source, groupe ou brique cible) et par nature
  (déclarée ou connue du cluster), étiquetée par **le nombre de relations**
  qu'elle résume (« 12 »). Une relation interne à un groupe s'affiche sur le
  nœud (« 4 internes »), pas en boucle.
- Le nœud dit son pire état, en mot, motif et couleur (« 3 à faire »).
- Un clic sur un nœud de groupe ouvre le **tableau filtré** sur ce groupe ; un
  clic sur une brique ouvre sa vue centrée.
- Les références non résolues sont comptées dans l'en-tête et listées dans la
  vue Tableau, plus sous le dessin.

**Vue centrée** (`/graphe/<ns>/<nom>`).

- Trois colonnes : **Utilisé par** à gauche, le nœud central, **Utilise** à
  droite. Profondeur 2 : une colonne de plus de chaque côté (ce qu'utilisent
  ce qu'il utilise, qui utilise ceux qui l'utilisent).
- Au plus `MAX_SIDE = 24` nœuds par colonne, triés par état (à faire, à
  surveiller, puis le reste) puis par nom ; au-delà, un dernier nœud « et
  37 autres » mène au tableau filtré sur le nœud central.
- Un clic sur un nœud voisin **recentre** (son adresse `/graphe/…`) ; le nœud
  central mène à sa fiche. Les références non résolues du nœud central sont
  listées sous le dessin, comme aujourd'hui.
- Un nœud absent de la liste lue (projet illisible, ou adresse vers un projet
  qui n'existe pas) donne le même panneau : « Ce projet n'est pas dans votre
  catalogue », sans dire lequel des deux (RFC 0014 T1).
- La fiche d'un projet gagne un lien « Voir le graphe » dans « Objets liés ».

### 4.3 Validation

Aucune entrée nouvelle refusée au démarrage. Côté navigateur :

| Condition | Comportement | Visible où |
| --- | --- | --- |
| `profondeur` autre que `1` ou `2` | profondeur 1 | l'adresse est réécrite (`replaceState`) |
| `par` autre que `team` ou `system` | `team` | idem |
| nœud central hors de la liste | panneau « pas dans votre catalogue » | page |
| plus de 24 voisins sur un côté | 24 et « et N autres » | dessin, en-tête |
| ancien fragment hors grammaire | panneau introuvable existant | page |

Côté serveur, aucun avertissement nouveau : une adresse du repli est un
`GET` de fichier statique, journalisé comme les autres (§10.1).

### 4.4 API surface

Aucune route nouvelle. Une réponse s'étend, et le service des fichiers
change :

| Method | Path | Auth | Who may call | Limit |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/components` (par projet : `system`) | session | inchangé | inchangée |
| GET, HEAD | toute adresse hors `/api`, `/auth`, `/scalar`, `/assets` et hors fichier présent → `index.html` | aucune, comme `index.html` aujourd'hui | tout le monde | limites globales (64 requêtes, 10 s, `lib.rs:268-275` [R2]) |

- `system` vient du descripteur filtré par `Ready`, comme `type` et
  `lifecycle` (`projects.rs`, fonction `summary` [R2]), et n'est pas
  sérialisé quand il est vide. Spec utoipa, client HeyApi et fixtures
  régénérés.
- `GET /auth/callback` redirige vers `/` comme aujourd'hui
  (`auth.rs:93` [R2]) en phases 1 et 2 ; en phase 3, vers la page demandée
  au `login` quand elle est dans la grammaire (décision 2, T8). Le retour du self-service passe de
  `/?selfservice=…#/self-service/<offre>` (`self_service.rs:1341` [R2]) à
  `/self-service/<offre>?selfservice=…`.

### 4.5 Mocks

Wireframes sur les jetons de `batlehub-design`, mêmes données que la
maquette de la RFC 0014 [R3] étendue à 61 projets.

**Vue d'ensemble — par team, nominal**

```text
VUE              │ GRAPHE   4 teams · 3 briques · 71 relations · 2 non résolues
 Mon périmètre   │ [ENSEMBLE|TABLEAU]  Grouper par [Team ▾]
 Ce qui bloque 8 │
 Graphe          │  ┌Team weebo──────┐ ─12→ ┌Team plateforme──┐ ┄61┄▶ ┌Argo CD┐
CATALOGUE        │  │18 projets      │      │9 projets        │       └brique─┘
 Projets      61 │  │4 internes      │ ─3─→ │1 à faire        │ ┄9┄▶  ┌forgejo┐
                 │  │▚ 3 à faire     │      └─────────────────┘       └brique─┘
                 │  └────────────────┘
                 │  ┌Team mobile─────┐ ─2─→ (Team weebo)
                 │  │6 projets · sain│
                 │  └────────────────┘
                 │  Trait plein : déclarées · pointillé : connues du cluster · le
                 │  nombre est celui des relations résumées.
```

Décide : la taille dépend du nombre de teams ; un nombre sur l'arête plutôt
que 61 arêtes ; les relations internes écrites sur le nœud.

**Vue d'ensemble — par system**

```text
GRAPHE   7 systèmes · 3 briques · 71 relations     [Grouper par [System ▾]]
 ┌infra 14┐ ─9→ ┌weebo-dev 11┐ ┄11┄▶ Argo CD
 ┌sans système 22┐ ─4→ ┌weebo-dev 11┐
```

Décide : les projets sans `system` sont un groupe nommé, pas absents.

**Vue centrée — weebodevimage, profondeur 1**

```text
GRAPHE › weebodevimage                         [CENTRÉ|TABLEAU] Profondeur [1 ▾]
UTILISÉ PAR · 31                 │            │ UTILISE · 2
 ▚ weebo-si        à faire  ─────┤ ┌────────┐ ├──→ Argo CD   brique · à jour
 ▦ dev-cli         à surveiller ─┤ │weebodev│ ├┄┄▶ forgejo   brique · à jour
 mobile/app-mobile sain  ────────┤ │image   │ │
 … 21 autres lignes …            │ │▚ à     │ │
 ▸ et 7 autres → tableau         │ │ faire  │ │
                                 │ └→ fiche ┘ │
Clic sur un nœud : recentrer sur lui. Le nœud central ouvre sa fiche.
```

Décide : trois colonnes, 24 par côté puis « et N autres », recentrage au clic,
le centre mène à la fiche.

**Vue centrée — profondeur 2**

```text
UTILISÉ PAR (2) · 9  │ UTILISÉ PAR · 31 │ weebodevimage │ UTILISE · 2 │ UTILISE (2) · 1
```

Décide : une colonne de plus de chaque côté, même borne.

**Vue centrée — hors catalogue**

```text
GRAPHE › team-mobile/secret
Ce projet n'est pas dans votre catalogue : il n'existe pas, ou il n'est pas
partagé avec vous.                               [Vue d'ensemble du graphe]
```

Décide : un seul texte pour « absent » et « illisible » (T1 de la RFC 0014).

**Vue centrée — vide et erreur**

```text
weebodevimage n'utilise rien et n'est utilisé par aucun projet que vous lisez.
Voir « Décrire son projet » dans le User Guide.

▚ Cluster injoignable — Le cluster ne répond pas. Le catalogue n'est pas
lisible pour le moment.                                         [RÉESSAYER]
```

**Barre d'adresse — ancien lien**

```text
saisi   : https://portal.weebo.poc/#/projets/team-weebo/weebodevimage
affiché : https://portal.weebo.poc/projets/team-weebo/weebodevimage
réseau  : aucune requête de plus que pour la page
```

Décide : un lien ancien reste valide, et se réécrit seul.

---

## 5. Architecture

### 5.1 Le serveur sert un fichier, ou `index.html`, ou un 404

```mermaid
flowchart TD
    R["GET /chemin"] --> M{"route de l'API, de /auth, de /scalar ?"}
    M -->|oui| H["handler, inchangé"]
    M -->|non| P{"préfixe /api/, /auth/, /scalar, /assets/ ?"}
    P -->|oui| F1{"fichier présent ?"}
    F1 -->|oui| S1["le fichier"]
    F1 -->|non| N["404"]
    P -->|non| F2{"fichier présent ?"}
    F2 -->|oui| S2["le fichier"]
    F2 -->|non| I["index.html, 200, no-cache"]
```

Ce diagramme montre que le repli est la **dernière** branche : il ne masque
ni une route de l'API, ni un 404 d'API ou d'asset. Invariant : **parce que
le repli ne répond qu'à `GET` et `HEAD` hors des quatre préfixes, un client
de l'API ne reçoit jamais `index.html` à la place d'un 404 JSON, et un
script manquant n'est jamais servi comme du HTML.**

### 5.2 L'UI écrit ses adresses avec un seul module

```mermaid
sequenceDiagram
    participant U as Personne
    participant D as document (écoute des clics)
    participant R as route.ts
    participant A as App.vue
    U->>D: clic sur un lien vers /projets/team-weebo/x
    D->>R: parseRoute(pathname + search)
    R-->>D: route connue
    D->>D: preventDefault, history.pushState
    D->>A: onRoute (comme onHash aujourd'hui)
    U->>A: Précédent
    A->>R: popstate → parseRoute(location)
```

Toutes les adresses sortent déjà des constructeurs de `route.ts`
(`projectHref`, `brickHref`… : 65 usages dans les `.vue` [R5]) ; huit liens
écrits à la main (`href="#/…"` dans `App.vue`, `SheetBay.vue`,
`BrickCard.vue`, `WorkspaceCard.vue` [R5]) passent par eux. Invariant :
**parce que `pushState` et `replaceState` ne reçoivent qu'une adresse
produite par un constructeur de `route.ts` à partir d'une route analysée,
une adresse hors grammaire ou d'une autre origine ne peut pas être poussée
dans l'historique.**

### 5.3 Deux vues bornées au lieu d'un dessin entier

```mermaid
flowchart LR
    E["resolve() : arêtes (RFC 0014, inchangé)"] --> O["overview(edges, par) : groupes, arêtes comptées"]
    E --> C["ego(edges, centre, profondeur) : parcours en largeur, 24 par colonne"]
    O --> D1["dessin : colonnes fixes, groupes puis briques"]
    C --> D2["dessin : colonnes Utilisé par · centre · Utilise"]
    E --> T["rowsOf() : le tableau, complet"]
```

La vue d'ensemble a au plus *teams + briques* nœuds ; la vue centrée au plus
`1 + 2 × profondeur × 25` nœuds (101 à profondeur 2). Ni l'une ni l'autre
n'a besoin de `layout.ts` : les colonnes sont fixées par la vue, l'ordre par
état puis par nom. `layout.ts` reste pour la vue d'ensemble quand les groupes
dépendent les uns des autres en chaîne.

---

## 6. Detailed design

### 6.1 `ui`

- `route.ts` : `parseRoute(path, search)` au lieu d'un fragment ; chaque
  constructeur rend une adresse sans `#` ; nouvelles routes
  `{ page: "graph"; view; by: "team" | "system" }` et
  `{ page: "egoGraph"; kind: "project" | "brick"; namespace; name; depth: 1 | 2; view }` ;
  `fromLegacyHash(hash)` pour la réécriture du §4.2.
- `navigation.ts` (nouveau) : l'écoute des clics sur `document` (§5.2),
  `navigate(href)`, `popstate` ; c'est le seul module qui appelle
  `pushState` et `replaceState`.
- `App.vue` : `onHash` devient `onRoute`, branché sur `popstate` et
  `navigate` ; même logique de focus (`focusMain`), même « rien à relire »
  entre deux vues du graphe.
- `graph.ts` : `overview(projects, edges, by)` et
  `ego(projects, edges, centre, depth)`, purs ; `MAX_SIDE = 24`.
- `GraphPage.vue` : les deux vues, la bascule Graphe / Tableau, le choix du
  groupement ; `EgoGraph.vue` (nouveau) pour la vue centrée.
- `ProjectCard.vue` : lien « Voir le graphe » dans « Objets liés ».
- `main.ts` : `fromLegacyHash` avant le premier rendu.
- `vite.config.ts` : rien ; le serveur de développement sert déjà
  `index.html` pour une adresse inconnue (`appType: 'spa'`, défaut de Vite
  [R6]).

### 6.2 `crates/portal-http`

- `lib.rs` `app()` : `ServeDir::new(dir)` gagne un
  `not_found_service` qui rend `index.html` pour `GET`/`HEAD` hors des
  préfixes `/api/`, `/auth/`, `/scalar`, `/assets/`, et 404 sinon ; les en-têtes
  (`headers()`, CSP comprise) s'appliquent comme à tout fichier, et
  `Cache-Control: no-cache` comme pour `index.html` aujourd'hui.
- `routes/projects.rs` : `ProjectSummary.system`, depuis le descripteur
  filtré par `Ready`.
- `routes/self_service.rs` : la redirection de fin de parcours Forgejo
  (`self_service.rs:1341` [R2]) écrit `/self-service/<offre>?selfservice=…`.

### 6.P Proof against a real client

Client : Google Chrome 158.0.8127.88 sur `task ui:stub`, puis sur
`portal.weebo.poc` servi par `portal-http` ; `curl 8.x` pour les réponses
du serveur ; lecteur d'écran Orca.

1. `curl -sI https://portal.weebo.poc/projets/team-weebo/weebodevimage` →
   `200`, `content-type: text/html`, `cache-control: no-cache`, la CSP de
   l'application ; le même `GET` dans Chrome affiche la fiche.
2. **Refus** : `curl -s -o /dev/null -w '%{http_code} %{content_type}'
   https://portal.weebo.poc/api/v1/n-existe-pas` → `404` et pas
   `text/html` ; de même pour `/auth/n-existe-pas`, `/scalar/x` et
   `/assets/n-existe-pas.js`.
3. Ouvrir `https://portal.weebo.poc/#/projets/team-weebo/weebodevimage` :
   la barre d'adresse affiche `/projets/team-weebo/weebodevimage`, l'onglet
   réseau ne montre aucune requête de document de plus.
4. **Refus** : ouvrir `/#//evil.example/x` et `/#/projets/../../x` : le
   panneau introuvable s'affiche, l'adresse reste sur l'origine du portail,
   aucune requête vers `evil.example`.
5. Clic sur un projet dans la liste : l'onglet réseau ne montre aucun
   document rechargé ; Précédent revient à la liste, focus sur le contenu.
   Clic du milieu : un nouvel onglet ouvre la fiche (requête 1).
6. Vue centrée sur une brique « Argo CD » avec 61 projets déployés (stub
   étendu) : 24 nœuds à gauche et « et 37 autres » ; le dessin tient sous
   2 100 px de haut ; Tab parcourt les nœuds colonne par colonne, chacun
   annoncé « weebo-si, projet, à faire, recentrer ».
7. **Refus** : `/graphe/team-mobile/secret` pour une personne de `weebo`
   seulement : panneau « pas dans votre catalogue », même DOM que pour
   `/graphe/team-mobile/n-existe-pas`, aucune requête réseau de plus que la
   liste.
8. Vue d'ensemble par team sur 61 projets : au plus 4 nœuds de team et les
   briques touchées ; « 61 » sur l'arête vers Argo CD.
9. Fin d'un parcours self-service : le navigateur arrive sur
   `/self-service/<offre>?selfservice=ok`, le bandeau s'affiche.

**Deliberately untouched**, so reviewers do not go looking:

- `relations.ts` `resolve()`, `usedBy()` — la résolution et sa garantie T1 ne
  changent pas ; seules les vues qui la lisent changent.
- `routes/auth.rs` en phases 1 et 2 — `login` et `callback` ne changent
  qu'en phase 3 (décision 2).
- L'opérateur et les CRD — aucune donnée nouvelle n'est écrite ;
  `system` est déjà dans `status.descriptor`.

---

## 7. Security

**Rating:** medium — le serveur répond désormais à toute adresse hors des
préfixes réservés, et l'UI écrit dans l'historique du navigateur à partir
d'adresses qu'un tiers peut fabriquer (un lien partagé).

### 7.1 Threat model

```mermaid
flowchart LR
    L["lien fabriqué par un tiers (adresse, fragment)"] -- "barre d'adresse" --> B["navigateur : route.ts, navigation.ts"]
    B -- "GET de page" --> S["portal-http : repli index.html"]
    B -- "GET /api avec la session" --> A["API (inchangée)"]
    S -- "journal de l'ingress" --> J["journaux du reverse proxy"]
```

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Falsification : `index.html` servi à la place d'un 404 d'API ou d'un script manquant (confusion de type, cache empoisonné) | repli | `not_found_service` exclut `/api/`, `/auth/`, `/scalar`, `/assets/` ; `nosniff` et la CSP restent (`lib.rs:176-192` [R2]) ; test `fallback_never_answers_an_api_or_asset_path` | aucun |
| T2 | Redirection ouverte : un fragment ou une adresse fabriqués (`#//evil.example`, `/\evil.example`) poussés dans l'historique | `fromLegacyHash`, `navigation.ts` | seule une adresse produite par un constructeur de `route.ts` après `parseRoute` est poussée ; un lien d'une autre origine n'est jamais intercepté ; tests `legacy_hash_never_leaves_the_origin`, `foreign_links_are_left_to_the_browser` | aucun |
| T3 | Divulgation : une adresse nomme un projet illisible, la vue centrée dit s'il existe | `ego()` | même panneau pour absent et illisible, aucune requête pour le savoir (RFC 0014 T1) ; test `ego_of_an_unlisted_project_says_nothing_of_it` | le nom figure dans l'adresse, écrite par qui l'a fabriquée |
| T4 | Divulgation : les noms de projets, de teams et de workspaces passent désormais dans le chemin, donc dans les journaux du reverse proxy, alors que le fragment n'y allait jamais | ingress | `portal-http` ne journalise que le gabarit de route, jamais le chemin (`lib.rs:216-222` [R2]) ; `Referrer-Policy: no-referrer` (`lib.rs:190` [R2]) | les journaux de l'ingress contiennent ces noms (§9), accepté par l'exploitant (décision 3) |
| T5 | Déni de service dans le navigateur : une brique utilisée par des centaines de projets, profondeur 2 | `ego()` | 24 nœuds par colonne, profondeur ≤ 2, parcours en largeur linéaire ; test `ego_of_a_hub_is_bounded` | aucun |
| T6 | Déni de service côté serveur : des adresses quelconques coûtent un fichier | repli | `index.html` est un fichier statique servi comme aujourd'hui sous les limites globales (64 requêtes, 10 s) | aucun : même coût qu'un `GET /` aujourd'hui |
| T8 | Redirection ouverte après la connexion : un `login` appelé avec un chemin fabriqué (`//evil.example`, `/\evil.example`, `https://…`) | `routes/auth.rs` (phase 3) | le chemin n'est gardé que s'il est reconnu par la grammaire des adresses (même règle que `parseRoute`, côté serveur), et voyage dans l'état signé, jamais dans une requête relue telle quelle ; sinon `/` ; test `login_never_redirects_off_the_portal` | aucun |
| T7 | Injection : un nom hostile dans un nœud de groupe ou une étiquette d'arête | `GraphPage.vue`, `EgoGraph.vue` | rendus en texte par Vue, jamais `v-html` (RFC 0014 T7) ; test `hostile_names_are_text_in_both_views` | aucun |

### 7.2 Authentication and authorisation

Inchangées. `index.html` est servi sans session comme aujourd'hui, et ne
contient aucune donnée ; toute donnée vient de `/api/v1` avec le jeton de la
personne. Le repli ne contourne aucune route : une route existante répond
avant lui (§5.1).

### 7.3 Input handling and injection

Entrées nouvelles : le chemin et la requête de l'adresse (navigateur), le
fragment ancien (une fois, au démarrage). Elles passent par `parseRoute`,
dont les expressions bornent chaque partie (`DNS` 253, `TEAM` 58
caractères, `route.ts:37-39` [R2]). Côté serveur, le chemin n'est lu que
pour choisir entre fichier, 404 et `index.html` ; `ServeDir` garde sa
protection contre la traversée (`..` refusé) [R7].

### 7.4 Secrets and cryptography

Aucun secret nouveau. Le cookie de session ne change pas ; aucune donnée de
session n'entre dans une adresse.

### 7.5 Abuse and resource exhaustion

Voir T5 et T6. La vue d'ensemble coûte O(arêtes) ; la vue centrée un
parcours en largeur sur les arêtes déjà résolues, sans requête.

### 7.6 Existing defences that still hold

CSP de l'application, `nosniff`, `X-Frame-Options: DENY`, `no-referrer`,
journal par gabarit de route (T16 de la RFC 0007), `safeHref`, résolution
sans requête (RFC 0014 T1), noms rendus en texte (RFC 0014 T7).

---

## 8. Supply chain

Aucune dépendance nouvelle : le repli utilise `tower-http` (`ServeDir`,
`ServeFile`), déjà dans `Cargo.lock` ; l'UI utilise l'API History du
navigateur, sans routeur (`vue-router` écarté au §12). `task audit` est
inchangé.

---

## 9. Data and privacy

| Data | Personal? | Where stored | Retention | Who can read it | Leaves the instance? |
| --- | --- | --- | --- | --- | --- |
| chemin de la page (`/projets/team-weebo/x`, `/workspaces/<nom>`) | les noms de workspaces peuvent contenir un identifiant de personne | journaux du reverse proxy (Traefik), plus le fragment qui n'y allait pas | celle des journaux de l'ingress | l'exploitant | non |
| `ProjectSummary.system` | non | aucun (réponse de l'API) | — | qui lit le projet | non |

Aujourd'hui, le fragment ne quitte jamais le navigateur ; avec cette RFC, le
chemin atteint l'ingress. `portal-http` lui-même n'en journalise que le
gabarit (« static ») et ne l'envoie dans aucune métrique. Aucune donnée
nouvelle n'est stockée par le portail.

---

## 10. Operability

### 10.1 Observability

- **Métriques** : inchangées ; une page servie par le repli compte sous la
  route `static`, comme `index.html` aujourd'hui (`lib.rs:164-169` [R2]).
- **Journaux** : `debug` « static file » comme aujourd'hui ; aucun chemin.
- **Alertes** : aucune.

### 10.2 Failure modes

| Failure | Detected by | Behaviour (fail open / closed) | Recovery |
| --- | --- | --- | --- |
| `index.html` absent de `static_dir` | 404 sur toute page | fermé : 404, pas de page vide | l'image est reconstruite |
| ingress qui réécrit ou bloque des chemins | page 404 de l'ingress sur un lien profond | fermé | règle d'ingress ; `/` fonctionne toujours |
| navigateur sans API History | aucun (tous les navigateurs suivis l'ont) | — | — |
| ancien lien `#/…` hors grammaire | panneau introuvable | fermé | — |
| liste des projets tronquée | bandeau existant | vues « partielles », dit | — |

### 10.3 Performance and capacity

- **Serveur** : un `GET` de page lit `index.html` (~1 Ko) comme aujourd'hui
  un `GET /` ; aucune lecture de plus.
- **Navigateur** : vue d'ensemble O(arêtes) ; vue centrée au plus 101 nœuds
  dessinés ; plus de dessin de 61 nœuds dans une colonne. §6.P.6 mesure la
  hauteur.

---

## 11. Other concerns

- **Accessibility** : les vues gardent un SVG `role="group"` titré dont les
  nœuds sont des liens nommés (nom, nature, état, action), parcourus colonne
  par colonne ; « et N autres » est un lien ; le tableau reste la
  représentation complète ; un changement d'adresse sans rechargement
  déplace le focus sur le contenu et met à jour `document.title`, comme
  aujourd'hui ; la ligne de résumé est annoncée (`role="status"`, revue
  RGAA de la RFC 0014).
- **Internationalisation** : le portail n'a que le français.
- **Compliance** : aucun contrôle touché.
- **Licensing** : inchangé (§8).
- **Documentation** : `docs/relations.md` (les deux vues),
  `docs/rfc/0013-agencement.md` et `0014` gagnent un renvoi vers celle-ci ;
  la note de version dit que les anciens liens restent valides.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Ne rien faire | motivation 1 : 4 880 px pour weebo-si, et pire au-delà |
| Zoom et déplacement dans le SVG | la taille reste celle de la plateforme ; illisible au clavier et au lecteur d'écran ; un tableau fait mieux le même travail |
| Bibliothèque de graphe (cytoscape, elkjs) | une dépendance auditée pour dessiner moins de nœuds que la RFC 0014 ; écarté par sa décision 4 |
| Seulement baisser `MAX_DRAWN` | ne répond pas à la motivation 3 : la question centrée sur un projet resterait dans le tableau |
| Regrouper par dossier ou par forge | ne correspond à aucune organisation que l'équipe déclare ; `team` et `system` viennent du catalogue |
| `vue-router` en mode historique | une dépendance pour 12 routes déjà analysées par `route.ts` ; mêmes besoins côté serveur |
| Garder `#/` et seulement ajouter les vues | la motivation 4 reste ; l'option la moins chère, écartée par la décision 3 |
| Rendre les pages côté serveur | un moteur de rendu de plus pour une SPA qui marche ; le portail resterait aussi sans état |

---

## 13. Rollout and compatibility

- **Anciennes adresses** : réécrites au démarrage (§4.2) ; les favoris et
  les liens partagés restent valides, sans date de fin.
- **Ingress** : l'ingress du portail doit envoyer tout chemin à
  `portal-http` (c'est le cas d'une règle sur l'hôte, sans préfixe) ; une
  règle par préfixe devrait être élargie. À vérifier sur le chart avant la
  phase 2.
- **Retour arrière** : une version antérieure ne sert pas les adresses
  réelles ; un lien partagé entre-temps tombe sur un 404. Les liens `#/…`
  fonctionnent dans les deux sens.
- **Données** : aucune migration ; `system` est un champ ajouté et
  optionnel.
- **Feature flag** : aucun ; les deux phases sont indépendantes.

---

## 14. Test plan

- **Unit** (`ui`, vitest) : `parseRoute` sur chemins et requêtes ;
  allers-retours constructeur → `parseRoute` ; `fromLegacyHash` ;
  `overview` (groupes, comptes, internes, `sans système`) ; `ego`
  (profondeur 1 et 2, cycles, 24 par colonne, centre absent).
- **Integration** (`portal-http`) : le repli sert `index.html` pour une page,
  un fichier pour un fichier présent, 404 pour chaque préfixe réservé ;
  `ProjectSummary.system` d'un projet prêt seulement ; redirection de fin de
  parcours self-service.
- **UI** (vitest, `App` monté) : navigation par clic sans rechargement,
  `popstate`, focus ; vues centrée et d'ensemble aux états nominal, vide,
  hors catalogue, erreur, au-delà de 24.
- **Security** : `fallback_never_answers_an_api_or_asset_path` (T1),
  `legacy_hash_never_leaves_the_origin` et
  `foreign_links_are_left_to_the_browser` (T2),
  `ego_of_an_unlisted_project_says_nothing_of_it` (T3),
  `ego_of_a_hub_is_bounded` (T5), `hostile_names_are_text_in_both_views`
  (T7), `login_never_redirects_off_the_portal` (T8, phase 3). T4 et T6
  sont des risques acceptés ou nuls, sans test.
- **Proof** : §6.P.
- **Existing suites qui changent** : tous les tests qui montent `App` avec
  `window.history.replaceState(null, "", "/#/…")` passent au chemin ;
  `route.test.ts` ; les tests du graphe de la RFC 0014 (vue unique)
  deviennent ceux de la vue d'ensemble.

---

## 15. Decisions and open questions

### Resolved

1. *Un seul document pour le graphe et les adresses ?* — **Oui** : la vue
   centrée a besoin d'une adresse partageable par projet, et les deux
   changent `route.ts` ; deux phases indépendantes (§16). Demandé par
   l'exploitant le 2026-11-30 [R8].
2. *Revenir sur la page demandée après la connexion ?* — **Oui, en
   phase 3** : `login` garde le chemin demandé dans son état signé et
   `callback` y renvoie, seulement si `parseRoute` le reconnaît ; sinon `/`.
   Une redirection ouverte refusée est testée (T8). Recommandé par le
   brouillon, retenu par l'exploitant [R9].
3. *Accepter que les chemins (noms de projets et de workspaces) atteignent
   les journaux de l'ingress (T4, §9) ?* — **Oui** : ces noms ne sont pas
   des secrets, l'ingress est à l'exploitant, c'est le prix des liens
   profonds. Recommandé par le brouillon, retenu par l'exploitant [R9].
4. *`MAX_SIDE = 24` ?* — **Oui**, mesuré au §6.P.6 ; « et N autres » mène
   au tableau. Recommandé par le brouillon, retenu par l'exploitant [R9].

### Still open

Aucune.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | Les deux vues : `ProjectSummary.system`, `overview`, `ego`, `EgoGraph.vue`, bascule et groupement, lien depuis la fiche ; encore sous `#/graphe…` ; tests de T3, T5, T7. Utile seule. |
| 2 | Les adresses réelles : repli de `portal-http`, `route.ts` par chemins, `navigation.ts`, `fromLegacyHash`, redirection du self-service, liens écrits à la main ; tests de T1, T2 ; vérification de l'ingress (§13). |
| 3 | Retour à la page demandée après la connexion (décision 2) : le chemin dans l'état signé de `login`, vérifié par `parseRoute` dans `callback` ; test de T8. |

Chaque phase laisse les tests verts ; les contrôles de T1 et T2 arrivent avec
la surface qu'ils protègent.

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | `git grep -h "^kind: Application$" -- 2.argo \| wc -l` sur weebo-si : 61 | weebo-si `51f3c2b`, 2026-11-30 | §1, §2 |
| R2 | weebo-portail : `ui/src/components/GraphPage.vue:53-56`, `ui/src/graph.ts:12`, `ui/src/route.ts:1-2`, `:37-39`, `crates/portal-http/src/lib.rs:164-222`, `:263-275`, `routes/auth.rs:93`, `routes/self_service.rs:1341`, `routes/projects.rs` (`summary`), `dashboard.rs:176` | weebo-portail `439bbab` | §1, §2, §4, §6, §7, §10 |
| R3 | RFC 0014 §4.2, §4.5, §12, décision 4, T1, T7 | Accepted, weebo-portail `439bbab` | §2, §3, §4.5, §7 |
| R4 | RFC 9110 « HTTP Semantics » §4.2.4 : le fragment n'est pas envoyé au serveur — https://www.rfc-editor.org/rfc/rfc9110#section-4.2.4 | RFC 9110 (juin 2022) | §2 |
| R5 | `grep -rn "Href(" ui/src --include=*.vue \| grep -v test \| wc -l` : 65 ; `grep -rn 'href="#/' ui/src` : 8 | weebo-portail `439bbab`, 2026-11-30 | §5.2 |
| R6 | Vite, option `appType` (`'spa'` par défaut : repli vers `index.html` du serveur de développement) — https://vite.dev/config/shared-options#apptype | Vite 8.4.0 (`task ui:stub`, 2026-11-30) ; page non relue | §6.1 |
| R7 | tower-http `ServeDir` : refus des chemins qui sortent du dossier servi | tower-http 0.6.11 / 0.7.1 de `Cargo.lock` à `439bbab` ; documentation non relue, à vérifier en phase 2 | §7.3 |
| R8 | Demande de l'exploitant, session du 2026-11-30 (« les deux ») | 2026-11-30 | §15 |
| R9 | Décisions de l'exploitant, session du 2026-11-30 (« 1. oui 2. oui 3. oui » sur les trois questions du brouillon) | 2026-11-30 | §15 |

---

## 18. Revision against the tree (2026-11-30)

Les trois phases sont livrées le 2026-11-30 : phase 1 `e208476`, phase 2
`9fa4d9d`, phase 3 dans le commit qui ajoute cette section.

**Écarts avec le texte**

- **T8, la règle de `next`** : le §15 décision 2 disait « reconnu par la
  grammaire des adresses, même règle que `parseRoute` côté serveur ».
  `safe_return` (`routes/auth.rs`) vérifie une forme, pas la grammaire :
  un chemin depuis la racine, jamais `//`, l'alphabet `[A-Za-z0-9/._-]`,
  aucun segment `.` ou `..`, hors `/api`, `/auth`, `/scalar` et `/assets`,
  et une requête de `[A-Za-z0-9=&%+._-]`, 512 octets en tout. C'est ce qui
  garantit l'origine ; une adresse bien formée mais inconnue ouvre le
  panneau « introuvable » de l'UI. Dupliquer la grammaire de `route.ts` en
  Rust l'aurait fait dériver sans rien ajouter contre T8.
- **Adresses hors grammaire** : une première partie inconnue (`/me/x`,
  `/teams/weebo`, `/workspaces/Mine`) ouvre « introuvable » comme prévu ;
  un `/projets/<partie invalide>` garde l'indulgence d'avant et ouvre la
  liste des projets.
- **Vue d'ensemble** : l'en-tête compte des « groupes » (« 2 groupes ·
  1 brique · … ») plutôt que « 4 teams » de la maquette, le même texte
  servant pour `par=system`.
- **Ancien lien avec requête** : `/?selfservice=ok#/self-service/x` (un
  retour du self-service d'avant la mise à jour) garde sa requête à la
  réécriture ; la maquette ne montrait que le cas sans requête.
- **Revue RGAA** (deux passes) : le focus revient au contenu quand le lien
  cliqué disparaît avec la vue ; un nœud latéral de la vue centrée dit sa
  colonne (« …, utilisé par ») ; un ancien lien tapé dans un onglet ouvert
  n'est lu qu'une fois (`popstate` puis `hashchange`).
- **Ingress (§13)** : au 2026-12-03, `develop` de weebo-si déploie le
  chart 0.3.0 du portail, et son `IngressRoute` est déjà une règle `Host`
  seule : rien à élargir. À revoir si une règle `PathPrefix` y entre.

**Preuve (§6.P)** : observée par les suites automatisées et par le serveur
de stub (`curl` : `/graphe/team-weebo/weebodevimage` et
`/projets/team-weebo/weebodevimage` en `200 text/html`,
`/api/v1/components` en JSON). **Pas encore observée** dans Chrome, avec Orca,
ni sur `portal.weebo.poc` : les observations 1 à 9 restent à faire au
premier déploiement. La hauteur de l'observation 6 est calculée, pas
mesurée : 25 lignes de 68 px plus les marges, 1 776 px.

**Menaces (§7.1)** : T1 `fallback_never_answers_an_api_or_asset_path`
(`portal-http/src/lib.rs`) ; T2 `legacy_hash_never_leaves_the_origin` et
`foreign_links_are_left_to_the_browser` (`ui/src/navigation.test.ts`) ; T3
`ego_of_an_unlisted_project_says_nothing_of_it` et T7
`hostile_names_are_text_in_both_views` (`ui/src/ProjectsPage.test.ts`) ; T5
`ego_of_a_hub_is_bounded` (`ui/src/graph.test.ts`) ; T8
`login_never_redirects_off_the_portal` (`portal-http/tests/session.rs`,
`%0D%0A` compris) ; T4 accepté (décision 3) ; T6 sans coût nouveau.

**Supply chain (§8)** : aucune dépendance ajoutée ; `tower-http` 0.7.1
(`ServeDir::fallback`) était déjà là.
