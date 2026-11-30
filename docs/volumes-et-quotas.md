# Volumes et quotas (lot 8, RFC 0009 phase 3)

Ce que le lot 8 ajoute aux lots 0 à 7 : la CRD `WorkspaceUsage`, la passe
de l'opérateur qui la remplit depuis les volumes Longhorn et les quotas, le
contrôle `workspace-volume`, et le remplissage et les quotas sur la page
« Mes workspaces ». Le droit de lire `WorkspaceUsage` est posé par le chart
`user-app` de weebo-si, pas par l'opérateur (décision V1).

## Ce qui tourne

```mermaid
flowchart LR
    L["volumes.longhorn.io<br/>(namespace longhorn)"] -- "list" --> O["catalog-operator<br/>(son compte)"]
    Q["ResourceQuota"] -- "list" --> O
    O -- "WorkspaceUsage usage<br/>(si changé)" --> NS["dev-ws-&lt;utilisateur&gt;"]
    O -- "battement longhorn" --> I["catalog-index"]
    U["user-app (weebo-si)"] -- "RoleBinding<br/>workspace-usage-reader" --> NS
    W["portal"] -- "jeton de l'utilisateur :<br/>get workspaceusages/usage, index" --> NS
```

- **`[features.workspace_usage]`** (opérateur) : `enabled`,
  `longhorn_namespace` (défaut `longhorn`). Chart :
  `operator.workspaceUsage.{enabled,longhornNamespace}`, éteint par défaut.
  Refusé au démarrage : un `longhorn_namespace` qui n'est pas un nom de
  namespace.
- **Passe** (`catalog_application::usage`, à chaque `resync`) : les
  namespaces labellisés `hardening.weebo.io/workspace-namespace: "true"`, les
  `Volume` Longhorn liés à un PVC (`spec.size`, `status.actualSize`,
  `status.kubernetesStatus.namespace` et `.pvcName`), les lignes des
  `ResourceQuota` (`status.hard` et `status.used`, telles quelles). Un
  `WorkspaceUsage` nommé `usage` par namespace de workspace, écrit seulement
  s'il change (V4) ; celui d'un namespace qui n'en est plus un est
  supprimé ; feature éteinte : tous sont supprimés à chaque passe (dont la
  première après le redémarrage). Les deux sources lues : battement
  `longhorn` dans l'index ; une source illisible : rien n'est écrit ni
  supprimé, le battement vieillit.
- **Analyse** (`catalog_domain::usage`, pure, cible de fuzz
  `longhorn_volume`) : un `Volume` est une entrée non fiable. Noms DNS
  (namespace 63, PVC 253), taille non nulle, octets en nombre ou en chaîne
  de 20 chiffres au plus, `actualSize` absent = volume ignoré (jamais lu
  comme vide). Quantités de quota : 64 caractères ASCII. 32 volumes et 32
  lignes de quota par objet. Pourcentage arrondi, saturé (au-delà de 100
  avec les instantanés) ; seuls la taille et le pourcentage sont écrits :
  les octets alloués bougent à chaque écriture du workspace et
  réécriraient l'objet à chaque passe (revue `eco-check`).
- **Battement** : `longhorn` date les `WorkspaceUsage`, pas le catalogue :
  il est hors de `updated_at` (pas de bandeau « périmé » pour un Longhorn
  muet). Feature éteinte, l'opérateur le **retire** de l'index
  (`CatalogPass::without_beat`), ce qui dit au portail « éteint » et non
  « en retard ».
- **Portail** : `WorkspaceClient::get_usage` (troisième des cinq lectures)
  et l'index, lus en parallèle avec la liste et les événements, avec le
  jeton de l'utilisateur. Trois états (`dashboard::Usage`) :

  | Index | `WorkspaceUsage` | État | Affiché |
  | --- | --- | --- | --- |
  | sans battement `longhorn` | — | éteint | rien, pas de `workspace-volume` |
  | battement de moins d'une heure | lu | connu | « volume ≈ 93 % », quotas |
  | battement plus vieux, index illisible, objet refusé ou absent | — | inconnu | « volume : inconnu », `workspace-volume` inconnu |

- **Volume d'un workspace** : le PVC `storage-<devworkspaceId>` (stockage
  par workspace), sinon `claim-devworkspace` (stockage commun) ; sinon
  inconnu.
- **`workspace-volume`** : à surveiller au-delà de `volume_watch` (strict,
  85 % n'est pas « au-delà » de 0,85), bon en dessous, inconnu sans lecture.
  Raisons `AlmostFull`, `Room`, `NoUsage`.
- **Pages** : sur l'accueil, « volume ≈ 93 % » (le `≈` est caché aux lecteurs
  d'écran, qui lisent « environ ») ou « volume : inconnu » ; sur la fiche,
  « Volume ≈ 93 % de 10 Gio » et « Quotas du namespace stockage 20 Gio / 100
  Gio · pods 0 / 20 ». Rien quand la source est éteinte.

## Droits (rendus par le chart)

| Objet | Changement |
| --- | --- |
| CRD `workspaceusages.catalog.weebo.io` (`status` en sous-ressource) | `task recu` |
| `ClusterRole catalog-operator` | + écrire `workspaceusages` et leur `status` (toujours : le balayage) ; + lire `resourcequotas` (feature allumée ; `volumes.longhorn.io` se lit par le `Role catalog-operator-volumes`, dans le seul namespace de Longhorn) ; toujours aucune règle sur `roles` ni `rolebindings` |
| `ValidatingAdmissionPolicy catalog-operator-workspace-usage` | l'opérateur n'écrit que l'objet `usage`, et seulement dans un namespace labellisé `hardening.weebo.io/workspace-namespace: "true"` ; il peut supprimer `usage` partout (balayage) ; échoue fermé, liée en `Deny` |
| `ClusterRole workspace-usage-reader` | `get`, `list` sur `workspaceusages` ; jamais liée par le chart ni par l'opérateur |

Le portail n'a toujours aucun droit. `assert-render.sh` vérifie les trois
lignes du bas (26 violations au self-test).

## Dans weebo-si (écrit, non commité, non appliqué)

- `2.helm/user-app/templates/dev-ns.yaml` : un `RoleBinding`
  `dev-ws-<username>-workspace-usage-reader` de `labsso:<e-mail>` vers
  `workspace-usage-reader`, dans `dev-ws-<username>`.
- `2.argo/helm/portal/values.yaml` : `operator.workspaceUsage` (éteint,
  `longhornNamespace: longhorn`).

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| T9 (droits), §6.P.10 | `testkit/tests/chart_rbac.rs` `the_operator_writes_only_its_kind_in_workspace_namespaces` : dans `dev-ws-max`, l'opérateur peut écrire `workspaceusages`, pas `get`/`list pods`, `get secrets`, `create`/`delete`/`patch rolebindings`, `create roles`, ni `configmaps`, `pods`, `devworkspaces`, `components`, `catalogbuilds`, `resourcequotas`, `namespaces` ; aucune écriture RBAC à l'échelle du cluster ; personne ne lit `workspaceusages` sans le `RoleBinding` de weebo-si |
| T9 (admission) | `chart_rbac.rs` `catalog_operator_workspace_usage_refuses_other_names_and_namespaces` : un autre nom que `usage`, ou `team-weebo`, refusés par la politique ; `usage` dans `dev-ws-max` admis |
| T9 (rendu) | `assert-render.sh` : `catalog-operator` sans `roles`/`rolebindings`, `workspace-usage-reader` en lecture seule et non liée, politique présente, fermée, liée |
| T9 (flag éteint puis redémarrage) | `adapters-outbound/tests/usage_pass.rs` (envtest : plus aucun `WorkspaceUsage`) ; `application` `off_every_usage_is_swept`, `a_retired_source_loses_its_beat` |
| §6.P.4 | `portal-http/tests/usage.rs` (envtest, identité usurpée dans testkit) : volume à 93 % → `workspace-volume` `watch`/`AlmostFull`, quotas sur la fiche ; `dashboard` `workspace_volume_watches_past_the_threshold_and_is_unknown_without_reading` ; `WorkspacesPage.test.ts` (« À surveiller : le volume est presque plein ») |
| Lecture par le propriétaire seul (T1) | `usage_pass.rs` : `max` lit son `usage`, `mobile-test` reçoit `403` ; `usage.rs` : rien de `max` dans la réponse de `mobile-test`, le compte `portal` ne lit aucun `WorkspaceUsage` |
| T4 | `workspaces_reads.rs` : des `GET` seulement, vers `devworkspaces`, `events`, `workspaceusages/usage` de `dev-ws-max`, et l'index |
| V4 | `usage_pass.rs` (mêmes `resourceVersion` après une seconde passe) ; `application` `written_on_change_only` |
| §4.3, §10.2 | `usage.rs` : battement de 61 min → inconnu ; sans battement → ni remplissage ni contrôle ; `catalog-api` `the_longhorn_beat_dates_the_volumes_not_the_catalog` |
| Entrée non fiable | `domain` `anything_unbound_unreadable_or_hostile_is_dropped` ; cible `longhorn_volume` (60 s, 4 532 563 exécutions, aucun plantage) |
| Config | `operator` `workspace_usage_is_closed_at_start`, `the_chart_renders_a_config_that_parses` |

**Envtest.** La CRD Longhorn est une **copie réduite** :
`crates/testkit/fixtures/crd/volumes.longhorn.io.yaml`, version `v1beta2`
seule, sous-ressource `status`, `spec.size` (chaîne),
`status.actualSize` (int64), `status.kubernetesStatus.{namespace,pvcName,pvName}`
typés comme en amont, le reste non validé. La CRD amont
(`longhorn/longhorn`, `chart/templates/crds.yaml`) sert aussi `v1beta1` et
type tous les champs. Envtest n'a pas de contrôleur de quota : `used` est
écrit à la main. `testkit::world::workspaces` pose le `RoleBinding` de
`user-app` dans chaque namespace de workspace.

## Écarts avec la RFC

- **Battement retiré feature éteinte, et hors de `updated_at`** : la RFC
  dit seulement que le battement date les `WorkspaceUsage` ; sans cela, un
  Longhorn muet lèverait le bandeau du catalogue, et une feature éteinte
  laisserait « inconnu » pour toujours.
- **« Sans `workspace_usage`, rien n'est affiché »** (§4.1) est lu par le
  portail dans l'index (pas de battement `longhorn`) ; un index illisible
  vaut « inconnu ».
- **Balayage à chaque passe**, pas seulement au démarrage (comme les
  `CatalogBuild` du lot 7).
- **Écriture à l'échelle du cluster bornée par l'admission** : le RBAC ne
  sait pas nommer « les namespaces de workspace » ; la politique
  `catalog-operator-workspace-usage` (non nommée par la RFC) les désigne par
  leur label.
- **Lignes de quota sans le nom du `ResourceQuota`** : deux quotas qui
  nomment la même ressource donnent deux lignes.
- **Deux appels par écriture** (l'objet puis son `status`), même quand
  l'objet existe déjà (`shortcut` assumé : une écriture n'a lieu que sur
  changement d'un pourcentage ou d'un quota). L'index est relu à chaque
  page (pas de cache côté portail, comme les lots précédents).
- **Pas de métrique** `catalog_workspace_usage_last_sync_seconds` (§10.1),
  comme les métriques des lots précédents ; pas de `watch` (passe
  périodique).
- **« Dormant, retient 10 Gio »** (maquette §4.5) : la taille n'est pas
  ajoutée à la phrase de `workspace-dormant` ; elle est sur la fiche.
- **« Vérifier le clone » mis en avant quand le volume dépasse
  `volume_watch`** : avec le bouton, lot 9.

## Hypothèses prises (faits « à confirmer »)

- Version Longhorn servie : `v1beta2` (la sonde [R4] ne dit pas la
  version) ; une autre version = source en erreur, pas de battement,
  remplissage inconnu.
- Noms des PVC du DevWorkspace Operator : `storage-<devworkspaceId>` et
  `claim-devworkspace` (lus dans son code, version déployée non comparée,
  §15.4).
- Un namespace de workspace porte `hardening.weebo.io/workspace-namespace:
  "true"` (posé par `user-app`) ; sans lui, ni `WorkspaceUsage` ni écriture
  admise.
- `actualSize` absent : volume ignoré (plutôt que 0 %).

## Au réveil

1. weebo-si : appliquer le `RoleBinding` de `2.helm/user-app` (il ne donne
   rien tant que la CRD n'existe pas), puis le chart `weebo-portail` (CRD,
   rôles, politique).
2. `operator.workspaceUsage.enabled: true` dans `2.argo/helm/portal`,
   vérifier `kubectl get volumes.longhorn.io -n longhorn` en `v1beta2`.
3. Observation 4 de §6.P (le volume de `weebo-dotfiles-che` à 93 % →
   « à surveiller »), observation 10 :
   `kubectl auth can-i --as=system:serviceaccount:portal:catalog-operator`
   `get pods`, `get secrets`, `create rolebindings`, `delete rolebindings`
   `-n dev-ws-<moi>` → `no`.
4. `kubectl get workspaceusage -A` : un `usage` par `dev-ws-*`, et
   `kubectl get workspaceusage -n dev-ws-<moi>` avec son propre
   kubeconfig.
