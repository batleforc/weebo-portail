# Plan d'implémentation des RFC 0007, 0008 et 0009

Écrit le 2026-11-29, après la revue finale des trois RFC. Les RFC disent
quoi construire et pourquoi ; ce plan dit dans quel ordre, et ce qui prouve
qu'un lot est fini. Chaque lot laisse l'arbre vert et se livre seul.

Notation : « 0007·2 » est la phase 2 de la RFC 0007 (son §16).

## Reprise dans une nouvelle session

La session qui a écrit ce plan a été fermée. Une session qui reprend n'a
que ce fichier et les RFC : tout ce qu'il faut savoir est ici.

- **État au 2026-11-29** : les trois RFC sont relues, corrigées et
  `Accepted` ; ce plan est validé ; **aucun code n'existe**, rien n'est
  commité (`docs/rfc/` et ce fichier sont non suivis, sur `main`).
- **Pour démarrer la nuit**, l'exploitant dit « lance ». L'orchestrateur
  lit alors ce fichier en entier et les §15 et §16 des trois RFC, crée la
  branche, fait le premier commit (RFC et plan), puis enchaîne les lots
  depuis le lot 0, selon « Protocole par lot ».
- **Pour reprendre une nuit interrompue** : lire `docs/rapport-nuit.md` et
  `git log main..feat/rfc-0007-0009`, puis repartir du premier lot sans
  commit.

### Consignes de l'exploitant, toutes

1. Le portail n'emprunte aucune identité : il agit avec le jeton de
   l'utilisateur. **Pas d'usurpation d'identité**, sauf dans les tests, et
   uniquement dans les tests.
2. Le cluster n'est pas touché cette nuit ; weebo-si et les quatre dépôts
   décrits reçoivent des fichiers, non commités, non appliqués.
3. Commits autorisés dans ce dépôt, signés avec sa clé, parce que c'est un
   début de projet et que tout sera relu. Jamais de `git push`.
4. Vider `target/` régulièrement.
5. `docs/` en markdown simple.
6. Un sous-agent par lot, en série.
7. Le groupe qui lit le catalogue public est `labsso:weebo_user`,
   configurable ; les droits que l'opérateur peut créer sont bornés par une
   politique d'admission ; le droit de lire `WorkspaceUsage` est posé par
   le chart `user-app` de weebo-si ; le Build d'une brique exige la
   confirmation du dépôt par son descripteur.
8. Règles du `CLAUDE.md` du dépôt : mise pour tout outil, une tâche
   Taskfile avec `desc` pour toute commande, utoipa et Scalar côté Rust,
   client HeyApi côté front, `task audit`, `Containerfile` multi-étapes,
   commits conventionnels, dernières versions sans CVE.

## Exécution de nuit (2026-11-29)

Décidé avec l'exploitant le 2026-11-29. Ces règles priment sur le reste du
plan pour la nuit.

### Ce que « tout fonctionne » veut dire au réveil

- Pour chaque lot terminé : le code, ses tests et son chart sont dans ce
  dépôt, et `task lint`, `task test`, `task audit` et `task chart:test`
  sont verts.
- **Rien n'est déployé.** Le cluster n'est pas touché. Les observations de
  §6.P des RFC, qui se voient sur le cluster, restent à jouer au réveil :
  le rapport de nuit liste lesquelles.
- La nuit s'arrête au premier lot qui ne passe pas au vert. Douze lots en
  une nuit est un plafond, pas une promesse : l'ordre des lots est l'ordre
  de priorité.

### Périmètre

| Où | Ce qui est permis |
| --- | --- |
| `weebo-portail` | tout, commits compris |
| `weebo-si` | fichiers écrits, **ni commités ni appliqués** |
| `dev-cli`, `weebodevimage`, `Weebo4`, `weebodevhub` | la ligne `owner: weebo` de `catalog-info.yaml`, non commitée |
| `weebo-operator-kit`, `weebo-si-hardening`, autres dépôts | lecture seule |
| cluster, Dex, Vault, forges, GitHub | **rien** : ni `kubectl apply`, ni `helm install`, ni `git push`, ni appel d'API authentifié |

### Commits

- L'exploitant autorise les commits dans ce dépôt pour ce démarrage de
  projet : tout sera relu. Cela ne vaut ni pour les autres dépôts, ni
  au-delà de cette nuit.
- Branche `feat/rfc-0007-0009`, créée depuis `main`. Jamais poussée.
- Un commit conventionnel par lot (`feat(catalog): …`), terminé par
  `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- **Les commits sont signés avec la clé de l'exploitant** (`commit.gpgsign`
  est actif, la clé est enregistrée), avec `--signoff`.
- Une signature ne doit jamais bloquer la nuit sur une demande de phrase
  de passe. Avant chaque commit, l'orchestrateur teste la clé sans rien
  demander :
  `echo x | gpg --batch --pinentry-mode error -u <clé> --clearsign`.
  Si le test passe, commit signé. S'il échoue (phrase de passe sortie du
  cache de l'agent), commit avec `--no-gpg-sign`, noté dans le rapport ;
  au réveil, `git rebase --signoff -S main` signe ce qui ne l'est pas.
- Le 2026-11-29 à la préparation, ce test **échouait** (« Pas de
  pinentry ») : la clé n'était pas déverrouillée dans l'agent. Voir
  « Avant d'aller dormir ».
- `cog verify` et `gitleaks` sont lancés à la main avant chaque commit.
- Le premier commit porte les trois RFC et ce plan, tels que relus.

### Protocole par lot

Un sous-agent neuf par lot, en série, jamais deux à la fois sur l'arbre.
L'orchestrateur ne code pas : il lance, vérifie, commite.

1. **Brief** de l'agent : le numéro du lot, sa section de ce plan, les
   sections de RFC qu'elle cite, les règles de périmètre ci-dessus, les
   skills de la maison à charger (`weebo-good-practice`, `weebo-testing`,
   `weebo-api-contract`, `weebo-taskfile-mise`, `weebo-containerfile`,
   `weebo-security`, et `batlehub-design` pour l'interface), et l'opérateur
   à imiter : `/var/mnt/data/git/weebo-si-operator/weebo-forgejo`.
2. L'agent écrit le code et **ses tests avec lui**, dont un test négatif
   par ligne de menace du lot.
3. **Barrière**, rejouée par l'orchestrateur lui-même, pas crue sur
   parole : `task lint`, `task test`, `task audit`, `task chart:test`,
   `task recu` sans diff. Une sortie de commande, pas un résumé.
4. Rouge : l'agent est relancé avec la sortie exacte, **deux fois au
   plus**. Toujours rouge : la nuit s'arrête là, l'arbre est laissé tel
   quel, non commité, et le rapport dit pourquoi.
5. Vert : commit, une ligne dans le rapport, ménage du disque (ci-dessous),
   lot suivant.

### Le dossier `target` et le disque

Consigne de l'exploitant : `target/` grossit vite et doit être vidé
régulièrement.

- Après **chaque** lot commité : `du -sh target` noté dans le rapport, puis
  `cargo clean` si `target/` dépasse 15 Gio.
- Même règle pour `fuzz/target` et tout `target/` de sous-dossier ; les
  cibles de fuzz tournent 60 s au plus par cible pendant la nuit.
- Avant de lancer un lot : s'il reste moins de 40 Gio libres sur
  `/var/mnt/data`, `cargo clean` d'abord ; s'il en reste toujours moins de
  20, la nuit s'arrête.
- En fin de nuit, quel que soit l'état : `cargo clean`, et `ui/node_modules`
  supprimé s'il dépasse 2 Gio. Seul le `target/` de ce dépôt est touché,
  jamais celui d'un autre dépôt.
- Le profil de `.example/Cargo.toml` (peu d'infos de débogage) est repris
  tel quel : c'est ce qui limite la taille.

Interdits pendant la nuit : désactiver ou supprimer un test pour passer au
vert, `#[ignore]`, `--no-verify`, une exception d'audit, un `unwrap` sans
`#[expect(…, reason)]`, une dépendance avec une CVE connue, sortir du
périmètre. Devant l'un de ces murs, l'agent s'arrête et le dit.

### Ce qui remplace, cette nuit, ce qui demande le monde réel

| La RFC demande | Cette nuit | Reste à faire au réveil |
| --- | --- | --- |
| OIDC contre un Dex de test | un émetteur OIDC factice en mémoire, clés de test | connexion réelle par Dex |
| Forgejo réel en conteneur | réponses enregistrées, écrites d'après les docs des forges | vérifier contre `git.weebo.poc` |
| GitHub App, GitLab | réponses enregistrées | créer l'App, ses permissions, son secret |
| audit, quota, suppression en cascade | non testés (envtest ne les a pas) | §6.P sur le cluster |
| identités par utilisateur dans envtest | usurpation, **dans la crate de test seulement** | — |
| faits « à confirmer » des RFC | non sondés ; le code prend l'hypothèse la plus fermée | les sept sondes de la RFC 0007 §15 |
| images | `Containerfile` écrit, construit par `podman build` si le temps le permet | scan `trivy` de l'image |

### Rapport de nuit

`docs/rapport-nuit.md`, écrit au fil de l'eau : par lot, son état (vert,
arrêté), le commit, les sorties de la barrière, les écarts avec les RFC,
les hypothèses prises, et la liste des gestes du réveil dans l'ordre.

### Avant d'aller dormir (l'exploitant)

- Lancer la session dans un mode de permission qui ne demande rien pour
  les commandes locales : à la première question sans réponse, la nuit
  s'arrête.
- **Déverrouiller la clé de signature pour la nuit.** Le cache de l'agent
  GPG dure peu par défaut. Dans `~/.gnupg/gpg-agent.conf` :
  `default-cache-ttl 43200` et `max-cache-ttl 43200`, puis
  `gpgconf --reload gpg-agent`, puis une signature à la main pour saisir la
  phrase de passe (`echo x | gpg --clearsign`). Sans cela les commits de la
  nuit ne seront pas signés, et seront à signer au réveil.
- Empêcher la mise en veille de la machine.
- 124 Gio libres sur `/var/mnt/data` au 2026-11-29 : suffisant.

### Vérifié le 2026-11-29 sur cette machine

`cargo`, `pnpm`, `helm`, `kubeconform`, `podman`, `cargo-fuzz`,
`cargo-audit`, `cargo-deny`, `trivy`, `go`, `clang` et `libclang.so`
présents ; binaires d'envtest présents (`etcd`, `kube-apiserver`) ; le kit
se récupère par son dépôt git (étiquette `v0.33.0`) ; crates.io et le
registre npm répondent. Aucun contexte `kubectl` dans ce shell, ce qui
convient au périmètre.

## Vue d'ensemble

```mermaid
flowchart LR
    L0["Lot 0<br/>socle"] --> L1["Lot 1<br/>Briques<br/>0007·1"]
    L1 --> L2["Lot 2<br/>Projets<br/>0007·2"]
    L2 --> L3["Lot 3<br/>Santé de base<br/>0008·1"]
    L2 --> L4["Lot 4<br/>Mes workspaces<br/>0009·1 et ·2"]
    L2 --> L5["Lot 5<br/>GitHub, GitLab, public<br/>0007·3"]
    L3 --> L6["Lot 6<br/>Technologies<br/>0008·2"]
    L5 --> L7["Lot 7<br/>Build et onglets<br/>0008·3"]
    L6 --> L7
    L4 --> L8["Lot 8<br/>Volumes et quotas<br/>0009·3"]
    L8 --> L9["Lot 9<br/>Vérifier le clone<br/>0009·4"]
    L7 --> L10["Lot 10<br/>Autres briques<br/>0007·4"]
    L10 --> L11["Lot 11<br/>Interfaces, Exploitation<br/>0008·4 et ·5"]
```

Les lots 3, 4 et 5 ne dépendent que du lot 2 : ils peuvent se faire dans
n'importe quel ordre. Le lot 4 est le plus court chemin vers quelque chose
d'utile tous les jours, il ne demande rien à l'opérateur.

## Lot 0 — Socle (0007·0)

Rien de visible. Tout ce qui suit s'appuie dessus.

- `Cargo.toml` de workspace depuis `.example/Cargo.toml`, lints de
  `weebo-good-practice`, `clippy.toml` avec `disallowed-methods` sur
  `kube::Client::try_default` pour les crates du portail.
- Crates vides : `catalog-api`, et pour l'opérateur `domain`,
  `application`, `adapters-inbound`, `adapters-outbound`, `operator`,
  `crdgen`, `testkit` ; pour le portail `portal-auth`, `portal-http`.
  `ui/` en Vue 3, TypeScript strict, Vite, pnpm.
- Tâches dans `.tasks/` (`rust.yaml`, `ui.yaml`, `chart.yaml`, `test.yaml`),
  chacune avec son `desc` ; `task lint`, `task recu` (spec OpenAPI, client
  HeyApi, CRD) et `task audit` (`cargo audit`, `cargo deny`, `pnpm audit`,
  `trivy`) complétés.
- `Containerfile` multi-étapes avec cargo-chef, deux images ; CI.
- `deploy/charts/weebo-portail` et `deploy/crd`, vides mais rendus en CI.
- Dépendances de la RFC 0007 §8 choisies, versions fixées, audit vert : le
  tableau de §8 est rempli à ce moment.
- `cargo-fuzz` et `trybuild` ajoutés par mise.
- `task chart:test` : `helm lint --strict`, `helm template`, `kubeconform`,
  et les assertions sur le rendu (aucun droit pour le portail, pas de
  `secrets`, pas de verbe `impersonate`).
- `wska` : ajouter le skill `batlehub-design` au profil du dépôt.
- **Aide d'usurpation d'identité, dans la crate `testkit` de ce dépôt** :
  un client construit depuis `EnvTestCluster::kubeconfig()`, que le kit
  expose déjà, avec `Impersonate-User`. Le kit n'est donc pas modifié.
  **Elle ne sert qu'aux tests** : dépendance de test seulement, jamais dans
  le portail ni dans l'opérateur.
- Un test qui prouve le socle : envtest démarre, un utilisateur usurpé sans
  droit reçoit `Forbidden`.
- Les sept faits « à confirmer » de la RFC 0007 §15 demandent le cluster :
  ils sont listés dans le rapport, pas sondés cette nuit.

Fini quand : `task lint`, `task test`, `task audit` et `task chart:test`
sont verts sur un dépôt qui ne fait encore rien.

## Lot 1 — La page Briques (0007·1)

- CRD `Resource`. Opérateur : source `argocd`, index `catalog-index` avec
  son battement.
- Chart : `catalog-reader`, `catalog-index-reader`, leur liaison au groupe
  `public_readers_group`, la politique `catalog-operator-grants`,
  `clusterSecrets: false`, `CiliumNetworkPolicy`.
- Portail : connexion Dex, cookie de session, relais avec le jeton de
  l'appelant, page Briques, bandeau « périmé ».
- **Dans weebo-si** (fichiers écrits, non appliqués) :
  client Dex `portal` et `trustedPeers` ; secret aux
  deux chemins Vault et namespace `portal` dans le rôle Vault ; entrée de
  l'`AppProject` ; namespaces `catalog-public` et `catalog-unclaimed` ;
  label `catalog.weebo.io/visibility: public` sur les Applications ;
  `2.argo/helm/portal` ; `task docs:authflow` et `docs:netflow` relancés.
- Tests de sécurité T2, T3, T4, T9, T15, T16.

Fini quand : les observations 1, 9, 11, 12 et 13 de la RFC 0007 §6.P sont
vues sur le cluster, et une connexion à Che et un `kubectl` OIDC marchent
encore.

## Lot 2 — Les projets d'une team (0007·2)

- CRD `Component`. Source `forgejo-cr`, forge `forgejo`, confirmation de
  propriété **par emplacement**, table des réponses de forge, `status`.
- Droits de la team, partages par nom, découverte (RFC 0007 §5.4).
- Pages Projets et fiche, avec un projet `Ready=False`.
- **Dans weebo-si** : namespace `team-weebo`, son dépôt de déclaration, son
  `AppProject`, le `RoleBinding` de `catalog-operator-rbac` ; une seconde
  team et un second utilisateur pour la preuve.
- **Dans les quatre dépôts décrits** : `owner: weebo` dans leur
  `catalog-info.yaml`.
- Tests T1, T5, T6, T7 (dont la cible de fuzz), T8, T10, T11, T13, T14.

Fini quand : les observations 2, 3, 5, 6, 7, 8 et 10 de la RFC 0007 §6.P
sont vues.

## Lot 3 — Santé de base (0008·1)

`checks` dans `Component.status`, contrôle `argocd`, fiche en onglets (Code,
Déploiement), page « à faire » de la team. Test T13.

Fini quand : la page « à faire » de `weebo` montre l'Application dégradée
citée en motivation de la RFC 0007.

## Lot 4 — Mes workspaces (0009·1 et ·2)

- `[features.dashboard]`, client à cinq lectures, bloc « Mes workspaces » et
  page de détail : état, message brut, bouton vers Che.
- Contrôles `workspace-failed`, `workspace-dormant`, `workspace-contract` ;
  diagnostic `volume-mount-failed`.
- Tests T1, T4, T6, T8, T10.

Fini quand : les observations 1, 2, 5, 6 et 7 de la RFC 0009 §6.P sont vues.
Les blocs 2 et 3 de l'accueil arrivent avec le lot 7.

## Lot 5 — GitHub, GitLab et le public (0007·3)

GitHub App installée sur des dépôts choisis, forge `gitlab`, emplacements
multiples, écart de miroir, copie publique nommée `<namespace>.<nom>`,
finalizer et balayage. Le contrôle `mirror` de la RFC 0008 s'ajoute ici.

Fini quand : les observations 4 et 14 de la RFC 0007 §6.P sont vues.

## Lot 6 — Technologies (0008·2)

Analyse de `mise.lock`, `mise.toml`, `Containerfile` ; source de fin de vie
avec `eol_max_age` ; `runtime-eol`, `runtime-pinned`. Tests T6, T8, T9.
Avant d'afficher : confirmer la licence des données d'endoflife.date.

Fini quand : les observations 1, 2, 4 et 12 de la RFC 0008 §6.P sont vues.

## Lot 7 — Build et accès par onglet (0008·3)

CRD `CatalogBuild`, statuts de commit, `ci`, `lint` ; `spec.tabs` ; rôles et
droits d'onglet ; Build des briques avec confirmation ; `catalog-platform` ;
fiche d'une brique ; deux permissions de plus sur la GitHub App. Puis les
blocs « À faire sur mes projets » et « CI en échec » de la RFC 0009.
Tests T1, T2, T3, T7, T10, T11, T14.

Fini quand : les observations 3, 5 à 8, 11 et 13 à 15 de la RFC 0008 §6.P
sont vues.

## Lot 8 — Volumes et quotas (0009·3)

CRD `WorkspaceUsage`, sources Longhorn et quotas, `workspace-volume`.
**Dans weebo-si** : un `RoleBinding` de plus dans le chart `user-app`.
Test T9.

Fini quand : les observations 4 et 10 de la RFC 0009 §6.P sont vues.

## Lot 9 — Vérifier le clone (0009·4)

`tail_init_log`, masquage, `clone-volume-full`, limite de débit. Provoquer
une fois l'erreur sur un workspace de test et la garder comme fixture.
Tests T2, T3, T5, T7.

Fini quand : les observations 3, 8 et 9 de la RFC 0009 §6.P sont vues.

## Lot 10 — Les autres briques (0007·4)

Sources `angos`, `batlehub`, `authentik` ; labels dans les charts de
weebo-si ; contrôle `objects` de la RFC 0008 ; page du User Guide « Décrire
son projet ». Test T12.

## Lot 11 — Interfaces et Exploitation (0008·4 et ·5)

Kind `API`, `$text` relatif, `IngressRoute`, `api-spec`, `api-exposure` ;
puis `CatalogOperations` et le lien ClickStack. Tests T4, T5, T12.

Fini quand : les observations 9 et 10 de la RFC 0008 §6.P sont vues.

## À chaque lot

- `task lint`, `task audit` et les tests verts ; la spec OpenAPI et le
  client HeyApi régénérés (`task recu`).
- Les agents `accessibilite-check` et `eco-check` sur tout changement
  d'interface.
- La documentation du lot dans `docs/`.
- À la fin d'une RFC : sa section §18, « Révision face à l'arbre », et son
  statut `Implemented`.

## Ce qui ne dépend pas de ce dépôt

| Quoi | Où | Bloque |
| --- | --- | --- |
| Client Dex, Vault, `AppProject`, namespaces, labels | weebo-si | lot 1 |
| Namespace, dépôt et `AppProject` de la team `weebo` ; seconde team | weebo-si | lot 2 |
| `owner: weebo` dans quatre `catalog-info.yaml` | dev-cli, weebodevimage, Weebo4, weebodevhub | lot 2 |
| `RoleBinding` de `workspace-usage-reader` | weebo-si, chart `user-app` | lot 8 |
| H1 à H4 (namespaces de team, `Component` écrit par `WeeboSiProject`, avertissements sur le `DevWorkspace`) | weebo-si-hardening | rien : chaque RFC dit ce qui manque sans eux |

## Décidé avant le lot 0

- `docs/` est en markdown simple, sans site généré (2026-11-29).
- L'aide d'usurpation est dans le testkit de ce dépôt ; le kit n'est pas
  modifié.

## Les « fini quand » pendant la nuit

Chaque lot ci-dessus se termine par des observations de §6.P, qui se voient
sur le cluster. Cette nuit, un lot est fini quand sa barrière est verte et
que chaque observation citée a son équivalent en test (envtest, réponses
enregistrées, rendu du chart). Les observations elles-mêmes sont reportées
dans le rapport comme gestes du réveil.
