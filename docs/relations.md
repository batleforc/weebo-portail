# Relations entre composants (RFC 0014 phase 1)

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
| `resource:<nom>` | la brique de ce nom (première page de `/api/v1/resources` seulement en phase 1) |
| `api:<team>/<nom>` | chaque projet de cette team qui la fournit (`providesApis` ou un `kind: API`) |

Sinon : la référence écrite, « non résolue », et la même aide pour un
projet absent ou illisible (T1). « Utilisé par » nomme le déclarant
`team/nom`, jamais son titre (T2).

## Compatibilité

`RelationType`, `RelationKind` et `TechSource` ont une valeur `Unknown`
(`#[serde(other)]`) : une valeur écrite par un opérateur plus récent ne
fait plus échouer la liste typée. Le CRD régénéré (`task crdgen`) doit être
appliqué avant le chart : Helm ne met pas `crds/` à jour. Au démarrage,
l'opérateur lit son CRD (`get` par nom) et journalise un avertissement
s'il ne connaît pas `status.relations`.
