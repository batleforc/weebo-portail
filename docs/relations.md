# Relations entre composants et graphe (RFC 0014 phases 1 et 2)

Ce que la phase 1 ajoute : l'opérateur lit `dependsOn`, `consumesApis` et
`providesApis` du `Component` du descripteur, les garde **telles
qu'écrites** dans `Component.status.relations`, et la fiche d'un projet
montre « Utilise » et « Utilisé par » dans sa colonne « Objets liés ».

```mermaid
flowchart LR
    D["catalog-info.yaml<br/>(premier emplacement)"] -- "3 clés, 32 références" --> O["catalog-operator"]
    O -- "status.relations (brutes)<br/>descriptor.name" --> C["Component"]
    W["portal"] -- "jeton de la personne" --> C
    W -- "relations, apis, descriptorName" --> U["navigateur : résolution"]
```

## Références

- Forme `[<kind>:][<namespace>/]<name>`, alphabet `[A-Za-z0-9._-]`,
  63 caractères par partie ; kinds `component`, `resource`, `api`, sans
  casse. `dependsOn` vaut `component` par défaut, les deux autres `api`.
- Le `namespace` est la team ; absent ou `default`, c'est la team qui
  déclare. Une `resource` n'a pas de team.
- Une clé qui n'est pas une liste est ignorée, un élément invalide écarté :
  avertissement `RelationInvalid`. Au-delà de 32 : `RelationsTruncated`.
  Le descripteur n'est jamais refusé pour une relation. Forge injoignable :
  relations et avertissements gardés.

## Résolution (navigateur, `ui/src/relations.ts`)

Contre les listes déjà lues par la session, sans requête de plus :

| Référence | Mène à |
| --- | --- |
| `component:<team>/<nom>` | le projet de cette team dont l'objet **ou** le `metadata.name` porte ce nom (sans casse) |
| `resource:<nom>` | la brique de ce nom (les pages déjà lues ; 5 au plus sur la page Graphe) |
| `api:<team>/<nom>` | chaque projet de cette team qui la fournit (`providesApis` ou un `kind: API`) |

Sinon : la référence écrite, « non résolue », et la même aide pour un
projet absent ou illisible (T1). « Utilisé par » nomme le déclarant
`team/nom`, jamais son titre (T2).

Les facettes (`facets` de la liste, phase 2) sont des liens connus du
cluster : une par source, vers la brique de ce nom (`argocd`, `angos`…)
si elle est lisible, sinon vers un nœud au nom de la source. Elles
apparaissent aussi sous « Utilise » (« déployé par », « a des objets
dans »).

## Pages Graphe (RFC 0015)

- **Vue d'ensemble** `/graphe[?par=system][&groupe=<g>][&vue=tableau]` :
  un nœud par team (ou par `system`, `ProjectSummary.system`), plus les
  briques touchées ; une arête par paire et par nature, étiquetée par le
  nombre de relations résumées ; les relations internes à un groupe sont
  écrites sur le nœud. Un groupe ouvre son tableau, une brique sa vue
  centrée. Les projets sans `system` forment le groupe « Sans système ».
  `?team=` (RFC 0014) reste lu comme un groupe par team.
- **Vue centrée** `/graphe/<ns>/<nom>` ou `/graphe/briques/<ns>/<nom>`,
  `?profondeur=2` : qui l'utilise à gauche, ce qu'il utilise à droite,
  `MAX_SIDE = 24` nœuds par colonne puis « et N autres » vers le tableau.
  Un voisin recentre, le centre ouvre sa fiche ; la fiche mène ici
  (« Voir le graphe »). Un centre absent ou illisible donne le même panneau,
  sans requête (T3).
- `ui/src/graph.ts` (`overview`, `ego`, `rowsOf`) est pur ;
  `GraphPage.vue`, `EgoGraph.vue` et `RelationsTable.vue` (la vue Tableau,
  complète) dessinent. `layout.ts` range encore la vue d'ensemble.
- Les adresses sont réelles (RFC 0015 phase 2) : `portal-http` sert
  `index.html` pour toute adresse hors `/api`, `/auth`, `/scalar` et
  `/assets` (404 là-dessous), `ui/src/navigation.ts` déplace sans recharger
  et réécrit les anciens liens `#/…`.
- Passer d'une vue à l'autre ne relit rien ; le focus va au contenu quand
  le centre change ou que le lien cliqué disparaît.

## Relations des briques (RFC 0016 phase 1)

- Une brique déclare ce qu'elle utilise par l'annotation
  `catalog.weebo.io/depends-on` de son Application Argo CD :
  `"dex, resource:traefik, component:weebo/weebodevimage"` (`resource` par
  défaut, 32 au plus). L'opérateur la lit avec les droits qu'il a déjà et
  l'écrit dans `Resource.spec.relations` ; les références écartées vont dans
  `spec.relationWarnings` (la status de la brique est à la passe Build), et
  la fiche de la brique les montre parmi ses avertissements.
- `GET /api/v1/resources` rend `relations` par brique ; `relations.ts`
  résout projets **et** briques comme déclarants. La fiche d'une brique a
  « Utilise » / « Utilisé par » (`RelatedUses.vue`, partagé avec la fiche
  d'un projet) et « Voir le graphe ».
- Une référence `component:` d'une brique doit nommer sa team : une brique
  n'en a pas.

## Les workspaces dans le graphe (RFC 0016 phase 2)

- Seulement les workspaces de la personne, lus avec son jeton
  (`GET /api/v1/me/workspaces`), et seulement quand le tableau de bord est
  allumé : aucun graphe ne montre ceux d'une autre.
- Trois liens par workspace, en pointillé (connus, pas déclarés) :
  **hébergé par** `features.dashboard.host_brick` (chart
  `portal.dashboard.hostBrick`), **image** vers le projet dont une facette
  `angos` porte le dépôt de l'image du premier conteneur du devfile
  (`Workspace.image`, sans étiquette ni condensat), **miroir de paquets**
  vers `mirror_brick` quand le namespace porte une ConfigMap montée par le
  durcissement (`hardening.weebo.io/managed-by=weebo-si-operator` et
  `controller.devfile.io/mount-to-devworkspace=true`, `limit=1`, présence
  seule ; sans le droit : pas de lien).
- Vue d'ensemble : un groupe « Mes workspaces » ; vue centrée :
  `/graphe/workspaces/<nom>` ; la fiche d'un workspace a « Voir le graphe »,
  celle d'une brique liste les workspaces parmi « Utilisé par ».

## Compatibilité

`RelationType`, `RelationKind` et `TechSource` ont une valeur `Unknown`
(`#[serde(other)]`) : une valeur écrite par un opérateur plus récent ne
fait plus échouer la liste typée. Le CRD régénéré (`task crdgen`) doit être
appliqué avant le chart : Helm ne met pas `crds/` à jour. Au démarrage,
l'opérateur lit son CRD (`get` par nom) et journalise un avertissement
s'il ne connaît pas `status.relations`.
