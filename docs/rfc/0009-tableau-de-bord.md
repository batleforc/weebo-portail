---
title: "RFC 0009 — Le tableau de bord : mes workspaces, mes projets, mes CI"
description: "La page d'accueil du portail : l'état de ses workspaces Che avec ce que le dashboard Che ne montre pas, ce qu'il y a à faire sur ses projets, les CI en échec, et un diagnostic des pannes lu dans les logs avec le jeton de l'utilisateur"
rfc: 0009
status: Accepted
authors: [batleforc]
created: 2026-11-29
updated: 2026-11-29
decided: 2026-11-29
brick: github.com/batleforc/weebo-portail, 2.argo/helm/portal, weebo-si-hardening (prérequis)
supersedes: []
superseded-by: []
---

# RFC 0009 — Le tableau de bord : mes workspaces, mes projets, mes CI

| Champ      | Valeur |
| ---------- | ------ |
| Statut     | Accepted (2026-11-29) |
| Court      | Tableau de bord utilisateur |
| Tranche    | Ce qu'un développeur voit en arrivant sur le portail, ce que le portail lit de ses workspaces et avec quelle identité, et comment une panne s'explique |
| Auteur     | Max Batleforc |
| Co-auteur  | Claude Fable 5.2 |
| Créée      | 2026-11-29 |
| Remplace   | — |
| Dépend de  | RFC 0007 (Accepted) phase 2 ; RFC 0008 (Accepted) phase 3 pour la santé et la CI ; un changement dans weebo-si-hardening (§13) |
| Touche     | dépôt `weebo-portail` (portail, opérateur de catalogue), `2.argo/helm/portal`, `0.docs` |
| Risque     | high (§7) |

> Document de référence (~8 000 mots avec le code) : §1 à §3 et §15 suffisent
> pour décider. **Revue finale le 2026-11-29** par six relecteurs : ses
> corrections sont listées en §15, « Revue finale » (V1 à V8). Écrite dans
> weebo-si et transmise au dépôt `weebo-portail`, comme les RFC 0007 et
> 0008.

> **Transmise à ce dépôt le 2026-11-29** (décision Q6 de la RFC 0007) : elle a
> été écrite dans weebo-si, et vit maintenant ici. Les chemins qui commencent
> par `0.docs/`, `0.task/`, `1.pulu-*/`, `2.argo/` ou `2.helm/` désignent le
> dépôt [weebo-si](https://github.com/batleforc/weebo-si) ; les autres
> dépôts cités sont nommés avec leur commit au §17.

---

## 1. Résumé

En arrivant sur `portal.weebo.poc`, un développeur voit **son** tableau de
bord, en trois blocs : ses workspaces Che, ce qu'il y a à faire sur ses
projets, et les CI en échec. Une page « Mes workspaces » donne le détail de
chacun, avec ce que le dashboard de Che ne montre pas : pourquoi il a échoué,
si son devfile suit le contrat de plateforme, ce qu'il demande, ses quotas,
depuis quand il dort et quelle place son volume retient.

Tout ce qui touche à un workspace est lu **avec le jeton de l'utilisateur**
(règle H14) : son identité a déjà le droit de lire ses pods et leurs logs
[R1]. C'est ce qui permet d'expliquer une panne dont la cause n'est écrite
que dans un log, comme un clone de projet qui échoue parce que le volume est
plein. Ce cas-là ne met même pas le workspace en échec : le conteneur de
clone journalise son erreur et se termine en succès [R7].

Le portail n'agit pas : un bouton ouvre l'IDE, ou la page de Che qui démarre
le workspace.

### Avant / après

```text
# aujourd'hui : « pourquoi mon workspace ne démarre pas ? »
dashboard Che          → « Failed »
kubectl get dw -o yaml → un message de 300 caractères
kubectl logs … -c project-clone → la vraie cause

# avec cette RFC
portal.weebo.poc
  Mes workspaces
    weebo-dotfiles-che   En marche   volume ≈ 93 %   [Vérifier le clone]
      ⚠ Le clone du projet a échoué : le volume est plein.
        → libérer de l'espace, ou demander un volume plus grand
```

```mermaid
flowchart LR
    U["développeur"] --> P["portail"]
    P -- "son jeton : DevWorkspace,<br/>pods, logs, quotas" --> NS["dev-ws-&lt;lui&gt;"]
    P -- "son jeton : Component,<br/>CatalogBuild" --> TN["team-&lt;sa team&gt;"]
    O["opérateur de catalogue"] -- "son compte : volumes Longhorn" --> L["longhorn"]
    O -- "WorkspaceUsage" --> NS
    P -. "lien" .-> C["Che"]
```

Le diagramme montre que le portail ne lit un workspace qu'avec le jeton de
son propriétaire, et que la seule donnée qu'un utilisateur ne peut pas lire
lui-même (le remplissage d'un volume) lui est apportée par l'opérateur, dans
son propre namespace.

---

## 2. Motivation

1. **Le dashboard de Che perd de l'information.** Il n'affiche pas les
   avertissements d'admission : « son backend les perd », dit la page du
   contrat de plateforme [R2]. Le verdict du hardening n'est lisible que par
   `kubectl` et `jq`.
2. **La cause d'un échec est illisible, ou ailleurs.** Le workspace
   `weebodevimagekubedock` est `Failed` avec « Detected unrecoverable event
   FailedMount 25 times: MountVolume.MountDevice failed for volume pvc-… »
   [R3]. Un clone qui échoue faute de place n'apparaît nulle part : le
   conteneur `project-clone` écrit l'erreur dans son log puis sort avec le
   code 0, et le workspace démarre sans le projet [R7].
3. **Un volume plein ne prévient pas.** Les deux volumes de workspace du
   cluster font 10 Gio ; l'un a 9,3 Gio alloués, soit 93 % [R4]. Rien ne le
   montre avant le prochain échec.
4. **Des workspaces arrêtés retiennent du stockage.** Le namespace d'un
   utilisateur retient 20 Gio sur un quota de 100, pour des workspaces
   arrêtés depuis une semaine ou plus [R3][R5].
5. **Aucune page ne répond à « qu'ai-je à faire ce matin ? ».** La RFC 0008
   range les contrôles par projet et par team, pas par personne.

---

## 3. Objectifs / non-objectifs

**Objectifs**

- La page d'accueil du portail montre à chacun ses workspaces, ce qu'il y a
  à faire sur ses projets, et les CI en échec.
- Un workspace en échec dit pourquoi, en une phrase quand la panne est
  connue, et toujours avec le message brut dessous.
- Un volume presque plein et un workspace dormant se voient avant de gêner.
- Le contenu d'un workspace (son état, ses événements, ses logs) n'est lu
  qu'avec l'identité de son propriétaire. L'opérateur ne lit que ce que le
  propriétaire ne peut pas lire lui-même : la taille de ses volumes et ses
  quotas (§5.2).

**Non-objectifs**

- **Démarrer, arrêter ou supprimer un workspace depuis le portail** : pas
  d'action directe pour le moment. Le bouton renvoie vers Che.
- **Voir les workspaces des autres**, même de sa team : la fiche projet ne
  les montre plus (RFC 0008, décision O7), et il n'y a pas de vue par team.
- **Une visionneuse de logs** : seuls les conteneurs d'initialisation, pour
  le diagnostic.
- **La consommation réelle de CPU et de mémoire** : avec l'onglet
  Exploitation, quand le portail saura lire le monitoring.
- **Des notifications** : on vient lire. Une suite possible passerait par
  l'API (règle H13).
- **Un tableau de bord configurable** : trois blocs fixes ici. Ensuite, des
  blocs qu'on masque et réordonne, mémorisés dans le navigateur. Une
  disposition gardée côté serveur serait une décision à part (règle H1).
- **Ses propres branches et pull requests** : les CI montrées sont celles
  des branches principales.
- **Recalculer ce que le hardening décide** : le portail affiche ce que le
  hardening a écrit.

---

## 4. Conception côté utilisateur

### 4.1 Configuration

Côté portail, dont c'est la première section de feature (les RFC 0007 et
0008 ne lui en donnaient aucune) :

```toml
[features.dashboard]
enabled = true
workspace_namespace = "dev-ws-{username}"
che_url = "https://cde.dev.weebo.poc"
dormant_after = "30d"
volume_watch = 0.85
log_tail_lines = 200
```

Côté opérateur :

```toml
[features.workspace_usage]
enabled = true
longhorn_namespace = "longhorn"
```

- `workspace_namespace` : `{username}` est remplacé par le
  `preferred_username` du jeton, la même revendication que Che utilise [R6].
- Tout est éteint par défaut. Sans `workspace_usage`, le remplissage des
  volumes n'est pas affiché et le contrôle correspondant n'existe pas.
- `che_url` vient de la configuration : le bouton ne peut mener qu'à cet
  hôte.

### 4.2 Règles de comportement

**Les trois blocs de l'accueil**, dans cet ordre :

1. **Mes workspaces** : nom, état, depuis quand, contrôles, bouton.
2. **À faire sur mes projets** : les contrôles « à faire » et « à
   surveiller » (RFC 0008) des projets de ma team, et de ceux sur lesquels
   j'ai un workspace si j'ai le droit de les lire.
3. **CI en échec** : les statuts en échec sur la branche principale des
   projets de ma team.

- « Mes projets » se déduit, sans rien stocker : les `Component` du
  namespace de ma team, plus ceux dont un emplacement correspond au dépôt
  d'un de mes workspaces.
- Un workspace sur un dépôt que je ne peux pas lire dans le catalogue
  s'affiche avec l'adresse de son dépôt, sans lien vers une fiche.
- Un bloc sans rien à montrer le dit en une ligne. Les blocs 2 et 3
  n'existent que si les sources de la RFC 0008 sont activées.

**Ce que la page « Mes workspaces » montre pour chacun**

| Information | Lue sur | Avec quelle identité |
| --- | --- | --- |
| état, message d'échec, date du dernier changement | `DevWorkspace.status` [R3] | l'utilisateur |
| contrat de plateforme et sa raison | annotations `hardening.weebo.io/devfile-contract`, `-reason` [R3] | l'utilisateur |
| configuration épinglée, image réécrite | annotations `dwoc-pin`, `image-rewrite` [R3] | l'utilisateur |
| ce que le devfile demande (profils réseau, accès aux endpoints) | attributs du devfile dans le `DevWorkspace` | l'utilisateur |
| quotas du namespace et remplissage des volumes | `WorkspaceUsage`, écrit par l'opérateur : l'utilisateur ne peut lire ni les quotas ni Longhorn [R9] | l'utilisateur |
| événements récents du namespace | `Event` [R9] | l'utilisateur |
| résultat du clone du projet | log des conteneurs d'initialisation | l'utilisateur, **à sa demande** |

- **Demandé et appliqué.** Le portail montre ce que le devfile demande, et
  « appliqué » seulement là où le hardening l'a écrit. Il ne devine pas ce
  qui a été accordé (§13).
- **Le message d'échec est affiché tel quel**, à son propriétaire.

**Les contrôles d'un workspace**

| Contrôle | À faire quand | À surveiller quand |
| --- | --- | --- |
| `workspace-failed` | le workspace est en échec | — |
| `workspace-contract` | le verdict du hardening est `outdated` | — |
| `workspace-dormant` | — | arrêté depuis plus de `dormant_after` |
| `workspace-volume` | — | volume rempli au-delà de `volume_watch` |

- Ils sont **personnels** : vus de leur seul propriétaire, absents de la
  santé du projet et de la page « à faire » de la team.
- `workspace-contract` vaut « inconnu » tant que le contrôle du hardening
  n'est pas actif sur le cluster [R2].
- Le remplissage est affiché comme « environ » : Longhorn compte les blocs
  alloués, pas l'espace libre du système de fichiers.
- `workspace-dormant` dit la place retenue. Le portail ne supprime rien et
  ne le propose pas.

**Le diagnostic**

- Un diagnostic est un motif nommé qui donne une phrase et un geste. Il
  s'affiche **au-dessus** du message brut, jamais à sa place.
- Trois sources, de la moins coûteuse à la plus coûteuse : le message du
  `DevWorkspace`, les événements du namespace (lus à l'affichage), et, sur
  un clic, la fin du log des conteneurs d'initialisation.
- **« Vérifier le clone » est proposé sur tout workspace qui a un pod**,
  pas seulement ceux en échec, puisqu'un clone raté ne met pas le workspace
  en échec [R7]. Un workspace arrêté n'a plus de pod, donc plus de log : le
  bouton n'y est pas (précise la décision 19). Le bouton est mis en avant
  quand le volume dépasse `volume_watch`. Aucun log n'est lu sans ce clic.
- Les événements lus sont les 50 plus récents du namespace.
- Les deux premiers :

| Diagnostic | Reconnu par | Phrase |
| --- | --- | --- |
| `clone-volume-full` | le log du conteneur de clone contient l'erreur « plus d'espace » | « Le clone du projet a échoué : le volume est plein. Libérez de l'espace ou demandez un volume plus grand. » |
| `volume-mount-failed` | le message ou un événement contient `FailedMount` | « Le volume du workspace n'a pas pu être monté. Réessayez ; si cela persiste, prévenez un admin. » |

- La liste grandit quand une panne est rencontrée deux fois. Un log qu'aucun
  motif ne reconnaît est montré tel quel.
- Un log lu est renvoyé au navigateur et oublié : ni cache, ni journal.
  Avant l'envoi, les identifiants dans une adresse (`://nom:jeton@`) sont
  masqués, et la reconnaissance se fait sur le texte masqué.

**Le bouton**

- Workspace en marche : ouvre l'IDE (`status.mainUrl`) [R3].
- Sinon : ouvre la page de Che qui le démarre,
  `{che_url}/dashboard/#/ide/{namespace}/{nom}` [R8]. Le portail ne modifie
  pas le `DevWorkspace`.

### 4.3 Validation

Refusé au démarrage :

| Condition | Raison |
| --- | --- |
| `workspace_namespace` sans `{username}` | tout le monde lirait le même namespace |
| `che_url` hors `https://` | le bouton ne mène qu'à un hôte sûr |
| `log_tail_lines` à 0 ou au-delà de 1 000 | la borne de ce qui est lu |

Avertissements :

| Condition | Comportement | Visible dans |
| --- | --- | --- |
| l'utilisateur n'a pas de namespace de workspace | bloc « Mes workspaces » vide, avec un lien vers Che | le bloc |
| `WorkspaceUsage` absent, ou battement de la source `longhorn` vieux de plus d'une heure dans l'index du catalogue (RFC 0007, §5.4) | remplissage « inconnu » | la ligne du workspace |
| septième « Vérifier le clone » en une minute | « Trop de vérifications : réessayez dans une minute » | le diagnostic |
| la lecture du log est refusée par l'apiserver | « Vos droits ne permettent pas de lire ce log » | le diagnostic |
| le pod n'existe plus | « Le log n'est plus disponible : relancez le workspace, puis cherchez la cause » | le diagnostic |

### 4.4 Surface d'API

Toujours en `GET`, relayé à l'apiserver avec le jeton de l'appelant. **Aucune
route ne prend de namespace en paramètre** : il est calculé depuis le jeton.

| Méthode | Chemin | Lit | Limite |
| --- | --- | --- | --- |
| GET | `/api/v1/me/dashboard` | les trois blocs | — |
| GET | `/api/v1/me/workspaces` | mes `DevWorkspace`, quotas, stockage | — |
| GET | `/api/v1/me/workspaces/{name}` | le détail d'un workspace | — |
| GET | `/api/v1/me/workspaces/{name}/clone-check` | la fin du log des conteneurs d'initialisation | 6 / min / utilisateur |

### 4.5 Maquettes

**Accueil — nominal**

```text
┌ Weebo-SI ──────────────────────────── batleforc · weebo ▾ ───┐
│ Mes workspaces                               [tout voir]     │
│   weebodevimagekubedock  En échec   2 j   [Démarrer ↗]       │
│     ⚠ Le volume du workspace n'a pas pu être monté.          │
│   weebo-dotfiles-che     En marche  3 h   [Ouvrir ↗]         │
│     volume ≈ 93 % · à surveiller      [Vérifier le clone]    │
│   weebo-si               Arrêté     8 j   [Démarrer ↗]       │
│                                                              │
│ À faire sur mes projets                      [page de team]  │
│   weebodevimage   À faire       rust 1.84 est en fin de vie  │
│   dev-cli         À surveiller  forgejo en retard sur github │
│                                                              │
│ CI en échec                                                  │
│   weebodevimage   build   main · a1b2c3d   voir sur github ↗ │
└──────────────────────────────────────────────────────────────┘
```

Décide : les workspaces en premier, une ligne par chose, et la phrase du
diagnostic sous le workspace concerné. Un workspace arrêté n'a pas de bouton
« Vérifier le clone ».

**Mes workspaces — détail d'un workspace en échec**

```text
│ weebodevimagekubedock                          En échec, 2 j │
│ [Démarrer dans Che ↗]                                        │
│                                                              │
│ ⚠ Le volume du workspace n'a pas pu être monté.              │
│   Réessayez ; si cela persiste, prévenez un admin.           │
│   Message du cluster :                                       │
│   Detected unrecoverable event FailedMount 25 times: …       │
│                                                              │
│ Contrat de plateforme   inconnu (contrôle pas encore actif)  │
│ Image                   réécrite vers registry.pkg.weebo.poc │
│ Demandé par le devfile  profils réseau : dev-registries      │
│ Volume                  ≈ 68 % de 10 Gio                     │
│ Quotas du namespace     stockage 20 / 100 Gio · pods 0 / 20  │
```

**Après « Vérifier le clone » — panne reconnue**

```text
│ ⚠ Le clone du projet a échoué : le volume est plein.         │
│   Libérez de l'espace ou demandez un volume plus grand.      │
│   Fin du log de « project-clone » (lu avec votre compte,     │
│   non conservé) :                                            │
│   fatal: write error: No space left on device                │
│   Cloning into '/projects/weebodevimage'...                  │
│   https://***@github.com/batleforc/weebodevimage             │
```

Décide : la phrase, puis le log, avec la mention de qui l'a lu et un
identifiant masqué visible comme tel.

**Après « Vérifier le clone » — rien de reconnu**

```text
│ Aucune erreur connue dans le log du clone. Fin du log :      │
│   …                                                          │
```

**Accueil — rien à signaler**

```text
│ Mes workspaces            Aucun workspace. [Ouvrir Che ↗]    │
│ À faire sur mes projets   Rien à faire.                      │
│ CI en échec               Aucune.                            │
```

**Refus — lecture du log refusée**

```text
│ Vos droits ne permettent pas de lire ce log.                 │
```

**Refus — trop de vérifications (`429`)**

```text
│ Trop de vérifications : réessayez dans une minute.           │
```

**Le pod a disparu entre l'affichage et le clic**

```text
│ Le log n'est plus disponible : relancez le workspace, puis   │
│ cherchez la cause.                                           │
```

**Remplissage inconnu, workspace dormant**

```text
│   weebo-si               Arrêté    41 j   [Démarrer ↗]       │
│     volume : inconnu · dormant, retient 10 Gio               │
```

**Apiserver injoignable**

```text
│ Le cluster ne répond pas. Vos workspaces ne sont pas         │
│ lisibles pour le moment.                 [ Réessayer ]       │
```

---

## 5. Architecture

### 5.1 Qui lit quoi

```mermaid
sequenceDiagram
    participant B as navigateur
    participant P as portail
    participant K as kube-apiserver
    B->>P: GET /api/v1/me/workspaces
    P->>P: namespace = dev-ws-{preferred_username du jeton}
    P->>K: list devworkspaces, events, workspaceusages (jeton utilisateur)
    K-->>P: ce que son RBAC accorde
    P-->>B: workspaces, contrôles, diagnostics tirés du message
    B->>P: GET …/clone-check (clic)
    P->>K: list pods du workspace (jeton utilisateur)
    P->>K: get pods/log, conteneur d'initialisation, 200 lignes (jeton utilisateur)
    K-->>P: fin du log
    P->>P: masquage, puis recherche d'un motif
    P-->>B: phrase + log masqué (rien n'est gardé)
```

Le diagramme montre que la lecture du log n'arrive que sur un clic, avec le
jeton de l'utilisateur, et que le masquage précède tout le reste.

**Invariants.**

- Le namespace lu vient du jeton, jamais de la requête. Un utilisateur ne
  peut donc pas demander le workspace d'un autre, et s'il le pouvait,
  l'apiserver refuserait [R1].
- Le client des workspaces n'a que cinq fonctions de lecture
  (`list_devworkspaces`, `list_events`, `get_usage`, `list_workspace_pods`,
  `tail_init_log`). Le jeton de l'utilisateur permettrait bien plus dans son
  namespace [R1] : la limite est dans ce code, et un test la vérifie.
- `tail_init_log` ne prend pas un nom de conteneur libre : il n'accepte que
  les conteneurs d'initialisation des pods qui portent le label
  `controller.devfile.io/devworkspace_id` du workspace [R7].

### 5.2 Le remplissage des volumes et les quotas

Un utilisateur n'a aucun droit sur les objets Longhorn, ni sur les
`ResourceQuota` de son namespace [R9]. Conformément à la
règle H14, le portail ne les lit donc pas : l'opérateur de catalogue le fait
avec son compte, et écrit le résultat là où l'utilisateur peut le lire.

```mermaid
flowchart LR
    V["volumes Longhorn<br/>(taille, blocs alloués,<br/>namespace et PVC liés)"] --> O["opérateur de catalogue"]
    Q["ResourceQuota des<br/>namespaces de workspace"] --> O
    O --> W["WorkspaceUsage<br/>dans dev-ws-&lt;utilisateur&gt;"]
    C["chart user-app de weebo-si"] --> R["droit de lecture<br/>pour cet utilisateur"]
    W --> P["portail, jeton utilisateur"]
    R -. "autorise" .-> P
```

Le diagramme montre que l'opérateur n'écrit dans un namespace de workspace
qu'un objet de son propre kind. Le droit de le lire n'est pas de lui : il
vient du chart qui lie déjà chaque utilisateur à son namespace (décision
V1).

---

## 6. Conception détaillée

### 6.1 Portail

- `portal-dashboard` (domaine, sans E/S) : assemble les trois blocs, calcule
  les contrôles de workspace et applique les diagnostics.
- `portal-workspaces-adapters` : le client à cinq lectures de §5.1, construit
  par `KubeClient::for_viewer` (RFC 0007).
- Un diagnostic est une entrée d'une table : nom, source (message ou log),
  motif, phrase, geste. Le motif est une expression régulière littérale,
  bornée, compilée une fois.
- Le masquage est une fonction pure, appliquée avant la recherche de motif
  et avant toute sérialisation.
- Front : la page d'accueil devient le tableau de bord ; le catalogue reste
  dans la navigation.

### 6.2 Opérateur de catalogue

- CRD `WorkspaceUsage` (`catalog.weebo.io/v1alpha1`), un par namespace de
  workspace, nommé `usage`. `status.volumes[]` : PVC, taille, alloué,
  arrondi au pour-cent. `status.quota` : pour chaque ressource, utilisé et
  limite [R5].
- Il est relu à chaque `resync` de l'opérateur (10 min) et n'est écrit que
  s'il change (RFC 0008, §6.6). L'heure de lecture n'est pas dans l'objet :
  c'est le battement de la source `longhorn` dans l'index du catalogue.
- Source `volumes.longhorn.io` : `spec.size`, `status.actualSize`,
  `status.kubernetesStatus.namespace` et `.pvcName` [R4].
- **Le droit de lire cet objet est posé par weebo-si, pas par l'opérateur**
  (décision V1) : un `ClusterRole` `workspace-usage-reader` (`get`, `list`
  sur `workspaceusages`) dans le chart de ce dépôt, et un `RoleBinding` de
  plus dans `2.helm/user-app/templates/dev-ns.yaml`, qui lie déjà chaque
  utilisateur à son namespace par son identité `labsso:<e-mail>` [R10].
  L'opérateur n'a donc **aucun** droit sur les `Role` et `RoleBinding` des
  namespaces de workspace, et ne peut ni y accorder ni y retirer quoi que ce
  soit, en particulier les droits posés par Che.
- `ClusterRole` de l'opérateur : en plus de la RFC 0007, `get`, `list`,
  `watch` sur `volumes.longhorn.io` et sur les `resourcequotas`, et
  l'écriture de `workspaceusages`.
- Flag éteint : le balayage de démarrage de la RFC 0008 (§6.6) supprime les
  `WorkspaceUsage`.

### 6.3 Ce qui est demandé à weebo-si-hardening

Un changement, hors de ce dépôt, sans RFC ni ticket côté hardening pour
l'instant. Les trois autres demandes faites au hardening sont dans la RFC
0007 (§6.5).

| # | Changement | Pourquoi | Sans lui |
| --- | --- | --- | --- |
| H4 | Écrire sur le `DevWorkspace`, en annotations ou en conditions, les derniers avertissements d'admission, et ce qui a été accordé : profils réseau, accès aux endpoints, outils de team | le hardening écrit déjà ainsi le verdict du contrat, la configuration épinglée et la réécriture d'image [R3] ; c'est la règle P8, chaque brique dit son état | la page montre ce que le devfile demande, pas ce qui est appliqué, et aucun avertissement |

Le portail ne recalcule rien de ce que le hardening décide : il affiche ce
qui est écrit.

### 6.P Preuve face à un vrai client

Clients : Firefox, `kubectl` avec le kubeconfig OIDC de l'utilisateur, Che.
Observations **attendues**, §18 dira ce qui a été vu.

1. Accueil d'un utilisateur → autant de workspaces que `kubectl get dw -n
   dev-ws-<lui>` avec son propre kubeconfig, mêmes états.
2. Un workspace `Failed` avec `FailedMount` dans son message → le diagnostic
   `volume-mount-failed` et le message brut dessous.
3. Un volume rempli volontairement, puis un démarrage → le workspace est en
   marche, sans le projet. « Vérifier le clone » affiche
   `clone-volume-full` et la fin du log. L'audit de
   l'apiserver montre un `get pods/log` au nom de **l'utilisateur**.
4. Le même volume, avant tout échec → `workspace-volume` « à surveiller ».
5. Workspace arrêté : le bouton ouvre la page de Che qui le démarre.
   `kubectl get dw -w` ne montre aucune modification venue du portail.
6. **Refus.** `GET /api/v1/me/workspaces/<nom du workspace d'un autre>` →
   `404`, et aucune requête vers le namespace de l'autre dans l'audit.
7. **Refus.** Le compte de service du portail : `kubectl auth can-i get
   pods/log -A` → `no`.
8. **Refus.** Un log contenant `https://user:s3cret@host/repo` → le
   navigateur reçoit `https://***@host/repo` ; `s3cret` n'apparaît ni dans
   la réponse, ni dans les logs du portail.
9. **Refus.** Sept appels au diagnostic en une minute → le septième répond
   `429`.
10. **Refus.** L'opérateur : `kubectl auth can-i` pour `get pods`, `get
    secrets`, `create rolebindings`, `delete rolebindings` dans un namespace
    de workspace → `no`.

**Volontairement intact** :

- Che et son dashboard : le portail y renvoie ;
- les `DevWorkspace` : jamais modifiés ;
- le hardening : ses verdicts sont lus, pas recalculés ;
- les droits des utilisateurs dans leur namespace : inchangés.

---

## 7. Sécurité

**Niveau :** high — le portail lit des logs de pods, où se trouvent parfois
des identifiants, et il le fait avec un jeton qui permettrait bien plus que
ce que son code fait.

### 7.1 Modèle de menace

Biens : le contenu des logs, les jetons des utilisateurs (RFC 0007), ce
qu'un workspace révèle de son propriétaire. Acteurs : un autre utilisateur,
un contributeur dont le dépôt est cloné, un workspace compromis. Entrées
contrôlées par un attaquant : le contenu des logs (un dépôt cloné peut y
faire écrire ce qu'il veut), le message du `DevWorkspace`, les attributs du
devfile, le nom de workspace dans l'URL.

```mermaid
flowchart LR
    U["non fiable :<br/>navigateur"] -- "F1 : session" --> P["portail"]
    P -- "F2 : jeton utilisateur,<br/>5 lectures" --> K["kube-apiserver"]
    W["non fiable :<br/>contenu des logs,<br/>devfile"] -- "F3" --> K
    O["opérateur"] -- "F4 : WorkspaceUsage" --> K
    P -. "F5 : lien" .-> C["Che"]
```

| # | Menace (STRIDE) | Où | Parade | Risque résiduel |
| --- | --- | --- | --- | --- |
| T1 | Divulgation : lire le workspace ou le log d'un autre | F1, F2 | namespace calculé depuis le jeton ; l'apiserver refuse hors de son namespace [R1] | aucun connu |
| T2 | Divulgation : un identifiant présent dans un log est affiché | F3 | masquage des identifiants d'adresse avant l'envoi ; le log n'est montré qu'à son propriétaire | un secret d'une autre forme (variable affichée par un script) reste visible de son propriétaire, qui y a déjà accès par `kubectl` |
| T3 | Divulgation : un log gardé ou journalisé par le portail | portail | ni cache ni journal ; le type du log n'implémente ni `Debug` ni `Serialize` hors de la réponse | aucun connu |
| T4 | Élévation : le portail fait avec le jeton plus que ses cinq lectures | F2 | client à cinq fonctions, `GET` seulement, vérifié par test | un portail compromis utilise le jeton comme il veut (RFC 0007, T4) |
| T5 | Élévation : la route de diagnostic sert à lire n'importe quel log du namespace | F1, F2 | conteneurs d'initialisation des pods du workspace seulement ; aucun nom de conteneur dans la requête | les logs d'initialisation d'un autre de ses propres workspaces : ce sont les siens |
| T6 | Falsification : un dépôt cloné fait écrire dans le log du HTML, ou un faux motif de diagnostic | F3 | Vue échappe par défaut ; un diagnostic n'entraîne aucune action, et le log brut reste visible dessous | une phrase de diagnostic trompeuse, sur son propre workspace |
| T7 | Déni de service : un log énorme, ou des lectures en rafale | F2, F3 | 200 lignes et 64 Kio au plus ; 6 diagnostics par minute et par utilisateur | aucun connu |
| T8 | Falsification : le bouton mène ailleurs que Che | F5 | l'hôte vient de `che_url` ; `status.mainUrl` n'est suivi que s'il est sur cet hôte | aucun connu |
| T9 | Élévation : l'opérateur écrit autre chose dans un namespace de workspace, ou y touche au RBAC | F4 | son compte n'y a de droit d'écriture que sur son kind ; il n'y a aucun droit sur les `Role` et `RoleBinding` : la lecture est liée par le chart `user-app` (§6.2) | un bogue affiche un remplissage faux |
| T10 | Divulgation : le message brut d'un échec révèle des noms internes | F2 | montré au seul propriétaire, qui peut déjà le lire par `kubectl` | aucun |

### 7.2 Authentification et autorisation

- Tout passe par le `Viewer` de la RFC 0007. Il n'y a pas d'autorisation
  dans le portail : l'apiserver répond pour l'utilisateur.
- Les contrôles et diagnostics d'un workspace ne sont écrits nulle part :
  ils sont calculés à la demande, pour leur propriétaire, et n'ont donc pas
  de lecteur à contrôler.

### 7.3 Entrées et injection

- `{name}` validé au format DNS, comme le namespace calculé depuis
  `preferred_username` : un nom d'utilisateur qui ne donne pas un nom de
  namespace valide donne un bloc vide, sans appel.
- Log et message traités comme du texte non fiable : bornés, masqués,
  échappés. Les motifs de diagnostic sont des littéraux du code, pas une
  configuration.

### 7.4 Secrets et cryptographie

Aucun secret nouveau. Le jeton de l'utilisateur est celui de la RFC 0007.

### 7.5 Abus et épuisement de ressources

- La lecture d'un log est le seul appel coûteux : bornée en taille et en
  fréquence, et jamais déclenchée par l'affichage d'une page.
- Une page d'accueil coûte trois lectures dans le namespace de workspace,
  plus celles de la RFC 0008 dans le namespace de team.

### 7.6 Défenses existantes qui tiennent toujours

- Le RBAC des namespaces de workspace, posé par Che et le hardening [R1].
- Tout le §7 de la RFC 0007.

---

## 8. Chaîne d'approvisionnement

Aucune dépendance nouvelle prévue : le portail a déjà son client Kubernetes
et un moteur d'expressions régulières est dans l'arbre des opérateurs (à
confirmer en phase 0 de la RFC 0007 ; sinon c'est une ligne à ajouter ici,
avec son audit). L'opérateur gagne un CRD et une source, sans dépendance.

---

## 9. Données et vie privée

| Donnée | Personnelle ? | Stockée où | Durée | Qui la lit | Sort de l'instance ? |
| --- | --- | --- | --- | --- | --- |
| état, message et attributs de mes workspaces | oui | nulle part dans le portail | la requête | moi | non |
| fin d'un log | oui, possiblement sensible | nulle part | la requête | moi | non |
| remplissage de mes volumes (`WorkspaceUsage`) | oui, indirecte | apiserver, dans mon namespace | vie du namespace | moi, les admins | non |
| lectures de logs | oui | audit de l'apiserver, à mon nom | celle de l'audit | admins | non |

- Le tableau de bord ne montre à personne les workspaces d'un autre, et ne
  produit aucune statistique par personne.
- Les métriques ne portent ni nom d'utilisateur ni nom de workspace.

---

## 10. Exploitation

### 10.1 Observabilité

- **Métriques** : `portal_diagnostics_total{diagnostic}` (y compris `none`,
  qui dit quels motifs manquent), `portal_log_reads_total{status}`,
  `catalog_workspace_usage_last_sync_seconds`.
- **Logs et audit** : le portail journalise qu'un diagnostic a été demandé,
  sans son contenu. La lecture du log elle-même est dans l'audit de
  l'apiserver.
- **Alertes** : aucune.

### 10.2 Modes de défaillance

| Panne | Détectée par | Comportement | Reprise |
| --- | --- | --- | --- |
| apiserver injoignable | erreurs du relais | tableau de bord vide, avec le message | automatique |
| opérateur arrêté | battement de la source `longhorn` qui vieillit | remplissage « inconnu » au-delà d'une heure, le reste intact | relancer l'opérateur |
| Longhorn absent ou CRD changé | `catalog_source_up` | idem | corriger la source |
| pod déjà supprimé | `404` de l'apiserver | « le log n'est plus disponible » | relancer le workspace |
| le hardening n'écrit pas ses verdicts | annotations absentes | « inconnu », jamais « bon » | — |
| Che injoignable | — | le bouton mène à une page en erreur ; le tableau de bord reste lisible | retour de Che |

Rien ici n'est un contrôle d'accès tenu par le portail. Une information
manquante dit « inconnu ».

### 10.3 Performances et capacité

- Trois lectures par affichage dans le namespace de workspace ; une lecture
  de log, bornée à 64 Kio, sur un clic.
- L'opérateur lit 15 volumes aujourd'hui, dont 2 de workspace [R4], et écrit
  un objet par namespace de workspace.
- Le budget mémoire du portail (RFC 0007) n'est pas relevé : il ne garde
  rien de durable. Le compteur des 6 vérifications par minute est en
  mémoire, par réplique.
- **Sauvegarde** : rien. `WorkspaceUsage` se reconstruit à la passe
  suivante.

---

## 11. Autres sujets

- **Accessibilité** : les états en mots, le bouton avec un libellé complet
  (« Démarrer weebodevimagekubedock dans Che »), le log dans un bloc
  préformaté navigable au clavier. Le résultat de « Vérifier le clone »
  arrive dans une zone annoncée aux lecteurs d'écran (`aria-live`), et `≈`
  se lit « environ ».
- **Internationalisation** : français. Les phrases des diagnostics sont dans
  le fichier de messages ; le log reste dans sa langue.
- **Écoconception** : aucun log lu sans clic, pas de rafraîchissement
  automatique.
- **Conformité** : aucun contrôle touché.
- **Licence** : inchangée.
- **Documentation** : une page du User Guide « Mon workspace ne démarre
  pas », qui liste les diagnostics et leur geste.

---

## 12. Alternatives écartées

| Alternative | Pourquoi écartée |
| --- | --- |
| Lire le log de chaque workspace à chaque affichage, pour repérer un clone raté | des lectures de logs sans geste de l'utilisateur ; le bouton est proposé partout et mis en avant quand le volume est plein |
| Laisser l'utilisateur lire ses quotas lui-même | son identité n'en a pas le droit [R9] ; l'opérateur les apporte |
| Lire les logs avec le compte du portail ou de l'opérateur | un droit de lecture sur les logs de tous les workspaces. Écarté par l'exploitant : le log n'est lisible que par le propriétaire, donc avec son jeton |
| Diagnostiquer sans jamais lire un log (état des pods, remplissage du volume) | recommandé d'abord par les auteurs. Écarté par l'exploitant : la cause est explicite dans le log |
| Un second jeton, obtenu à part, pour lire les logs | inutile depuis la décision Q13 de la RFC 0007 : la session est déjà le jeton de l'utilisateur |
| Démarrer et arrêter depuis le portail | une écriture dans le cluster ; pas d'action directe pour le moment |
| Traduire tous les messages d'échec | un dictionnaire à entretenir ; on ajoute un diagnostic à la deuxième occurrence |
| Compter les contrôles de workspace dans la santé du projet | un projet rougirait parce qu'un membre a un vieux workspace |
| Une vue des workspaces par team | utile à un responsable, intrusive pour les autres |
| Lire le remplissage dans le monitoring | un appel vers ClickStack et un jeton de plus ; Longhorn le donne sur l'apiserver |
| Annoter les PVC avec leur remplissage | donnerait à l'opérateur le droit de modifier des volumes |
| Un tableau de bord configurable dès maintenant, gardé côté serveur | un état propre au portail, contre la règle H1 |
| Des notifications | un autre produit : préférences à stocker, canal à opérer |

---

## 13. Déploiement et compatibilité

- **Sans configuration** : la page d'accueil reste le catalogue.
- **Migration** : aucune.
- **Prérequis** : la RFC 0007 jusqu'à sa phase 2 (connexion, relais, objets
  du catalogue) ; la RFC 0008 phase 3 pour les blocs 2 et 3 ; Longhorn pour
  le remplissage.
- **Changement dans weebo-si** : un `RoleBinding` de plus par utilisateur
  dans le chart `user-app`, vers `workspace-usage-reader` (§6.2). Il est
  additif : tant que le CRD n'existe pas, il ne donne rien.
- **Dépendance côté weebo-si-hardening** : écrire sur le `DevWorkspace` les
  derniers avertissements d'admission et ce qui a été accordé (profils
  réseau, accès aux endpoints, outils de team). Sans cela, la page montre ce
  qui est demandé, pas ce qui est appliqué.
- **Retour arrière** : éteindre le flag. Les `WorkspaceUsage` sont supprimés
  au redémarrage de l'opérateur, flag éteint. Le `RoleBinding` de weebo-si
  peut rester : il ne lie plus rien.

---

## 14. Plan de test

- **Unitaire** (`portal-dashboard`) : chaque contrôle pour chaque valeur ;
  chaque diagnostic sur un log réel enregistré ; le masquage (adresses avec
  identifiant, sans, plusieurs par ligne) ; le calcul du namespace depuis le
  jeton ; l'assemblage des trois blocs, vides et pleins.
- **Intégration** (envtest) : les cinq lectures avec l'identité d'un
  utilisateur de test ; refus hors de son namespace ; l'opérateur écrit
  `WorkspaceUsage` et son droit de lecture.
- **Preuve** : §6.P.
- **Sécurité**, un test négatif par ligne de §7.1 :
  - T1 : nom du workspace d'un autre → `404`, aucun appel hors de son
    namespace ;
  - T2 : log avec identifiant d'adresse → masqué dans la réponse ;
  - T3 : après un diagnostic, rien dans les logs du portail ; le type du log
    ne se formate pas ;
  - T4 : le client n'expose que ses cinq fonctions ;
  - T5 : aucun paramètre ne permet de nommer un conteneur ; un conteneur
    principal n'est jamais lu ;
  - T6 : log contenant `<script>` → texte ;
  - T7 : log de 10 Mio → 64 Kio lus ; septième diagnostic → `429` ;
  - T8 : `mainUrl` hors de l'hôte de Che → bouton vers Che seulement ;
  - T9 : rendu du chart : le compte de l'opérateur n'a aucune règle sur
    `roles` ni `rolebindings` hors des namespaces de team, et n'écrit que
    son kind dans les namespaces de workspace ; flag éteint puis
    redémarrage → plus aucun `WorkspaceUsage` ;
  - T10 : le message brut n'est pas renvoyé à un autre utilisateur (même
    test que T1).
- **Audit** : `task audit` vert.
- **Suites existantes** inchangées : celles des RFC 0007 et 0008,
  `task hardening:witness`.

---

## 15. Décisions et questions ouvertes

### Tranchées

Par l'exploitant, le 2026-11-29.

| # | Question | Décision |
| --- | --- | --- |
| 1 | Où vit le tableau de bord ? | **C'est la page d'accueil du portail**, dans cette RFC, après la phase 3 de la 0008 |
| 2 | Que sont « mes apps » ? | **Les projets de ma team, plus ceux où j'ai un workspace.** Une liste déduite, sans favoris |
| 3 | Que sont « mes CI en échec » ? | **Les branches principales des projets de ma team.** Mes branches et pull requests sont une suite |
| 4 | Que montrent les vues Che ? | **Ce que le dashboard Che perd ou ne montre pas** : cause d'un échec, contrat, ce qui est demandé, quotas, âge |
| 5 | Le portail agit-il sur un workspace ? | **Non : seulement une redirection vers la page qui le démarre, pas d'action directe pour le moment** |
| 6 | Quels workspaces ? | **Les miens seulement** |
| 7 | Ressources ? | **Quotas et demandes**, pas la consommation |
| 8 | Le message d'échec ? | **Affiché tel quel**, à son propriétaire |
| 9 | Avertissements et accords ? | **Seulement ce que le hardening écrit** ; le reste est une demande faite au hardening |
| 10 | Workspace dormant ? | **Signalé au-delà de 30 jours d'arrêt** |
| 11 | Contrôles de workspace ? | **Personnels, hors de la santé du projet** |
| 12 | Quelle forme ? | **Trois blocs et une page « Mes workspaces ».** L'idée d'origine était un tableau configurable : il vient ensuite, mémorisé dans le navigateur |
| 13 | Notifications ? | **Aucune** |
| 14 | Les logs ? | **Lus avec le jeton du propriétaire du workspace.** Contre la recommandation des auteurs (ne jamais lire de log) |
| 15 | D'où vient le diagnostic ? | **Du log, où la cause est explicite** ; un diagnostic est un motif nommé, et le message brut reste dessous |
| 16 | Le remplissage du volume ? | **Affiché en permanence**, avec un contrôle « volume presque plein » à 85 % |
| 17 | Qui lit les volumes Longhorn ? | **L'opérateur, pas le portail** ; le compte du portail ne lit ni pod ni log |
| 18 | Quelles bornes sur les logs ? | **Conteneurs d'initialisation seulement, 200 lignes, jamais gardés, identifiants masqués** |

| 19 | « Vérifier le clone », quand ? | **Sur tout workspace, sur un clic**, mis en avant quand le volume est plein : un clone raté ne met pas le workspace en échec |
| 20 | Quotas et remplissage ? | **Un seul objet écrit par l'opérateur, `WorkspaceUsage`** : l'utilisateur ne peut lire ni l'un ni l'autre |
| 21 | Les événements ? | **Une troisième source de diagnostic**, lue avec le jeton de l'utilisateur |

### Revue finale (2026-11-29)

La revue des trois RFC par six relecteurs est décrite dans la RFC 0007
(§15). V1 est une décision de l'exploitant ; les autres sont des corrections
qui ne changent aucune décision antérieure, sauf V2 qui précise la
décision 19.

| # | Constat | Décision ou correction |
| --- | --- | --- |
| V1 | Pour lier la lecture de `WorkspaceUsage`, l'opérateur aurait dû pouvoir créer et supprimer des `RoleBinding` dans tous les namespaces de workspace, ceux de Che compris ; T9 affirmait le contraire sans rien pour le tenir | **Le chart `user-app` de weebo-si pose le droit.** Décision de l'exploitant. §6.2, T9 |
| V2 | « Vérifier le clone » était proposé sur un workspace arrêté, qui n'a plus de pod | **Proposé seulement s'il y a un pod.** Précise la décision 19. §4.2 |
| V3 | Les contrôles T4 et T6 arrivaient en phase 4, après le client et le message brut qu'ils protègent | **T4 et T6 en phase 1.** §16 |
| V4 | `WorkspaceUsage` n'avait pas de cadence, et une heure de lecture par volume l'aurait réécrit à chaque passe | **Relu à chaque `resync`, écrit sur changement, daté par l'index.** §6.2 |
| V5 | La maquette d'accueil montrait un contrôle « propriétaire non confirmé » que la RFC 0008 a supprimé, et `ComponentBuild` pour `CatalogBuild` | **Maquette et diagramme corrigés** |
| V6 | États sans maquette : `429`, pod disparu, remplissage inconnu, apiserver injoignable | **Ajoutés en §4.5** |
| V7 | Le namespace tiré du jeton n'était pas validé | **Validé au format DNS.** §7.3 |
| V8 | « 10,0 Gio alloués » pour 10 030 194 688 octets | **9,3 Gio** ; les 93 % étaient justes |

### Encore ouvertes

Aucune.

### À confirmer à l'implémentation

Ce ne sont pas des décisions, ce sont des faits que la lecture des sources
n'a pas pu établir.

1. Le préfixe `/dashboard/` devant la route `#/ide/…` de Che : la route est
   lue dans le code [R8], le préfixe non.
2. Le texte exact de l'erreur de clone sur un volume plein. Le nom du
   conteneur et son comportement sont lus dans le code [R7] ; le texte
   « No space left on device » est attendu, pas observé. À provoquer une
   fois sur un workspace de test, et à garder comme fixture.
3. Le changement demandé à weebo-si-hardening (§6.3) n'a ni RFC ni ticket :
   il est suivi par une ligne de `0.docs/content/docs/left-todo.md`, dans
   weebo-si.
4. La version du DevWorkspace Operator déployée n'a pas été comparée au code
   lu [R7], ni celle du dashboard de Che [R8].

---

## 16. Phases d'implémentation

Chaque phase laisse l'arbre vert, et les contrôles sur les logs arrivent
avec la lecture des logs.

| Phase | Contenu |
| --- | --- |
| 1 | Bloc « Mes workspaces » et page de détail : état, message brut, bouton, `workspace-failed`, `workspace-dormant`, diagnostic `volume-mount-failed` (tiré du message et des événements). Le client de lecture et l'échappement du message arrivent ici, donc leurs contrôles aussi : T1, T4, T6, T8, T10. **Utile seule** |
| 2 | Contrat, image, ce qui est demandé ; `workspace-contract`. Blocs 2 et 3 quand la RFC 0008 phase 3 est là |
| 3 | Opérateur : `WorkspaceUsage`, sources Longhorn et quotas ; le `RoleBinding` du chart `user-app` ; remplissage, quotas et `workspace-volume`. Contrôle T9 |
| 4 | « Vérifier le clone » : `tail_init_log`, masquage, `clone-volume-full`. Contrôles T2, T3, T5, T7, et T4 et T6 étendus au log |

Ensuite, hors de cette RFC : le tableau configurable, les actions sur un
workspace, « appliqué » quand le hardening l'écrira, mes branches et pull
requests.

---

## 17. Références et sources

| # | Source | Épinglé à | Appuie |
| --- | --- | --- | --- |
| R1 | `kubectl auth can-i` pour l'identité d'un utilisateur : dans son namespace de workspace, `get pods`, `list pods`, `get pods/log`, `get secrets`, `delete pods`, `patch devworkspaces` → oui ; `get pods/log` dans celui d'un autre → non | sonde du 2026-11-29 | §1, §5.1, §7 |
| R2 | `0.docs/content/docs/user-guide/contrat-plateforme.mdx` : « Le dashboard Che n'affiche aucun avertissement (son backend les perd) » ; verdict `current`, `outdated`, `unknown` ; contrôle pas encore actif sur le lab | weebo-si `8fb775dc` | §2.1, §4.2 |
| R3 | `kubectl get devworkspaces -A -o json` : 3 workspaces ; `status.phase`, `status.message` (le message `FailedMount` cité), `status.mainUrl`, conditions datées ; annotations `hardening.weebo.io/devfile-contract`, `-reason`, `dwoc-pin`, `image-rewrite`, `che.eclipse.org/last-updated-timestamp` | sonde du 2026-11-29 | §2, §4.2, §6.3 |
| R4 | `kubectl get volumes.longhorn.io -A -o json` : 15 volumes, 2 de workspace ; `spec.size` 10 737 418 240, `status.actualSize` 10 030 194 688 et 7 315 705 856 ; `status.kubernetesStatus.namespace`, `.pvcName` | sonde du 2026-11-29 | §2.3, §6.2, §10.3 |
| R5 | `kubectl get resourcequota -n <namespace de workspace>` : `weebo-quota`, `requests.storage: 20Gi/100Gi`, `pods: 0/20` | sonde du 2026-11-29 | §2.4, §4.2 |
| R6 | `2.argo/helm/che/sub/templates/che-cluster.yaml:143` (`CHE_OIDC_USERNAME__CLAIM: "preferred_username"`) ; `2.argo/helm/che/hardening/values.yaml:893-900` (namespace `dev-ws-<username>`) | weebo-si `8fb775dc` | §4.1 |
| R7 | DevWorkspace Operator : `pkg/library/projects/clone.go` (`ProjectClonerContainerName = "project-clone"`) ; `pkg/constants/metadata.go` (`DevWorkspaceIDLabel = "controller.devfile.io/devworkspace_id"`) ; `project-clone/main.go` (une erreur de clone est journalisée, « Encountered error while setting up project », puis `os.Exit(0)` ; le journal est aussi copié dans `$PROJECTS_ROOT/project-clone-errors.log` ; aucun message de terminaison) | `devfile/devworkspace-operator`, branche `main`, lu le 2026-11-29 ; la version déployée sur le cluster n'a pas été comparée | §1, §2.2, §4.2, §5.1 |
| R8 | Che dashboard : `src/Routes/index.tsx` (`IDE_LOADER = '/ide/:namespace/:workspaceName'`), `src/index.tsx` (`createHashHistory`) | `eclipse-che/che-dashboard`, branche `main`, lu le 2026-11-29 | §4.2 |
| R9 | `kubectl auth can-i` pour l'identité d'un utilisateur dans son namespace de workspace : `get resourcequotas`, `list resourcequotas` → non ; `get persistentvolumeclaims`, `list events` → oui | sonde du 2026-11-29 | §4.2, §5.2, §12 |
| R10 | `2.helm/user-app/templates/dev-ns.yaml:28-46` : un `RoleBinding` par utilisateur et par `ClusterRole`, sujet `labsso:<e-mail>`, dans `dev-ws-<username>` | weebo-si `8fb775dc`, lu le 2026-11-29 | §6.2, §13 |
| R11 | `0.docs/content/docs/platform/index.mdx:32-245` : les règles citées par leur nom (P8, H1, H13, H14) | weebo-si `8fb775dc` | §1, §3, §5.2, §6.3 |

Sans entrée ici, une affirmation est le raisonnement des auteurs. C'est le
cas du texte de l'erreur de clone, du préfixe de l'adresse de Che, et de
toutes les observations de §6.P, qui sont des
prévisions.
