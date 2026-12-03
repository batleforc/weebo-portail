# Les autres briques (lot 10, RFC 0007 phase 4)

Ce que le lot 10 ajoute : les sources `angos`, `batlehub` et `authentik`
de l'opérateur, leurs CR en facettes des projets, le contrôle `objects` de
la RFC 0008 (onglet Déploiement), les labels dans les charts de weebo-si et
la page du User Guide « Décrire son projet ».

## Ce qui tourne

```mermaid
flowchart LR
    A["AngosRepository<br/>BatleHubNamespaceClaim<br/>AuthentikApplication"] -- "list, compte de l'opérateur" --> O["catalog-operator"]
    O -- "status.facets, contrôle objects" --> C["Component (team-x)"]
    W["portal"] -- "jeton de l'utilisateur" --> C
```

- **Une source par flag** : `[features.angos]`, `[features.batlehub]`,
  `[features.authentik]` (`enabled = true`), absentes = éteintes. Chacune
  liste son kind (`v1alpha1`) dans tout le cluster, une fois par passe,
  pages de 500, 5 000 objets au plus. Une source qui a listé bat dans
  `catalog-index` (`angos`, `batlehub`, `authentik`). Elles ne servent
  qu'aux projets : sans forge, rien n'est lu.
- **Rattachement par label seulement** : `catalog.weebo.io/component:
  <namespace>.<projet>` (317 caractères au plus), accepté depuis le
  namespace de la team du projet ou un namespace sans team ; jamais depuis
  une autre team ni un namespace de workspace (T12). Ces CR n'ont pas d'URL
  de dépôt à comparer. Seul un projet confirmé a des facettes.
- **Facette** : `source` (`angos`…), nom (`<ns>/<nom>` hors du namespace
  du projet), `health` tiré de la condition `Ready` du kit : `True` →
  `Ready`, `False` → `Failed`, autre ou absente → `Unknown`. Pas de `sync`,
  pas de lien.
- **Contrôle `objects`** (onglet Déploiement, `StatusWriter::for_tab`) :
  un objet `Failed` → « à faire » (raison `Failed`), un `Unknown` → « à
  surveiller » (`Unknown`), tous `Ready` → bon (`Ready`). Pas d'objet, pas
  de contrôle. Message : huit objets au plus puis `(and N more)`.
- **Liste en échec** : les facettes de cette source gardent leur dernier
  état (comme Argo CD) ; une source éteinte retire les siennes.
- **Portail** : rien de nouveau côté API (`deployments[].source` était déjà
  une chaîne) ; l'onglet Déploiement s'appelle « Briques du projet » et
  gagne une colonne « Brique » (« pas de Sync » hors Argo CD) ; le
  contrôle `objects` a sa phrase ; la page Projets vide renvoie vers
  « Décrire son projet ».

## Droits (chart)

| Value | Règle ajoutée au `ClusterRole catalog-operator` |
| --- | --- |
| `operator.angos.enabled` | `get/list/watch` `angosrepositories.angos.weebo.io` |
| `operator.batlehub.enabled` | `get/list/watch` `batlehubnamespaceclaims.batlehub.weebo.io` |
| `operator.authentik.enabled` | `get/list/watch` `authentikapplications.authentik.weebo.io` |

Éteintes par défaut, et la règle n'est rendue qu'allumée. Aucun `Secret`,
aucune sortie réseau. `assert-render.sh` refuse désormais toute règle du
`ClusterRole catalog-operator` hors `catalog.weebo.io` qui ne serait pas
`get/list/watch` (fixture : 27 violations). Le portail n'a toujours aucun
droit. `catalog-operator-grants` borne déjà ce que l'opérateur pourrait
distribuer : ces lectures ne sont pas redistribuables.

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| T12 (RFC 0007) | `domain` `objects::the_label_ties_only_from_an_allowed_namespace` ; `application` `the_objects_check_follows_the_tied_crs` (team-mobile et dev-ws-max refusés) ; envtest `portal-http/tests/objects.rs` (un `BatleHubNamespaceClaim` de `team-mobile` et un de `dev-ws-max` labellisés pour `weebo` ne sont pas rattachés) |
| Droits minimaux | `objects.rs` : sources éteintes, l'opérateur usurpé reçoit `403` sur la liste des trois kinds ; allumées, il les liste et reçoit `403` sur un `patch` ; `assert-render.sh` (rendu par défaut et `values-forges.yaml`) |
| Contrôle `objects` | `domain` `the_check_is_the_worst_object` ; `objects.rs` (raison `Failed`, vu par `max` dans la fiche) ; `ProjectsPage.test.ts` |
| T13 | `domain` `objects::facets_and_message_are_bounded` (40 objets → 32 facettes) |
| T7 (entrée non fiable) | `domain` `an_object_is_bounded` ; cible de fuzz `brick_object` : 60 s, 5 060 882 exécutions, aucun plantage |
| Config | `operator` `the_brick_sources_are_off_unless_enabled` |

La phase 4 ne cite aucune observation de §6.P.

## Écarts avec la RFC

- **CRD réduites pour envtest** (`crates/testkit/fixtures/crd/*.weebo.io.yaml`) :
  groupe, kind, pluriel, noms courts, `v1alpha1`, sous-ressource `status`,
  `status.conditions` typé comme en amont, clés requises de `spec`
  gardées ; le reste de `spec` non vérifié, pas de colonnes d'affichage.
- **Pas de colonne `angos` dans la liste des projets** (maquette §4.5 de
  la RFC 0007) : la liste a été redessinée par la RFC 0013 (maquettes
  validées le 2026-11-30), dont la colonne Déploiement porte le contrôle
  `objects`, donc l'état angos ; une colonne par brique n'y revient pas.
  La fiche montre les briques.
- **Pas de lien** vers angos, BatleHub ou Authentik dans la facette : aucune
  URL d'interface n'est configurée pour ces briques.
- Ces CR ne deviennent pas des `Resource` : la RFC n'en fait que des
  facettes.
- `Source` gagne trois valeurs : le schéma de `Resource.spec.source` les
  accepte aussi (inutilisées).
- **La page du User Guide vit dans weebo-si**
  (`0.docs/content/docs/user-guide/decrire-son-projet.mdx`), là où la
  maquette « Projets — vide » la nomme (`docs/user-guide/decrire-son-projet`).

## Au réveil

1. Poser `catalogComponent: team-<team>.<projet>` sur les dépôts angos,
   claims BatleHub ou applications Authentik qui appartiennent à un projet
   déclaré (aucun n'est posé : aucun CR n'appartient aujourd'hui à
   `weebodevimage` sans ambiguïté).
2. Allumer `operator.angos/batlehub/authentik.enabled` dans
   `weebo-si/2.argo/helm/portal/values.yaml`, puis voir la fiche
   (onglet Déploiement) et `kubectl get component -n team-weebo -o yaml`.
3. Publier la page « Décrire son projet » (docs de weebo-si).
