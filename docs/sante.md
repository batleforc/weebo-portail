# La santé de base (lot 3, RFC 0008 phase 1)

Ce que le lot 3 ajoute aux lots 0 à 2 : les Applications Argo CD d'un
projet (ses facettes), le contrôle `argocd` qui en est tiré, la fiche en
onglets, et la page « à faire » d'une team.

## Ce qui tourne

```mermaid
flowchart LR
    A["Applications Argo CD"] -- "une liste par passe" --> O["catalog-operator"]
    O -- "Resource (lot 1)" --> P["catalog-public / unclaimed"]
    O -- "status.facets, checks, summary" --> C["Component (team-x)"]
    W["portal"] -- "jeton de l'utilisateur :<br/>list team-x" --> C
```

- **Une seule liste des Applications par passe**, partagée entre les briques
  (lot 1) et les projets. Si elle échoue, les facettes et les contrôles des
  projets gardent leur dernier état, et le battement `argocd` ne bouge plus.
- **Une Application appartient à un projet** (RFC 0007 §4.2, « Facettes ») :
  - par l'URL de dépôt (`spec.source.repoURL`, `spec.sources[].repoURL`,
    16 au plus) égale, une fois normalisée (`hôte/owner/dépôt`, minuscules,
    sans schéma, port, utilisateur ni `.git`), à l'URL d'un emplacement
    **confirmé** du projet ;
  - ou par le label `catalog.weebo.io/component: <namespace>.<nom>`, accepté
    seulement depuis un namespace sans team (la plateforme, `argocd`) ou
    celui de la team du projet, jamais depuis un namespace de workspace.
- **Seul un projet confirmé** (descripteur lu) a des facettes et des
  contrôles. Un projet refusé n'en a aucun : sa condition `Ready` dit tout.
- **Contrôle `argocd`** (onglet Déploiement), la pire des Applications du
  projet :

  | Application | Valeur | Raison |
  | --- | --- | --- |
  | santé `Degraded` | `Todo` (à faire) | `Degraded` |
  | synchro `OutOfSync` | `Watch` (à surveiller) | `OutOfSync` |
  | `Synced` et `Healthy` | `Ok` (bon) | `SyncedHealthy` |
  | autre chose (`Progressing`, `Missing`, rien) | `Unknown` (inconnu) | `NoAnswer` |

  Sans Application, pas de contrôle. Le message (anglais) nomme les
  Applications au pire état, huit au plus, puis `(and N more)`.
- **Écrit dans `Component.status`** : `facets` (32 au plus, triées par nom),
  `checks` (32 au plus), `summary` (`todo`, `watch`, `ok`), d'où les colonnes
  `Todo`, `Watch`, `Ok` de `kubectl get component`. Le `status` n'est écrit
  que s'il change.
- **Portail.**
  - `GET /api/v1/components/{namespace}/{name}` rend en plus `deployments`
    (les Applications, lien `https://` seulement) et `checks`.
  - `GET /api/v1/teams/{team}/todo` liste `team-<team>` **avec le jeton de
    l'appelant** (une page de 100, `truncated` au-delà) et rend les projets
    prêts qui ont un contrôle à faire ou à surveiller, ceux qui ont quelque
    chose à faire d'abord. Un refus de l'apiserver donne `404` : la page
    n'existe pas pour qui n'est pas de la team. Un nom qui n'est pas un
    label DNS de 58 caractères au plus donne `400`.
- **Pages.**
  - Fiche : une ligne « Santé » (`1 à faire · 0 à surveiller · 0 bon`,
    les inconnus à part, « sans réponse »), des onglets en liens
    (`/projets/<ns>/<nom>` pour Code, `…/deploiement` pour Déploiement ;
    changer d'onglet ne relit pas l'API), le lien vers la page « à faire »
    de la team.
  - Déploiement : le tableau des Applications et les contrôles (motif, mot
    et teinte ; « Inconnu » en mot seul ; la phrase et le geste viennent du
    portail, d'après le nom et la raison).
  - `/teams/<team>/a-faire` : les projets et leurs contrôles, un lien vers
    l'onglet Déploiement de chacun ; « Rien à faire pour la team « x ». »
    quand c'est vide.

## Tests : menaces et « fini quand »

| Ligne | Test |
| --- | --- |
| Fini quand (motivation 1 de la RFC 0007) | `portal-http/tests/todo.rs` : envtest, l'Application `che-user-batleforc-test` `OutOfSync`/`Degraded` rattachée par label, lue par l'opérateur avec son compte ; la page « à faire » de `weebo` la montre, vue par `max` ; `ProjectsPage.test.ts` (rendu de la page) |
| T13 (RFC 0008) | `application` `a_status_is_bounded_and_written_once_for_two_identical_passes` (65 Applications → 32 facettes, une seule écriture pour deux passes) ; `domain` `facets_and_message_are_bounded` ; `todo.rs` (même `resourceVersion` après une seconde passe) ; CRD : `maxItems: 32`, `maxLength` |
| T9 (RFC 0008, page « à faire ») | `todo.rs` : `mobile-test` demande la page de `weebo` → `404`, et son propre client reçoit `403` sur la liste |
| T12 / rattachement | `domain` `the_label_ties_only_from_an_allowed_namespace`, `an_application_of_a_confirmed_location_is_a_facet` ; `application` `the_argocd_check_follows_the_applications_of_confirmed_projects` (namespace de workspace refusé, projet refusé sans contrôle, liste en échec → dernier état) |
| Table du contrôle | `domain` `the_check_is_the_worst_application` |
| T9 (liens) | `portal-http` `only_https_links_leave_the_api` (lien d'Application `javascript:` retiré) ; `ProjectsPage.test.ts` |

## Écarts avec la RFC

- **Facettes Argo CD seulement** : les autres briques (angos, BatleHub,
  Authentik) viennent avec leurs sources (phases 3 et 4 de la RFC 0007).
- **Une `Application` rattachée à un projet reste aussi un `Resource`**
  (la RFC 0007 dit « facette, pas `Resource` ») : inchangé depuis le lot 1,
  à trancher quand la page Briques montrera les projets.
- **Pas de `CheckProvider` ni de `StatusWriter::for_tab`** (§5.1) : un seul
  contrôle, écrit dans le `Component`. L'invariant arrive avec le premier
  contrôle d'un onglet sensible (`ci`, phase 3).
- **Le namespace d'une team est `team-<nom>`** (convention de
  `catalog-teams` dans weebo-si) : la route `todo` ne lit pas l'index pour
  le retrouver.
- **`weebo_catalog_checks{check,value}`** (§10.1) depuis le 2026-12-03 :
  les contrôles du `Component` seulement, jamais ceux du Build.
- **L'heure de lecture** : la fiche n'affiche
  pas encore la date de lecture de la forge ; la page « à faire » montre
  le battement de l'index en pied de page.
- **Raisons** : `NoAnswer` et `SyncedHealthy` ne sont pas nommées par la
  RFC, qui ne fixe que `Degraded` et `OutOfSync`.

## Au réveil

1. Poser `catalog.weebo.io/component: team-weebo.<projet>` sur les
   Applications qui déploient un projet sans pointer son dépôt Forgejo
   (le `repoURL` GitHub d'un miroir ne correspond pas à l'emplacement
   Forgejo confirmé), ou déclarer l'emplacement GitHub (lot 5).
2. Ouvrir `/teams/weebo/a-faire` dans le portail et y voir l'Application
   dégradée, puis `kubectl get component -n team-weebo` (colonnes `Todo`,
   `Watch`, `Ok`).
