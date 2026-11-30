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

## Page Graphe (`#/graphe[?vue=tableau][&team=<team>]`)

- `ui/src/graph.ts` choisit les nœuds (projets qui touchent quelque chose,
  briques et sources touchées), compte les projets sans relation et
  donne les lignes de la vue Tableau ; le filtre Team garde les nœuds de
  la team et leurs voisins directs.
- `ui/src/layout.ts` range (§5.3) : boucles retirées, cycles cassés par un
  parcours itératif (arête dessinée à l'envers, en pointillé), rangs de
  Kahn (12 au plus), un passage de barycentre. Testé à 200 nœuds en moins
  de 100 ms (T10).
- `GraphPage.vue` dessine en SVG (nœuds = liens nommés, au clavier par
  rang) et liste les références non résolues ; la vue Tableau est la
  représentation complète, et la seule au-delà de 150 nœuds. Changer de
  vue ou de team ne relit rien.

## Compatibilité

`RelationType`, `RelationKind` et `TechSource` ont une valeur `Unknown`
(`#[serde(other)]`) : une valeur écrite par un opérateur plus récent ne
fait plus échouer la liste typée. Le CRD régénéré (`task crdgen`) doit être
appliqué avant le chart : Helm ne met pas `crds/` à jour. Au démarrage,
l'opérateur lit son CRD (`get` par nom) et journalise un avertissement
s'il ne connaît pas `status.relations`.
