# Mes workspaces (lot 4, RFC 0009 phases 1 et 2)

Ce que le lot 4 ajoute aux lots 0 à 3 : la page d'accueil « Mes
workspaces » et la fiche d'un workspace, lues **avec le jeton de
l'utilisateur** dans son propre namespace de workspace. Rien n'est demandé
à l'opérateur, aucun droit n'est donné au portail.

## Ce qui tourne

```mermaid
flowchart LR
    B["navigateur"] -- "cookie __Host-portal" --> W["portal"]
    W -- "jeton de l'utilisateur :<br/>list devworkspaces, list events" --> NS["dev-ws-&lt;preferred_username&gt;"]
    B -. "bouton (lien)" .-> C["Che (che_url)"]
```

- **Namespace.** `workspace_namespace` (`dev-ws-{username}`), où
  `{username}` est la revendication `preferred_username` du jeton Dex
  (désormais lue par `portal-auth`, champ `Viewer::username`). Un nom qui ne
  donne pas un label DNS de 63 caractères au plus donne un bloc vide, **sans
  appel** (§7.3). Aucune route ne prend de namespace.
- **Deux lectures** (`relay::WorkspaceClient`, client distinct de celui du
  catalogue) : `list_devworkspaces` (une page de 100) et `list_events` (une
  page de 250, dont on garde les 50 plus récents). Lancées ensemble ; un
  refus de l'apiserver vaut « rien » (l'utilisateur sans namespace voit un
  bloc vide avec le lien vers Che), une autre erreur arrête la page.
- **Domaine** (`portal-http/src/dashboard.rs`, sans E/S) :
  - état depuis `status.phase` (`Running`, `Starting`, `Stopping` /
    `Terminating`, `Stopped`, `Failed` / `Failing`, sinon inconnu) ; « depuis
    quand » = le plus récent des `lastTransitionTime` des conditions et de
    l'annotation `che.eclipse.org/last-updated-timestamp` ;
  - contrôles personnels, jamais écrits nulle part :

    | Contrôle | Valeur | Raison |
    | --- | --- | --- |
    | `workspace-failed` | à faire si `Failed`/`Failing`, sinon bon | `Failed`, `NotFailed` |
    | `workspace-dormant` | à surveiller si arrêté depuis plus de `dormant_after` ; inconnu si arrêté sans date ; sinon bon | `Dormant`, `NoDate`, `Recent`, `NotStopped` |
    | `workspace-contract` | à faire si `hardening.weebo.io/devfile-contract: outdated`, bon si `current`, inconnu sinon | `Outdated`, `Current`, `Unknown`, `NotWritten` |

  - diagnostic `volume-mount-failed` : le littéral `FailedMount` dans le
    message du `DevWorkspace`, sinon dans la raison ou le message d'un
    événement d'un de ses pods (nom égal à `status.devworkspaceId` ou qui
    commence par `<id>-`). Le texte brut où il a été trouvé est renvoyé ;
  - ce que le devfile demande : `spec.template.attributes`
    `hardening.weebo.io/network-profiles` et `hardening.weebo.io/team-tools`
    (chaîne `a,b` ou liste), et l'attribut `hardening.weebo.io/access` des
    endpoints ; 32 clés au plus par liste ;
  - ce que le hardening a écrit, tel quel : `devfile-contract-reason`,
    `dwoc-pin`, `image-rewrite` ;
  - le bouton : `status.mainUrl` si le workspace est `Running` **et** que
    l'URL est en `https://` sur l'hôte exact de `che_url` ; sinon
    `{che_url}/dashboard/#/ide/{namespace}/{nom}`.
- **Routes** (tag `dashboard`) : `GET /api/v1/me/workspaces` et
  `GET /api/v1/me/workspaces/{name}` (nom DNS sinon `400`, absent ou d'un
  autre `404`). `404` aussi quand le flag est éteint. `GET /api/v1/me`
  gagne `dashboard: bool`.
- **Pages.** L'accueil (`/`) devient « Mes workspaces » quand le flag est
  allumé (sinon il reste les Briques, `/briques` aussi) : une ligne par
  workspace, état en motif + mot + teinte, depuis quand, bouton « Ouvrir » /
  « Démarrer » (libellé complet : « Démarrer weebo-si dans Che (nouvel
  onglet) »), la phrase du diagnostic et ce qui est à faire ou à surveiller.
  La fiche (`/workspaces/<nom>`) : la phrase et le geste du diagnostic
  **au-dessus** du message brut (bloc `pre` atteignable au clavier), les
  notes de la plateforme, ce que le devfile demande, les contrôles, les
  événements récents de ses pods. Les phrases sont dans `ui/src/messages.ts`.
  Aucun rafraîchissement automatique.

## Configuration

| Où | Clé | Défaut |
| --- | --- | --- |
| TOML portail | `[features.dashboard]` `enabled`, `workspace_namespace`, `che_url`, `dormant_after`, `volume_watch`, `log_tail_lines` | section absente : éteint |
| chart | `portal.dashboard.{enabled,workspaceNamespace,cheUrl,dormantAfter,volumeWatch,logTailLines}` | `false`, `dev-ws-{username}`, `https://cde.dev.weebo.poc`, `30d`, `0.85`, `200` |

Refusé au démarrage (§4.3) : `workspace_namespace` sans `{username}`,
`che_url` hors `https://` (ou sans hôte, ou avec `@`, `?`, `#`),
`log_tail_lines` hors 1..1000, `volume_watch` hors ]0, 1], `dormant_after`
illisible ou nul. La section est vérifiée même avec `enabled = false`.
`volume_watch` et `log_tail_lines` ne servent qu'aux lots 8 et 9.

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| §6.P.1 | `portal-http/tests/workspaces.rs` : le portail montre les mêmes noms et `phase` que le client de `max` liste dans `dev-ws-max` |
| §6.P.2 | `workspaces.rs` (envtest) et `dashboard` `a_failed_mount_message_is_diagnosed_and_kept_raw` : message enregistré `tests/fixtures/failed-mount-message.txt` → `volume-mount-failed`, message brut inchangé ; `a_failed_mount_event_of_its_own_pods_is_diagnosed` ; `WorkspacesPage.test.ts` (phrase avant le message) |
| §6.P.5 | `workspaces.rs` : workspace arrêté → `…/dashboard/#/ide/dev-ws-max/weebo-si`, et les `resourceVersion` de tous les `DevWorkspace` sont inchangés après les lectures du portail |
| §6.P.6, T1, T10 | `workspaces.rs` : `mobile-test` demande le workspace de `max` → `404`, ni `FailedMount` ni `pvc-` dans la réponse ; son propre client reçoit `403` sur `dev-ws-max` ; `workspaces_reads.rs` : seules des requêtes vers `dev-ws-max`, même avec `?namespace=` ; nom non DNS → `400` ; un username invalide → aucune requête |
| §6.P.7 | `workspaces.rs` : `SubjectAccessReview` du compte `portal` pour `get pods/log` (tous namespaces, `dev-ws-*`, `portal`) et `list devworkspaces` → refusé, alors que `max` peut lire ses logs |
| T4 | `workspaces_reads.rs` : un apiserver enregistreur ; toutes les requêtes sont des `GET` vers `devworkspaces` ou `events` ; flag éteint → aucune requête ; doctest `compile_fail` (client interne inaccessible) ; `workspaces.rs` : le jeton de `max` peut `patch devworkspaces`, le portail ne l'a pas fait |
| T6 | `dashboard` `a_hostile_message_is_returned_as_text_and_triggers_nothing` ; `workspaces.rs` (message hostile renvoyé tel quel) ; `WorkspacesPage.test.ts` : `<script>`, `<img onerror>` dans le message, un événement et `dwoc-pin` → texte échappé, aucun élément créé |
| T8 | `dashboard` `the_button_never_leaves_che` (autre hôte, `http://`, suffixe, `@`, requête, `javascript:`, `//`) ; `workspaces.rs` (`mainUrl` `https://evil.example/` → page de Che) |
| §4.3 | `config` `the_dashboard_refuses_what_section_4_3_lists` ; `tests/chart_config.rs` (rendu du chart : éteint par défaut, allumé parse, valeurs refusées) |

**Envtest.** La CRD `DevWorkspace` est une **copie réduite** :
`crates/testkit/fixtures/crd/devworkspaces.workspace.devfile.io.yaml`,
version `v1alpha2` seule, sous-ressource `status`, champs de `status`
typés comme en amont, `spec.template` non validé. La CRD amont
(`devfile/devworkspace-operator`, `deploy/templates/crd`) sert aussi
`v1alpha1` et valide tout le devfile. `testkit::world::workspaces` ajoute
`dev-ws-mobile-test` et, dans chaque namespace de workspace, un
`RoleBinding` vers un rôle aussi large que celui de Che (R1 : `patch
devworkspaces`, `delete pods`, lecture des `secrets` et des logs). Les
identités par utilisateur sont usurpées **dans testkit seulement**.

## Écarts avec la RFC

- **Deux lectures sur cinq** au lot 4 : `get_usage` (CRD `WorkspaceUsage`,
  lot 8, voir [volumes-et-quotas.md](volumes-et-quotas.md)),
  `list_workspace_pods` et `tail_init_log` (« Vérifier le clone », lot 9,
  voir [verifier-le-clone.md](verifier-le-clone.md)) sont arrivées avec les
  contrôles qui les gardent (T5, T7, T9).
- **Modules, pas crates** : `portal-dashboard` et
  `portal-workspaces-adapters` (§6.1) sont `portal-http/src/dashboard.rs` et
  `relay::WorkspaceClient`, comme les lots précédents gardent tout le
  portail dans `portal-http`.
- **Pas de `/api/v1/me/dashboard`** : un seul bloc existe ; l'accueil lit
  `/api/v1/me/workspaces`. La route des trois blocs vient avec les blocs 2
  et 3 (lot 7). Pas de page « tout voir » séparée : l'accueil est la liste.
- **Le détail relit la liste** (`list_devworkspaces` puis le nom) plutôt
  qu'un `get` : c'est l'une des cinq lectures nommées.
- **Motif en sous-chaîne littérale** (`FailedMount`), pas en expression
  régulière : aucune dépendance `regex` ajoutée.
- **Rattachement d'un événement** par le nom de l'objet (`<devworkspaceId>`
  ou `<devworkspaceId>-…`) : la RFC ne dit pas comment un événement du
  namespace est attribué à un workspace.
- **Métriques** `weebo_portal_diagnostics_total{diagnostic}` et
  `weebo_portal_log_reads_total{status}` (§10.1) depuis le 2026-12-03 :
  elles comptent « Vérifier le clone » ; un diagnostic tiré du message ou
  des événements d'un workspace n'est pas compté.
- **Adresse du dépôt d'un workspace** (« un workspace sur un dépôt que je
  ne peux pas lire ») : sert au bloc « À faire sur mes projets », lot 7, et
  s'affiche en texte sous le nom du workspace dans « Mes workspaces »
  (`Workspace.repos`, `host/owner/repo`, sans identifiants) depuis le
  2026-12-03. Jamais un lien, même vers un projet lisible : rien ne relie
  encore un workspace à une fiche (RFC 0013 §18).

## Hypothèses prises (faits « à confirmer »)

- §15.1 : le préfixe `/dashboard/` devant `#/ide/…` est gardé tel que la RFC
  l'écrit, non sondé.
- §15.4 : la version du DevWorkspace Operator n'est pas comparée ; la CRD de
  test suit `v1alpha2` lue en amont.
- `preferred_username` : supposé envoyé par Dex avec le scope `profile`
  (déjà demandé). Absent → bloc vide, aucun appel. Il n'est ni mis en
  minuscules ni transformé : un nom qui ne fait pas un label DNS ne lit rien.
- Valeurs de `devfile-contract` autres que `current`/`outdated` → inconnu,
  jamais « bon ».

## Au réveil

1. Allumer `portal.dashboard.enabled: true` dans les valeurs de
   `2.argo/helm/portal` (weebo-si), vérifier `cheUrl`.
2. Vérifier qu'un jeton Dex du client `portal` porte `preferred_username`
   et qu'il vaut le nom Che (`dev-ws-<nom>` existe).
3. Jouer les observations 1, 2, 5, 6 et 7 de §6.P (`kubectl get dw -n
   dev-ws-<moi>`, le workspace `weebodevimagekubedock`, un workspace arrêté
   et `kubectl get dw -w`, l'URL du workspace d'un autre, `kubectl auth
   can-i get pods/log -A --as=system:serviceaccount:portal:portal`).
4. Confirmer le préfixe `/dashboard/` de Che (§15.1).
