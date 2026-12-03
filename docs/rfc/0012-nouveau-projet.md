# RFC 0012 — Nouveau projet : un parcours qui enchaîne les offres

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Accepted (2026-11-30) — phases 1 et 2 livrées, voir §18 ; phases 3 et 4 à faire |
| Short       | Nouveau projet                                                |
| Settles     | Comment une team démarre un projet en un seul geste et une seule pull request, et comment on mesure que le self-service sert |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Fable 5.2                                              |
| Created     | 2026-11-30                                                    |
| Supersedes  | —                                                             |
| Touches     | `crates/portal-http`, `crates/domain`, `crates/adapters-inbound`, `ui`, `deploy/charts/weebo-portail`, weebo-si (`2.argo/helm/portal`, `3.git-template`), docs |
| Risk        | medium                                                        |

---

## 1. Summary

Un **parcours** est une liste ordonnée d'offres existantes, remplie par un
seul formulaire et livrée par une seule pull request. Le premier, « Nouveau
projet », enchaîne « Créer un dépôt » (RFC 0011) et « Déclarer un projet »
(RFC 0010) : le développeur donne un nom, la pull request porte les deux
fichiers, et la page de résultat dit quoi faire ensuite.

Un parcours ne fait que **préremplir** : chaque étape passe par le rendu de
son offre, inchangé, avec tous ses contrôles. Il ne donne donc rien qu'une
team n'obtienne déjà en remplissant les deux formulaires.

La RFC ajoute aussi deux mesures, livrées avant le parcours pour avoir un
point de départ : les pull requests ouvertes par offre, et le délai entre
la déclaration d'un projet et sa confirmation au catalogue.

### Before / after

```text
# aujourd'hui : un nouveau projet
1. Self-service → « Créer un dépôt » (team, organisation, nom, modèle)
2. relire et fusionner la pull request
3. Self-service → « Déclarer un projet » (retaper le nom, taper org/nom)
4. relire et fusionner la seconde pull request
5. ouvrir Che, coller l'URL du dépôt

# avec cette RFC
1. Self-service → « Nouveau projet » (team, nom)
2. relire et fusionner la pull request (deux fichiers)
3. cliquer « Ouvrir dans Che »
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        F1["formulaire dépôt"] --> PR1["PR 1"]
        F2["formulaire projet"] --> PR2["PR 2"]
    end
    subgraph W["avec cette RFC"]
        F["formulaire du parcours"] --> S["valeurs de chaque étape"]
        S --> R1["render : forgejo-repository"]
        S --> R2["render : component"]
        R1 --> PR["une PR, un commit, deux fichiers"]
        R2 --> PR
        R1 -.->|"une étape refusée : rien n'est écrit"| X["400 / 409"]
    end
```

Le parcours ne contourne aucun `render` : le trait pointillé est le refus,
qui vaut pour le parcours entier.

---

## 2. Motivation

1. **Démarrer un projet demande deux formulaires et deux pull requests.**
   Une offre rend un objet et un fichier (`Full`, `file_name` [R1]) ; la
   RFC 0011 écarte explicitement la déclaration « dans le même geste »
   [R2]. Le nom est saisi deux fois, et le dépôt une troisième fois sous la
   forme `org/nom` (champ `spec.locations[0].slug` de l'offre `component`
   [R3]).
2. **Rien ne dit si le self-service sert.** `PRODUCT.md` le reconnaît :
   « no user research beyond the three audiences ». Les compteurs d'offres
   ouvertes existent ; aucun ne compte une demande faite ni son délai.
3. **Le modèle de dépôt est presque vide.** `3.git-template/project` ne
   porte qu'un `catalog-info.yaml` et un `README.md` [R4] : ni CI, ni
   `devfile.yaml`. Le dépôt créé ne démarre pas dans Che sans travail.
4. **L'objet qui composera tout cela n'existe pas encore.**
   `WeeboSiProject` (weebo-si-hardening RFC 0016) est `Draft` [R5]. D'ici
   là, la composition doit se faire avec les offres qui existent.

---

## 3. Goals / non-goals

**Goals**

- Une team démarre un projet avec un formulaire et une pull request.
- Un parcours est de la configuration : en ajouter un ne demande pas de
  code.
- Un parcours n'élargit aucun droit ni aucun contrôle d'une offre.
- On sait combien de pull requests chaque offre et chaque parcours
  ouvrent, et en combien de temps un projet déclaré est confirmé.

**Non-goals**

- **Le premier déploiement d'une team.** L'`AppProject` `team-<team>` ne
  laisse passer que quatre kinds, et aucun pod ne tourne dans son namespace
  [R6] : une team n'a aujourd'hui nulle part où déployer par ce chemin.
  C'est l'objet de `WeeboSiProject` [R5] (question 4).
- **Remplacer `WeeboSiProject`.** Quand il existera, « Nouveau projet »
  deviendra un parcours d'une étape, par un changement de valeurs.
- **Un moteur de modèles.** La substitution est `{id}` remplacé par la
  valeur d'un champ : ni condition, ni boucle, ni fonction.
- **Des étapes qui dépendent du résultat d'une autre.** Tout est rendu
  avant la première écriture ; aucune étape n'attend un objet du cluster.
- **Créer le workspace Che.** Le portail donne un lien ; Che crée le
  workspace sous l'identité de la personne (principe 3 de `PRODUCT.md`).
- **Modifier ou retirer un projet** : v1 crée seulement, comme la
  RFC 0010.

---

## 4. User-facing design

### 4.1 Configuration

Dans les valeurs du chart, à côté des offres :

```yaml
selfService:
  paths:
    - id: nouveau-projet
      title: "Nouveau projet"
      fields:
        - { id: name, label: "Nom", type: dns-label, required: true }
      steps:
        - offer: forgejo-repository
          values:
            metadata.name: "{name}"
            spec.organizationRef.remoteName: "{team}"
        - offer: component
          values:
            metadata.name: "{name}"
            "spec.locations[0].slug": "{team}/{name}"
      links:
        - { label: "Ouvrir dans Che", url: "https://cde.dev.weebo.poc/#https://git.weebo.poc/{team}/{name}" }
```

- **Absent ou vide : aucun parcours**, l'onglet est celui d'aujourd'hui.
- Un champ de parcours a `id`, `label`, `type`, `required`, `values`,
  `default`, `names` : les mêmes sens que dans `OfferField` [R1], sans
  `path` ni `same_as`. Types permis : `dns-label`, `enum`, `int`, `bool`.
  Ni `text` ni `slug` : une valeur substituée ne porte jamais de `/` ni
  d'espace (T2).
- `{team}` est la team choisie ; `{id}` la valeur d'un champ du parcours.
- Un champ d'offre que l'étape ne nomme pas prend son défaut : le dépôt
  naît privé et protégé (défauts de la RFC 0011).
- `links` : affichés après l'ouverture de la pull request. L'URL commence
  par `https://` et son hôte ne contient aucun `{…}` (T5).
- Bornes : 8 parcours, 4 étapes, 8 champs, 4 liens.

### 4.2 Behaviour rules

- **Un parcours est ouvert pour une team si toutes ses étapes le sont.**
  Sinon il est fermé, avec la raison de la première étape fermée.
- **Tout ou rien.** Les étapes sont rendues dans l'ordre ; à la première
  qui échoue, la réponse est son erreur et rien n'est écrit.
- **Un fichier existe déjà sur `main`** : s'ils existent tous avec le même
  contenu, la demande est déjà faite (`Published::Already`, règle de la
  RFC 0010) ; si une partie seulement existe, refus `exists` qui nomme le
  fichier.
- **Une pull request** : branche `selfservice/<nom>-<suffixe>`, un commit,
  titre `Self-service : Nouveau projet <nom> (team <team>)` (sur le modèle
  de `title_of` [R1]).
- **Une offre seule reste demandable** : le parcours ne retire rien.
- **Sans phase 2** (`openPullRequests: false`) : le parcours rend les
  fichiers l'un sous l'autre, à coller à la main, comme une offre.

### 4.3 Validation

Refusé au démarrage du portail :

| Condition | Rationale |
| --- | --- |
| `{x}` qui n'est ni `team` ni un champ du parcours | une valeur vide partirait dans un objet |
| champ de type `text` ou `slug` | T2 |
| `links[].url` hors `https://`, ou `{…}` dans l'hôte | T5 |
| deux étapes sur la même offre, plus de 4 étapes, 8 champs | une offre rend un fichier par nom ; bornes |
| identifiant de parcours égal à celui d'un autre | ambigu |

Avertissements :

| Condition | Behaviour | Surfaced in |
| --- | --- | --- |
| une étape nomme une offre absente du cluster | parcours fermé pour tous, raison `UnknownOffer` | l'onglet (ligne fermée) et le journal du portail au premier chargement |
| une étape pose un chemin que l'offre n'a pas | rendu refusé `invalid_field` | sous le formulaire ; test `every_shipped_path_matches_its_offers` en CI |

Les offres vivent dans le cluster (`SelfServiceOffer`), lues avec le jeton
de la personne : le portail ne peut pas les vérifier au démarrage.

### 4.4 API surface

| Method | Path | Auth | Who may call | Limit |
| --- | --- | --- | --- | --- |
| GET | `/api/v1/self-service/offers` (réponse : `paths[]` en plus) | session | toute personne connectée | inchangée |
| POST | `/api/v1/self-service/paths/render` | session, origine | membre de la team | 30/min, partagée avec `render` |
| POST | `/api/v1/self-service/paths/pull-requests` | session, origine | membre de la team | 6/min, partagée avec `pull-requests` |

Handlers `render_path` et `open_path_pull_request` (utoipa), client HeyApi
régénéré. Corps : `{ path, team, values }`. Les deux routes passent par
`checked` [R1] : origine, débit, corps, team, appartenance, dans cet ordre.

### 4.5 Mocks

**Onglet — liste**

```text
SELF-SERVICE                                          team : [ weebo ▾ ]

PARCOURS
  Nouveau projet        Créer un dépôt, puis Déclarer un projet     [ Ouvrir ]

OFFRES
  Déclarer un projet                                               [ Ouvrir ]
  Créer un dépôt                                                   [ Ouvrir ]
```

Décide : les parcours d'abord, chacun avec la liste de ses étapes en
mots ; les offres restent visibles.

**Formulaire — nominal**

```text
SELF-SERVICE › NOUVEAU PROJET                         team : weebo

Nom *                  [ mon-service                ]

Ce parcours demande :
  1. Créer un dépôt        weebo/mon-service, privé, modèle project
  2. Déclarer un projet    mon-service → forgejo weebo/mon-service

[ Demander ]
```

Décide : le récapitulatif dit ce qui sera créé avant le clic, défauts
compris.

**Résultat**

```text
Pull request n°14 ouverte sur weebo/platform (2 fichiers).
  selfservice-repository-mon-service.yaml
  selfservice-component-mon-service.yaml

Après la fusion :
  → Ouvrir dans Che
```

Décide : les suites sont des liens, sous la pull request, jamais un geste
du portail.

**Parcours fermé**

```text
  Nouveau projet        fermé pour weebo : Créer un dépôt — NotInAppProject
```

Décide : la raison nomme l'étape, avec le mot de la RFC 0010.

**Erreur d'une étape**

```text
Nom *                  [ portal                     ]
                       [rouge] Déclarer un projet : selfservice-component-
                       portal.yaml existe déjà sur main.
```

Décide : l'erreur d'une étape s'affiche sous le champ du parcours qui l'a
nourrie, préfixée du titre de l'offre.

---

## 5. Architecture

### 5.1 Le parcours préremplit, l'offre décide

```mermaid
flowchart TD
    F["champs du parcours"] --> T{"typés ? (dns-label, enum, int, bool)"}
    T -->|non| E1["400 sous le champ"]
    T -->|oui| S["substitution {id}, {team}"]
    S --> L["pour chaque étape : render(offre, valeurs)"]
    L --> O{"offre ouverte, names, interdits, schéma du CRD ?"}
    O -->|non| E2["l'erreur de l'offre, rien d'écrit"]
    O -->|oui, toutes| P["publish : un commit, N fichiers"]
```

Invariant : **parce que chaque étape passe par `render` [R1] sans
changement, un parcours ne produit aucun objet qu'un membre de la team ne
puisse produire avec le formulaire de l'offre.** Le parcours vit dans la
configuration du portail, pas dans un CRD : l'opérateur du catalogue ne
change pas.

### 5.2 Une pull request, un commit

```mermaid
sequenceDiagram
    participant B as navigateur
    participant P as portail
    participant F as Forgejo
    B->>P: POST paths/pull-requests
    P->>P: rend toutes les étapes
    P-->>B: URL d'autorisation, cookie de flux (parcours, champs)
    B->>F: autorise
    F-->>P: callback (code)
    P->>P: rend à nouveau toutes les étapes
    P->>F: POST /repos/{team}/platform/contents (N fichiers, nouvelle branche)
    P->>F: POST /repos/{team}/platform/pulls
    P-->>B: résultat et liens
```

Toujours deux écritures (§6.2 de la RFC 0010) : Forgejo écrit plusieurs
fichiers en un commit par `POST /repos/{owner}/{repo}/contents`
(`ChangeFilesOptions.files`) [R7]. Le cookie de flux garde le parcours et
ses champs, jamais le YAML, comme `Flow` aujourd'hui [R1].

---

## 6. Detailed design

### 6.1 `domain`

- `PathSpec`, `PathField`, `PathStep` et `check_path` : les règles du
  §4.3, à côté de `check_offer` (`crates/domain/src/self_service.rs`).
- `step_values(path, team, fields)` : type chaque champ avec `typed` et
  `named` (existants), puis rend la table `chemin → valeur` de chaque
  étape. Pure, cible de fuzz.

### 6.2 `portal-http`

- `SelfServiceConfig` gagne `paths` [R8] ; `config::parse` appelle
  `check_path`.
- `render_path` : `checked`, `step_values`, puis `render` par étape.
- `Flow` gagne `path: Option<String>` ; `finish` rend alors par étape.
- `Publication` porte `files: &[(fichier, yaml)]` au lieu de `file` et
  `yaml` ; `create_file` devient l'appel à plusieurs fichiers, `is_ours`
  vérifie chacun (`crates/portal-http/src/forge.rs` [R9]). Une offre seule
  passe par le même code avec un fichier (question 1).
- Compteur `weebo_portal_selfservice_pull_requests_total{target,outcome}`
  là où `finish` choisit son `outcome`.

### 6.3 `adapters-inbound`, `application`

- Histogramme `weebo_catalog_component_ready_delay_seconds` : à la passe
  où un `Component` est confirmé pour la première fois
  (`status.descriptor` absent avant, présent après), `maintenant −
  metadata.creationTimestamp`. À côté de `PassMetrics`
  (`crates/adapters-inbound/src/lib.rs`).

### 6.4 UI

- `SelfServicePage.vue` : la section « Parcours », le récapitulatif des
  étapes, la liste des fichiers et des liens au résultat.

### 6.5 weebo-si

- `2.argo/helm/portal` : le parcours dans `selfService.paths`.
- `3.git-template/project` : un `devfile.yaml` et une CI minimale
  (question 3).

### 6.P Proof against a real client

Client : Chrome sur `portal.weebo.poc`, `git.weebo.poc` (Forgejo 16.0.7),
Argo CD, Che sur `cde.dev.weebo.poc`. Suites : `crates/portal-http/tests/
self_service.rs` avec la Forgejo enregistrée du testkit.

1. Team `weebo`, nom `essai` → une pull request n°N sur `weebo/platform`,
   un commit, deux fichiers ; après fusion, `git.weebo.poc/weebo/essai`
   existe et `kubectl get component essai -n team-weebo` est `Ready` à la
   passe suivante.
2. Refus d'une étape : nom `portal`, dont le `Component` existe → 409
   `exists`, et le journal de Forgejo ne montre **aucun** `POST` sur
   `weebo/platform` : le dépôt n'est pas demandé non plus.
3. Refus d'appartenance : un membre de `mobile` poste `team: weebo` → 403
   `not_member` avant toute lecture d'offre.
4. Parcours fermé : `forgejoRepositories.enabled: false` → la ligne dit
   « Créer un dépôt — NotInAppProject », `paths/render` répond 409.
5. Lien : « Ouvrir dans Che » ouvre `weebo/essai` dans un workspace.
6. Mesures : `weebo_portal_selfservice_pull_requests_total{target=
   "nouveau-projet",outcome="opened"}` vaut 1 ; l'histogramme de
   confirmation a un point.

**Deliberately untouched**, so reviewers do not go looking:

- `crates/catalog-api`, `crates/operator`, les CRD — un parcours n'est pas
  un objet du cluster.
- `render` et `check_offer` — aucune règle d'offre ne change.
- weebo-forgejo — rien : les deux objets sont ceux des RFC 0010 et 0011.

---

## 7. Security

**Rating:** medium — deux routes d'écriture nouvelles, qui réutilisent
tous les contrôles des deux existantes ; l'appel d'écriture vers Forgejo
change de forme.

### 7.1 Threat model

Entrées non fiables : les champs du parcours, l'identifiant du parcours,
la team. La configuration des parcours est de confiance (weebo-si, relu).

```mermaid
flowchart LR
    B["non fiable : navigateur"] -- "session, origine, appartenance" --> P["portail"]
    P -- "jeton de la personne" --> K["apiserver : offres"]
    P -- "jeton OAuth de la personne" --> F["Forgejo : dépôt team"]
```

Aucune frontière nouvelle : les trois sont celles de la RFC 0010.

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Élévation : un parcours pose un champ qu'une offre interdit (`spec.ownerRef`…) ou une organisation hors `names` | configuration, formulaire | chaque étape passe par `render` : `FORBIDDEN`, `named`, schéma du CRD [R1] | aucun |
| T2 | Tampering : une valeur substituée change la forme d'une autre (`{team}/{name}` avec un `/` de plus) | formulaire | champs de parcours typés avant substitution, `text` et `slug` refusés au démarrage (`check_path`) ; la valeur finale est retypée par l'offre | aucun |
| T3 | Tampering : écriture partielle, un dépôt demandé sans son projet | Forgejo | toutes les étapes rendues avant l'écriture ; un seul commit [R7] | Forgejo en panne entre le commit et la PR : repris par « Réessayer », règle existante |
| T4 | Élévation : demander pour une team dont on n'est pas | routes | `checked` → `member` avant toute lecture [R1] | aucun |
| T5 | Spoofing : un lien du résultat mène ailleurs | `links` | `https://` et hôte sans `{…}`, vérifiés au démarrage ; valeurs en `dns-label` ; rendu par `safeHref` de l'UI | la configuration elle-même, relue dans weebo-si |
| T6 | Déni de service : un rendu en coûte quatre | routes | 4 étapes au plus ; limites partagées avec `render` et `pull-requests` (`RENDERS_PER_MINUTE`, `PULL_REQUESTS_PER_MINUTE` [R1]) | accepté |
| T7 | Divulgation : un nom de projet ou une personne dans une étiquette de métrique | métriques | `target` est un identifiant de configuration, `outcome` un mot fixe ; l'histogramme n'a pas d'étiquette | aucun |
| T8 | CSRF sur les routes nouvelles | routes | `origin_ok` dans `checked` [R1] | aucun |

### 7.2 Authentication and authorisation

Session, origine et appartenance à la team, par `checked`. Un contrôle
contourné sur le parcours ne donne rien : les contrôles sont dans `render`,
puis dans la relecture de la pull request, puis dans weebo-forgejo.

### 7.3 Input handling and injection

Champs typés (`dns-label`, `enum`, `int`, `bool`), 256 octets au plus
(`MAX_VALUE`). La substitution est un remplacement de chaîne : pas de
gabarit, pas d'évaluation. Le YAML est rendu par `to_yaml` depuis un objet,
jamais par concaténation.

### 7.4 Secrets and cryptography

Aucun secret nouveau. Le jeton OAuth de la personne est obtenu, utilisé
pour deux écritures et jeté, comme aujourd'hui ; sa durée de vie n'est pas
touchée (RFC 0010, décision 26).

### 7.5 Abuse and resource exhaustion

T6. Le corps reste borné à 64 Kio, le cookie de flux à 4000 octets (il
porte moins qu'aujourd'hui : les champs du parcours, pas ceux de chaque
offre).

### 7.6 Existing defences that still hold

`main` protégé sur le dépôt « team », refus des comptes admin de Forgejo
(`is_admin`), `AppProject` par team, politiques de weebo-forgejo, quotas
par namespace.

---

## 8. Supply chain

Aucune dépendance, image, action ni outil nouveau : `opentelemetry` est
dans le graphe depuis les métriques du portail, et l'appel à plusieurs
fichiers utilise `reqwest`, déjà lié. `task audit` est inchangé.

---

## 9. Data and privacy

| Data | Personal? | Where stored | Retention | Who can read it | Leaves the instance? |
| --- | --- | --- | --- | --- | --- |
| compteur de PR par offre ou parcours | non : ni personne, ni team, ni nom | mémoire du portail, puis le collecteur | celle du collecteur | exploitant | non |
| délai de confirmation | non : une durée sans étiquette | idem | idem | exploitant | non |

La mesure d'usage est volontairement agrégée : elle dit si une offre sert,
jamais qui s'en sert. L'auteur d'une pull request est déjà dans Forgejo.

---

## 10. Operability

### 10.1 Observability

- **Metrics** : `weebo_portal_selfservice_pull_requests_total{target,
  outcome}` (`target` : au plus 32 offres et 8 parcours ; `outcome` : les
  mots de `finish`) ; `weebo_catalog_component_ready_delay_seconds`.
  Critère de succès de cette RFC, lu sur ces deux séries (question 7).
- **Logs and audit trail** : la ligne `self-service` existante gagne
  `path` ; la pull request reste la trace.
- **Alerts** : aucune nouvelle ; « Connexion cassée » de
  `docs/metriques.md` couvre le callback.

### 10.2 Failure modes

| Failure | Detected by | Behaviour (fail open / closed) | Recovery |
| --- | --- | --- | --- |
| une offre d'une étape fermée ou absente | ligne fermée dans l'onglet | fermé : parcours entier | ouvrir l'offre |
| Forgejo en panne avant le commit | `forge_down` | fermé : rien d'écrit | « Réessayer » |
| Forgejo en panne entre le commit et la PR | `forge_down` | la branche existe ; `is_ours` la reconnaît | « Réessayer » ouvre la PR |
| le projet est déclaré avant que le dépôt existe | `Component` non `Ready` | attendu : confirmé à une passe suivante | aucune action (question 6) |
| le dépôt est refusé par weebo-forgejo après fusion | `team-<team>` en erreur de synchro | le `Component` reste non confirmé | corriger et repousser |

### 10.3 Performance and capacity

Un rendu de parcours coûte un rendu par étape : au plus quatre lectures
d'offre et quatre validations de schéma, dans le délai de 10 s existant.
Une écriture de moins qu'avec deux demandes séparées.

---

## 11. Other concerns

- **Accessibility** : le récapitulatif des étapes est une liste ordonnée ;
  l'erreur d'une étape est reliée au champ par `aria-describedby` ; les
  liens du résultat ont un libellé qui dit où ils mènent (§4.5).
- **Internationalisation** : le portail n'a que le français.
- **Compliance** : aucun contrôle touché.
- **Licensing** : inchangé.
- **Documentation** : `docs/self-service.md` (les parcours),
  `docs/metriques.md` (les deux séries), les commentaires des valeurs.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Ne rien faire, attendre `WeeboSiProject` | RFC `Draft` depuis le 2026-10-06 [R5] ; d'ici là deux PR par projet, et aucune mesure |
| Enchaîner dans l'UI seulement (seconde offre préremplie après la première) | aucun code serveur, mais toujours deux PR et deux relectures ; le projet peut rester à moitié fait |
| Une offre qui rend deux objets | change le contrat `SelfServiceOffer` (CRD, opérateur, état par team) pour un cas de présentation |
| Une offre « Nouveau projet » écrite en dur | le prochain parcours redemande du code |
| Le portail crée le dépôt puis déclare le projet lui-même | lui donnerait un droit d'écriture ; contraire à la RFC 0007 |
| Un moteur de modèles (conditions, fonctions) | une surface d'injection pour un besoin que `{id}` couvre |

---

## 13. Rollout and compatibility

- **Default behaviour** : sans `selfService.paths`, rien ne change.
- **Migration** : aucune donnée. L'appel d'écriture d'une offre seule
  change de forme si la question 1 est tranchée « oui ».
- **Operator prerequisites** : les deux offres ouvertes pour la team ;
  pour le lien, l'accès de Che à Forgejo (question 5).
- **Rollback** : retirer `paths` des valeurs ; un portail plus ancien
  refuse une configuration qui en porte (`deny_unknown_fields`), donc
  retirer **avant** de revenir en arrière. Les pull requests ouvertes
  restent.
- **Feature flag** : la liste elle-même, vide par défaut.

---

## 14. Test plan

- **Unit** (`crates/domain`) : `check_path` (chaque ligne du §4.3),
  `step_values` (substitution, défauts, `{team}`).
- **Integration** (`crates/portal-http/tests/self_service.rs`) : rendu du
  parcours, PR à deux fichiers contre la Forgejo enregistrée, reprise
  après coupure entre le commit et la PR, « déjà fait ».
- **Proof** : §6.P.
- **Security** : T1 (parcours qui pose `spec.ownerRef` → `invalid_field`,
  rien d'écrit) ; T2 (champ `text` refusé au démarrage ; cible de fuzz
  `step_values` : aucune valeur de sortie ne contient un caractère absent
  des entrées typées) ; T3 (seconde étape refusée → aucun `POST` reçu par
  la Forgejo enregistrée) ; T4 (`not_member` avant toute lecture) ; T5
  (lien `http://` ou hôte `{name}.example` refusé au démarrage) ; T6
  (cinq étapes refusées ; 31ᵉ rendu → 429) ; T7 (les étiquettes après une
  demande : ni nom ni e-mail, sur le modèle de `tests/metrics.rs`) ; T8
  (origine étrangère → 403).
- **Audit** : `task audit` inchangé.
- **Existing suites** : toute `self_service.rs` (une offre seule se
  comporte comme avant), `every_shipped_offer_matches_its_crd`, le rendu
  du chart.

---

## 15. Decisions and open questions

### Resolved

L'exploitant a donné le go d'implémentation le 2026-11-30 : les questions
1 et 2, qui bloquaient le code, suivent la recommandation du brouillon. Il
a tranché les questions 3 à 7 le même jour, une fois lus les faits de
weebo-si.

1. **Une offre seule passe-t-elle aussi par l'appel à plusieurs
   fichiers ?** **Oui** : un seul chemin d'écriture ; rien n'était validé
   contre le vrai Forgejo, il n'y avait rien à préserver.
2. **Quelle organisation ?** **`{team}` seulement en v1** : le
   `catalog-info.yaml` du modèle pose `owner: ${REPO_OWNER}` [R4], faux
   dans une organisation `<team>-…`. C'est une valeur du parcours, pas du
   code : la changer ne demande pas de livraison.

3. **Que porte le modèle `project` ?** **Un `devfile.yaml` minimal, ni CI
   ni `Containerfile`** (2026-11-30). Contre la recommandation du
   brouillon pour la CI : aucun runner n'est déclaré pour `git.weebo.poc`
   [R10], un workflow ne s'exécuterait jamais et laisserait croire qu'un
   contrôle existe. Le `Containerfile` attend qu'un déploiement existe.
4. **Le premier déploiement.** **Hors périmètre, porté par la RFC 0016 de
   weebo-si-hardening** [R5]. Pas de chemin intermédiaire : il faudrait
   décider deux fois où tournent les pods d'une team.
5. **Le lien Che.** **Gardé dans les valeurs du parcours ; sa forme est la
   première observation de la phase 4.** Che connaît Forgejo par OAuth et
   chaque utilisateur d'une team à workspaces reçoit un jeton Forgejo
   [R11] ; la forme `https://<che>/#<url du dépôt>` n'est utilisée nulle
   part et n'a pas pu être vérifiée dans le che-server modifié. La team
   `mobile` n'a pas de workspace : son lien ne mène à rien, défaut accepté
   plutôt que des liens conditionnels par team.
6. **Le lecteur du catalogue lit-il un dépôt de projet privé tout juste
   créé ?** **Non, aujourd'hui ; `includesAllRepositories: true` sur
   `platform-readers` devient un prérequis de la phase 3.** L'équipe n'est
   rattachée qu'à `<team>/platform` [R12]. Coût accepté : le bot lit tous
   les dépôts des organisations `weebo` et `mobile`. Les organisations
   `<team>-*` n'ont pas cette équipe : limite connue de la RFC 0011, hors
   de celle-ci, notée dans `docs/self-service.md`.
7. **Les seuils du succès.** **Au moins une demande aboutie par team et
   une médiane de confirmation sous 30 minutes, sur 30 jours, en
   observation et non en alerte.** Le délai mesuré est « `Component` créé
   → confirmé », sans le temps de relecture. Une seule relecture, 30 jours
   après le déploiement, consignée au §18 ; pas de tableau de bord. Avec
   deux teams, le premier seuil dit que le chemin fonctionne, pas qu'il
   sert : à reformuler quand il y en aura plus.

### Still open

Aucune.

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | Les deux mesures (§6.2, §6.3) et leur page de doc. Utile seule : donne le point de départ avant le parcours |
| 2 | `check_path`, `step_values`, les deux routes, l'écriture à plusieurs fichiers, l'UI, les tests du §14. Les contrôles et la surface arrivent ensemble |
| 3 | Après une release du portail (une version antérieure refuse `paths`), weebo-si en un seul changement : la version du chart, `includesAllRepositories: true` sur `platform-readers`, le `devfile.yaml` du modèle, le parcours dans les valeurs |
| 4 | Observations du §6.P sur le cluster, le lien Che d'abord ; relecture des deux mesures 30 jours après |

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | `crates/portal-http/src/routes/self_service.rs` : `:54-56` (limites), `:402` (`RenderRequest`), `:595` (`checked`), `:624` (`member`), `:645` (`render`, `Full`), `:760` (`Flow`), `:784` (`title_of`), `:978` (`finish`) ; `crates/catalog-api/src/self_service.rs:110-153` (`OfferField`, `FieldType`) ; `crates/domain/src/self_service.rs:22` (`FORBIDDEN`), `:413` (`file_name`) | weebo-portail `56e906a` | §2, §4, §5, §7 |
| R2 | RFC 0011, §3 Non-goals, « Déclarer le projet au catalogue dans le même geste » | Accepted (2026-11-30) | §2 |
| R3 | weebo-si `2.argo/helm/portal/values.yaml:163-192` (offres `component` et `forgejo-repository`) | weebo-si `58390d48` | §2, §4.1 |
| R4 | weebo-si `3.git-template/project/` (`catalog-info.yaml`, `README.md` ; `owner: ${REPO_OWNER}`) | weebo-si `58390d48` | §2, questions 2 et 3 |
| R5 | weebo-si-hardening `docs/rfc/0016-weebo-si-project.md` (`status: Draft`, `created: 2026-10-06`) | weebo-si-hardening `08cb349` | §2, §3, §12 |
| R6 | weebo-si `2.argo/helm/catalog-teams/templates/teams.yaml` (commentaire d'en-tête « No pod runs there » ; `namespaceResourceWhitelist` : `Component`, `WeeboSiProject`, `ForgejoOrganization`, `ForgejoRepository`) | weebo-si `58390d48` | §3, question 4 |
| R7 | Forgejo `routers/api/v1/api.go:1045-1047` (`POST /repos/{owner}/{repo}/contents`, `repo.ChangeFiles`) ; `modules/structs/repo_file.go:90-95` (`ChangeFilesOptions.Files`) | tag `v16.0.7`, `curl -sfL https://codeberg.org/forgejo/forgejo/raw/tag/v16.0.7/routers/api/v1/api.go`, 2026-11-30, sha256 `e5d8248e2aa664ce…` | §5.2, T3 |
| R8 | `crates/portal-http/src/config.rs:38-54` (`SelfServiceConfig`) | weebo-portail `56e906a` | §6.2 |
| R9 | `crates/portal-http/src/forge.rs:64-77` (`Publication`), `:259-292` (`publish`) | weebo-portail `56e906a` | §6.2 |
| R10 | weebo-si : aucun runner Forgejo Actions, Tekton ni Woodpecker sous `2.argo` et `2.helm` ; `0.docs/content/todo/ci.md:40-41` (« le runner interne plus tard ») | weebo-si `58390d48`, lu le 2026-11-30 | question 3 |
| R11 | weebo-si `2.argo/helm/che/sub/templates/che-cluster.yaml:75-77` (`gitServices.forgejo`), `2.helm/user-app/templates/forgejo-token.yaml:99-136` (jeton par utilisateur, `scm-personal-access-token`), `2.argo/helm/che/hardening/values.yaml:799-843` (team `weebo` seulement) | weebo-si `58390d48`, lu le 2026-11-30 ; rien observé sur le cluster | question 5 |
| R12 | weebo-si `2.argo/helm/forgejo/templates/operator/declaration-repositories.yaml:46-64` (`platform-readers`, sans `includesAllRepositories`), `:87-89` (`teamRefs` de `<team>/platform`) ; weebo-forgejo `deploy/charts/weebo-forgejo/templates/crds/forgejoteam.yaml:57-58` (`default: false`) | weebo-si `58390d48`, weebo-forgejo `dbb9be1` | question 6 |

---

## 18. Revision against the tree (2026-11-30)

Phases 1 et 2 seulement. Les phases 3 (weebo-si) et 4 (observations du
§6.P sur le cluster) ne sont pas faites : la RFC n'est pas `Implemented`, et
aucune observation du §6.P n'a été faite contre un vrai client.

**Livré** : `crates/domain/src/paths.rs` (`PathSpec`, `check_path`,
`check_paths`, `step_values`, `fed_by`) ; `SelfServiceConfig.paths` ; les
routes `render_path` et `open_path_pull_request` ; l'écriture à plusieurs
fichiers (`Publication.files`, `create_files`) pour les offres et les
parcours ; les deux mesures ; l'onglet ; `selfService.paths` dans le chart ;
la cible de fuzz `path_values`.

**Écarts avec le texte**

| § | Texte | Dans l'arbre | Pourquoi |
| --- | --- | --- | --- |
| §4.2, §6.P.2 | fichier déjà sur `main` → 409 `exists` au rendu | issue `exists` au retour de Forgejo (`?selfservice=exists`) | le rendu ne lit pas Forgejo : il n'a pas de jeton de la personne avant l'autorisation |
| §4.2 | « tous avec le même contenu » → déjà fait | tous présents → `already`, sans comparer le contenu | règle de la RFC 0010, gardée telle quelle |
| §4.5 | « existe déjà sur main » sous le champ | phrase de l'issue, au retour | conséquence de la première ligne |
| §4.3, T1 | chemin que l'offre n'a pas → `invalid_field` | 400 `bad_request`, avec `step` | c'est ce que `render` répond déjà à une clé inconnue ; il n'est pas modifié |
| §4.3 | avertissement au journal « au premier chargement » | une fois par processus (`Once`) | pas un par requête |
| §6.2 | `Flow.path: Option<String>` | `Flow.path: bool`, `offer` porte l'identifiant | un champ de moins dans le cookie |
| §4.4 | `paths[]` avec ses champs | `PathView.fields` réutilise `FieldView`, `path` = identifiant du champ | le formulaire de l'UI sert tel quel |
| §14 | test `every_shipped_path_matches_its_offers` | écrit le 2026-12-03 (`crates/domain/tests/offers_match_crds.rs`), sur le parcours des valeurs de test du chart | le parcours livré dans weebo-si en est une copie, non lue ici (autre dépôt) |
| §10.1 | compteur « là où `finish` choisit son issue » | dans `forgejo_callback`, pour toute issue | compte aussi `expired` et les requêtes sans cookie (`target="unknown"`) |

**Ajouts non prévus**

- Un parcours dont l'identifiant est celui d'une offre est fermé
  `InvalidPath` : les deux partagent l'adresse `#/self-service/<id>`.
- Deux étapes qui rendraient le même fichier : 400 `bad_request`.
- Un gabarit qui nomme un champ facultatif laissé vide est omis : le défaut
  de l'offre s'applique.
- Sans phase 2, les objets d'un parcours sont rendus dans un seul YAML à
  plusieurs documents ; le lien Forgejo crée le fichier de la première
  étape.
- Les demandes refusées avant Forgejo (rendu, débit, origine) ne sont pas
  comptées par la métrique : seulement celles qui reviennent au callback.

**Menaces : le test qui les prouve**

| # | Test |
| --- | --- |
| T1 | `self_service.rs` `a_path_is_refused_where_its_offers_or_the_guards_refuse` (parcours `force`) |
| T2 | `paths.rs` `check_path_refuses_what_section_4_3_lists`, `fields_are_typed_before_any_substitution` ; fuzz `path_values` (30 s, 1 040 274 exécutions, aucun plantage) |
| T3 | `a_path_is_all_or_nothing`, `a_path_opens_one_pull_request_with_every_file` (un seul commit), `a_cut_path_resumes_on_its_own_branch` |
| T4 | `a_path_is_refused_…` (`not_member`, aucune offre lue) |
| T5 | `paths.rs` (lien `http://`, hôte à gabarit, `@`) ; `config.rs` `paths_parse_and_a_broken_one_stops_the_start` ; `SelfServicePage.test.ts` (lien non https jamais rendu) |
| T6 | `paths.rs` (cinq étapes) ; `thirty_renders_a_minute_per_user` (le parcours partage la limite) |
| T7 | `tests/metrics.rs` (`target="unknown"`, ni code ni state en étiquette) |
| T8 | `a_path_is_refused_…` (origine absente ou étrangère → 403) |

**§8** : aucune dépendance ajoutée ; `task audit` vert.

**§4.5** : les maquettes n'ont pas été comparées à un rendu réel de la page
(pas de navigateur lancé) ; les tests de la page vérifient le texte et les
attributs, pas la mise en page.

Sources ajoutées : weebo-portail `85f7835` (les métriques sur lesquelles la
phase 1 s'appuie).
