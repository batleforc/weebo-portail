# RFC 0011 — Créer un dépôt de projet depuis le self-service

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Accepted (2026-11-30)                                         |
| Short       | Créer un dépôt                                                |
| Settles     | Comment une team crée le dépôt d'un nouveau projet depuis le portail, dans une organisation qui lui est permise et depuis un modèle |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Fable 5.2                                              |
| Created     | 2026-11-30                                                    |
| Supersedes  | —                                                             |
| Touches     | `crates/catalog-api`, `crates/domain`, `ui`, `deploy/charts/weebo-portail` (tests), weebo-si (`3.git-template`, `2.argo/helm/catalog-teams`, `2.argo/helm/forgejo`, `2.argo/helm/portal`), docs |
| Risk        | medium                                                        |

---

## 1. Summary

Une seconde offre de self-service : « Créer un dépôt ». Le développeur
choisit sa team, une organisation **de cette team**, un nom et un modèle ; le
portail rend un `ForgejoRepository` qui entre par pull request dans le dépôt
« team », comme toute offre de la RFC 0010. Après la fusion, Argo CD
l'applique et weebo-forgejo crée le dépôt depuis le modèle. Le portail
n'écrit rien de plus qu'aujourd'hui et ne gagne aucun droit.

La règle demandée, « seulement dans une organisation autorisée », est tenue
deux fois : par le formulaire (`names` du champ, déjà dans le moteur) et par
la politique de weebo-forgejo, qui refuse l'objet même poussé à la main.

### Before / after

```text
# aujourd'hui : un nouveau projet
1. demander à un admin de créer le dépôt dans Forgejo
2. copier à la main un squelette (CI, catalog-info.yaml)
3. onglet Self-service → « Déclarer un projet »

# avec cette RFC
1. onglet Self-service → « Créer un dépôt » (team, organisation, nom, modèle)
2. fusionner la pull request
3. onglet Self-service → « Déclarer un projet »
```

```mermaid
flowchart LR
    D["développeur"] --> P["portail : rend un ForgejoRepository"]
    P --> R["PR sur <team>/platform"]
    R --> A["Argo CD : AppProject team-<team>"]
    A --> O["weebo-forgejo : politique de la team"]
    O -->|"organisation <team> ou <team>-*, modèle listé"| F["Forgejo : dépôt créé depuis le modèle"]
    O -.->|"autre organisation ou autre modèle : refusé"| X["Ready=False"]
```

Le trait pointillé est le refus : une organisation ou un modèle hors de la
liste ne crée rien, quel que soit le chemin par lequel l'objet est arrivé.

---

## 2. Motivation

1. **Créer un dépôt demande un admin.** Les organisations `weebo` et
   `mobile` appartiennent au compte admin de l'opérateur [R5] ; un membre de
   la team y pousse des branches mais n'y crée pas de dépôt.
2. **Le moteur d'offres sait déjà presque tout faire.** `names` borne une
   valeur par la team choisie [R1], le schéma du CRD valide l'objet entier,
   la politique de weebo-forgejo connaît `allowedOrganizations` et
   `allowedTemplates` [R3]. Il manque une offre, sa politique, et un type
   de champ.
3. **Un dépôt né d'un modèle arrive avec sa CI et son `catalog-info.yaml`.**
   Sans modèle, chaque projet recopie un squelette, et le portail les refuse
   (`OwnerNotConfirmed`) tant que le fichier n'est pas juste : vu le
   2026-11-29 sur `weebodevimage` [R6].

---

## 3. Goals / non-goals

**Goals**

- Une team crée un dépôt dans une organisation qui lui est permise, sans
  admin, par pull request relue.
- Le dépôt naît d'un modèle choisi dans une liste fermée.
- Une organisation ou un modèle hors liste est refusé par l'opérateur, pas
  seulement par le formulaire.

**Non-goals**

- **Déclarer le projet au catalogue dans le même geste** : c'est l'offre
  « Déclarer un projet », qui existe ; une offre rend un objet (RFC 0010).
- **Supprimer un dépôt depuis le portail** : retirer le fichier laisse le
  dépôt en place (`deletionPolicy: Orphan`, défaut du CRD [R2]).
- **Créer une organisation** : phase 3 de la RFC 0010, inchangée.
- **Mettre à jour les dépôts quand le modèle change** : un modèle n'agit
  qu'à la création [R2].
- **Régler les protections de branche depuis le formulaire** : elles
  viennent du modèle (`protectedBranches`).
- **GitHub et GitLab** : weebo-forgejo ne crée que dans Forgejo.

---

## 4. User-facing design

### 4.1 Configuration

L'offre, dans les valeurs du portail (weebo-si, `2.argo/helm/portal`) :

```yaml
- id: forgejo-repository
  title: "Créer un dépôt"
  kind: { group: forgejo.weebo.io, version: v1alpha1, kind: ForgejoRepository }
  file: "selfservice-repository-{name}.yaml"
  fields:
    - { path: metadata.name, label: "Nom", type: dns-label, required: true }
    - { path: spec.name, label: "Nom du dépôt", type: dns-label, same_as: metadata.name }
    - { path: spec.organizationRef.remoteName, label: "Organisation", type: dns-label,
        required: true, names: ["{team}", "{team}-*"] }
    - { path: spec.fromTemplate.repository, label: "Modèle", type: enum,
        values: [weebo-templates/project], default: weebo-templates/project }
    - { path: spec.fromTemplate.protectedBranches, label: "Protections du modèle",
        type: bool, default: "true" }
    - { path: spec.private, label: "Privé", type: bool, default: "true" }
```

- **`bool` est le seul ajout au contrat** : `FieldType` n'a que `dns-label`,
  `slug`, `enum`, `int` et `text` [R1], qui rendent tous une chaîne ou un
  entier ; `spec.private` et `protectedBranches` sont des booléens [R2].
- Défauts du côté fermé : privé, protections copiées. Sans cette offre dans
  les valeurs, rien ne change.
- Côté weebo-si, `catalog-teams` gagne un bloc `forgejoRepositories`
  (`enabled: false`, `quota`, `templates`), éteint par défaut.

### 4.2 Behaviour rules

- **Organisation** : `{team}` (l'organisation de la team) ou `{team}-*`
  (celles qu'elle crée par la phase 3). Aucune présélection.
- **Nom** : un label DNS ; le fichier et le nom du dépôt en découlent.
- **Modèle** : une valeur de la liste ; pas de saisie libre.
- **Dépôt qui existe déjà** : weebo-forgejo l'adopte ou le refuse selon ses
  règles, inchangées ; le portail ne le sait pas d'avance.
- **Offre fermée** pour une team tant que son `AppProject` ne laisse pas
  passer `ForgejoRepository` ou que la politique refuse son namespace : les
  raisons de la RFC 0010 (`NotInAppProject`, `DeniedByPolicy`).

### 4.3 Validation

Refusé au rendu (400 sous le champ) :

| Condition | Rationale |
| --- | --- |
| organisation hors `{team}` / `{team}-*` | la règle demandée ; `named` [R1] |
| modèle hors de `values` | liste fermée |
| `bool` autre que `true` / `false` | le schéma attend un booléen |
| objet refusé par le schéma du CRD | inchangé (RFC 0010) |

Refusé à l'admission par weebo-forgejo (visible sur l'objet, `Ready=False`) :

| Condition | Behaviour | Surfaced in |
| --- | --- | --- |
| organisation hors `allowedOrganizations` | objet refusé | Argo CD (`team-<team>` en erreur de synchro) |
| modèle hors `allowedTemplates` | objet refusé | idem |
| quota de dépôts de la team atteint | objet refusé | idem |

### 4.4 API surface

Aucune route nouvelle : `offers` et `render` de la RFC 0010 servent telles
quelles. Le type `bool` apparaît dans l'énumération des types de champ du
schéma OpenAPI (utoipa), et le client HeyApi est régénéré.

### 4.5 Mocks

**Formulaire — nominal**

```text
SELF-SERVICE › CRÉER UN DÉPÔT                         team : weebo

Nom *                  [ mon-service                ]
Organisation *         [ weebo                      ]
                       weebo ou weebo-…
Modèle                 [ weebo-templates/project  ▾ ]
[x] Protections du modèle
[x] Privé

[ Demander ]
```

Décide : l'aide sous « Organisation » dit la règle avant l'erreur ; les deux
booléens sont des cases cochées par défaut.

**Formulaire — organisation refusée**

```text
Organisation *         [ mobile                     ]
                       [rouge] Organisation : weebo, ou un nom qui commence
                       par weebo-.
```

Décide : le message nomme les deux formes permises. Le message actuel de
`named` ne dit que « doit commencer par weebo- » [R1] : il est corrigé quand
`{team}` est aussi permis.

**Offre fermée**

```text
CRÉER UN DÉPÔT        fermée pour weebo : NotInAppProject
```

Inchangé (RFC 0010 §4.5).

---

## 5. Architecture

### 5.1 Qui décide

```mermaid
flowchart TD
    F["formulaire"] --> N{"organisation dans names ?"}
    N -->|non| R1["400 sous le champ"]
    N -->|oui| S{"schéma du CRD ?"}
    S -->|non| R2["400 schema"]
    S -->|oui| Y["YAML, PR"]
    Y --> W{"politique weebo-forgejo"}
    W -->|"hors allowedOrganizations / allowedTemplates"| R3["refus à l'admission"]
    W -->|"permis"| C["dépôt créé"]
```

Parce que la politique est évaluée par weebo-forgejo sur l'objet lui-même,
un YAML écrit à la main dans le dépôt « team » ne crée rien que le
formulaire aurait refusé : le formulaire est un confort, la politique est le
contrôle.

### 5.2 Ce qui est généré

`catalog-teams` génère, depuis la liste complète des teams, comme pour les
organisations [R4] : pour la team `a`, `Allow ForgejoRepository` dans
`team-a` avec `allowedOrganizations: [a, a-*]` et `allowedTemplates:
[<liste>]` ; et `Deny` de `b`, `b-*` pour chaque team `b` dont le nom
commence par `a-`. L'`AppProject` `team-a` laisse passer le kind, et le
quota du namespace compte les `forgejorepositories`.

---

## 6. Detailed design

### 6.1 `catalog-api` et `domain`

- `FieldType::Bool` (`crates/catalog-api/src/self_service.rs`) ; `typed`
  (`crates/domain/src/self_service.rs`) rend un booléen JSON pour `true` /
  `false`, refuse le reste ; un défaut invalide rend l'offre `InvalidOffer`
  (`check_offer`, règle existante sur `default`).
- `named` : message à deux formes quand `names` contient `{team}`.
- Rien d'autre : `names`, `same_as`, chemins imbriqués
  (`spec.organizationRef.remoteName`) et interdits (`ownerRef`,
  `instanceRef`, `sharedWith`) existent [R1].

### 6.2 UI

- Un champ `bool` est une case à cocher, avec son libellé.
- L'aide sous un champ borné par `names` (« weebo ou weebo-… »).

### 6.3 weebo-si

- `catalog-teams` : bloc `forgejoRepositories` (politique, `Deny`, kind dans
  l'`AppProject`, quota).
- **Les modèles vivent dans weebo-si** (décision 2) : un dossier
  `3.git-template/<nom>/` par modèle, relu comme le reste du dépôt.
- `forgejo` : l'organisation `weebo-templates` et, pour chaque nom de
  `operator.templates`, un `ForgejoRepository` `isTemplate: true`, public.
  Un `CronJob` `template-sync` clone weebo-si (lecture anonyme, [R8]) et,
  pour chaque dossier listé, pousse son contenu sur `main` du dépôt
  `weebo-templates/<nom>` quand il a changé. Il pousse avec le jeton d'un
  bot (`ForgejoUser` restreint, `ForgejoAccessToken` `write:repository`,
  membre d'une team en écriture de `weebo-templates` seulement) ; `main`
  de ces dépôts n'accepte que lui.
- Un modèle porte un fichier `.gitea/template` qui liste les fichiers où
  Forgejo remplace `${REPO_NAME}` et `${REPO_OWNER}` [R7] : son
  `catalog-info.yaml` naît avec le bon nom, et avec `owner` égal à
  l'organisation, donc juste quand l'organisation est celle de la team.
- `forgejo` : `includesAllRepositories` sur la team `<team>` de chaque
  organisation de team, pour que ses membres voient le dépôt créé
  (décision 4).
- `portal` : l'offre dans `offers`, ses `values` égales à
  `operator.templates`.

### 6.P Proof against a real client

Client : Chrome sur `portal.weebo.poc`, `git.weebo.poc` (Forgejo 16.0.7),
Argo CD ; suites : tests du domaine et du portail, CRD de
`ForgejoRepository` en fixture.

1. Team `weebo`, organisation `weebo`, nom `essai` → 200, YAML d'un
   `ForgejoRepository` ; PR fusionnée ; `git.weebo.poc/weebo/essai` existe,
   privé, avec les fichiers du modèle et `main` protégé.
2. Refus du formulaire : organisation `mobile` → 400 sous « Organisation »,
   aucun YAML.
3. Refus de l'opérateur : le même YAML poussé à la main avec
   `remoteName: mobile` → `team-weebo` en erreur de synchro, message de
   weebo-forgejo cité, aucun dépôt `mobile/essai`.
4. Refus du modèle : YAML à la main avec `repository: ops/secrets` → refusé
   (`allowedTemplates`).
5. Un membre de la team `weebo` ouvre `weebo/essai` et y pousse une branche.
6. Quota : au-delà de `quota` dépôts, l'objet suivant est refusé.

**Deliberately untouched**, so reviewers do not go looking:

- `crates/portal-http` — aucune route, aucun droit ; `owner_only` reste
  réservé à `ForgejoOrganization`.
- weebo-forgejo et le kit — rien : `allowedTemplates` et les motifs
  d'organisation existent [R3].

---

## 7. Security

**Rating:** medium — une team crée des dépôts sans admin ; le périmètre est
borné par une politique générée, et le portail ne gagne rien.

### 7.1 Threat model

Entrées non fiables : les valeurs du formulaire, et tout YAML poussé dans le
dépôt « team » par un de ses membres.

| # | Threat (STRIDE) | Where | Mitigation | Residual risk |
| --- | --- | --- | --- | --- |
| T1 | Élévation : dépôt dans l'organisation d'une autre team | formulaire, PR | `names` au portail ; `allowedOrganizations` et `Deny` générés, évalués par weebo-forgejo sans casse [R3] | aucun |
| T2 | Élévation : dépôt né d'un modèle non prévu (contenu, hooks) | PR | `allowedTemplates` ; `gitHooks` et `webhooks` du modèle non copiés (défauts du CRD [R2], aucun champ de l'offre ne les ouvre) | un modèle listé mais compromis : accepté, le modèle est sous `main` protégé |
| T3 | Divulgation : dépôt créé public par erreur | formulaire | `private` vrai par défaut | la team peut choisir public : voulu |
| T4 | Déni de service : dépôts en masse | PR | quota par namespace ; limites de la RFC 0010 au portail | accepté |
| T5 | Tampering : champ de pouvoir (`ownerRef`, `instanceRef`, `sharedWith`, `migrate`) | formulaire | interdits existants [R1] ; `migrate` exclu par le CRD dès que `fromTemplate` est posé [R2] | YAML à la main avec `migrate` au lieu de `fromTemplate` : **toléré par l'exploitant** (décision 6), la PR est relue par la team |
| T6 | Tampering : le contenu d'un modèle est changé hors relecture | dépôt `weebo-templates/<nom>` | `main` n'accepte que le bot de synchronisation ; la source est weebo-si, relu ; le jeton du bot n'écrit que dans `weebo-templates` | un jeton volé change les modèles jusqu'à la passe suivante, qui les rétablit |

### 7.2 Authentication and authorisation

Aucune surface nouvelle : `render` exige la session et l'appartenance à la
team (RFC 0010). La création est faite par weebo-forgejo avec son compte,
après relecture de la PR par la team.

### 7.3 Input handling and injection

Le nom est un label DNS, l'organisation un label DNS borné, le modèle une
valeur d'énumération, les booléens `true` ou `false`. Aucun texte libre.

### 7.4 Secrets and cryptography

L'offre ne pose ni `secretTargets` ni `authSecretRef`. Un secret nouveau côté
weebo-si : le jeton du bot de synchronisation des modèles, émis par
weebo-forgejo dans un `Secret` du namespace `forgejo`, lu par le seul
`CronJob`.

### 7.5 Abuse and resource exhaustion

Quota de `ForgejoRepository` par namespace de team (T4) ; le portail garde
ses 30 rendus par minute et par utilisateur.

### 7.6 Existing defences that still hold

`main` protégé sur le dépôt « team », `AppProject` par team, politique
`Deny` l'emporte, refus par défaut de weebo-forgejo dès qu'une politique
existe.

---

## 8. Supply chain

Aucune dépendance, image, action ni outil nouveau : un variant d'énumération
et du YAML. `task audit` est inchangé.

---

## 9. Data and privacy

Aucune donnée personnelle nouvelle : l'objet porte un nom de dépôt, une
organisation et un modèle. L'auteur de la PR est déjà dans Forgejo.

---

## 10. Operability

### 10.1 Observability

- **Metrics** : aucune ; les compteurs d'offres ouvertes et fermées du
  journal de l'opérateur comptent cette offre comme les autres.
- **Logs and audit trail** : la PR et sa fusion sont la trace ; le refus
  d'admission est sur l'Application `team-<team>`.
- **Alerts** : aucune, un refus est visible de la team dans Argo CD.

### 10.2 Failure modes

| Failure | Detected by | Behaviour (fail open / closed) | Recovery |
| --- | --- | --- | --- |
| weebo-forgejo arrêté | objet sans `Ready` | fermé : rien n'est créé | il reprend seul |
| modèle supprimé ou plus marqué modèle | `Ready=False` sur l'objet | fermé | rétablir le modèle |
| politique illisible par l'opérateur du catalogue | offre fermée, `Unknown` | fermé (RFC 0010) | passe suivante |
| `template-sync` en échec | Job en erreur dans Argo CD | les modèles gardent leur dernier contenu | passe suivante |

### 10.3 Performance and capacity

Un objet et un dépôt par demande ; la taille du dépôt est celle du modèle.
Le quota borne le nombre.

---

## 11. Other concerns

- **Accessibility** : la case à cocher porte son libellé, l'aide du champ
  est reliée par `aria-describedby` comme les erreurs existantes.
- **Internationalisation** : le portail n'a que le français.
- **Compliance** : aucun contrôle touché.
- **Licensing** : inchangé.
- **Documentation** : `docs/self-service.md` (l'offre, le type `bool`) et
  les commentaires des valeurs de weebo-si.

---

## 12. Alternatives considered

| Alternative | Why rejected |
| --- | --- |
| Le portail crée le dépôt par l'API de Forgejo | lui donnerait un jeton d'écriture ; contraire à « aucun droit propre » (RFC 0007) |
| Reprendre `allowed_owners` de la forge comme liste | une seule liste pour toutes les teams : `mobile` créerait chez `weebo` |
| Une liste d'organisations par team dans `catalog-teams` | une source de plus à tenir, alors que `{team}` / `{team}-*` suit déjà les noms |
| Booléens en `enum` `true` / `false` | rend une chaîne, que le schéma du CRD refuse [R2] |
| Référencer l'organisation par CR (`name`) | l'organisation `<team>` n'a pas de CR dans `team-<team>` [R5] |

---

## 13. Rollout and compatibility

- **Default behaviour** : sans l'offre ni `forgejoRepositories.enabled`,
  rien ne change.
- **Migration** : aucune ; `bool` est un ajout au CRD `SelfServiceOffer`.
- **Operator prerequisites** : le contenu du premier modèle,
  `3.git-template/project` (décision 2).
- **Rollback** : retirer l'offre **avant** de revenir à un portail plus
  ancien, puis éteindre `forgejoRepositories` ; les dépôts créés restent
  (`Orphan`). Les offres sont lues dans la configuration de l'opérateur
  (`Vec<SelfServiceOfferSpec>`, [R9]) : un opérateur qui ne connaît pas
  `bool` ne démarre pas sur une configuration qui en porte.
- **Feature flag** : `forgejoRepositories.enabled`, éteint.

---

## 14. Test plan

- **Unit** (`crates/domain`) : `bool` typé, refusé hors `true` / `false`,
  défaut invalide ; message de `named` à deux formes.
- **Integration** (`crates/portal-http/tests/self_service.rs`) : rendu d'un
  `ForgejoRepository`, organisation d'une autre team refusée avant toute
  lecture.
- **Proof** : §6.P.
- **Security** : T1 (organisation hors `names`), T3 (défaut privé dans le
  YAML rendu), T5 (offre qui touche un chemin interdit → `InvalidOffer`,
  test existant) ; T2 et T4 sont tenus par weebo-forgejo et le quota, vus
  au §6.P.3, 4 et 6.
- **Audit** : `task audit` inchangé.
- **Existing suites** : `every_shipped_offer_matches_its_crd` avec le CRD de
  `ForgejoRepository` en fixture ; le rendu du chart avec l'offre.

---

## 15. Decisions and open questions

### Resolved

| # | Question | Decision |
| --- | --- | --- |
| 1 | D'où vient la liste des organisations permises ? | **De l'offre : `names` sur le champ, `{team}` et `{team}-*`**, doublée par la politique générée. Proposition du 2026-11-29, non contestée par l'exploitant |
| 2 | Où vivent les modèles ? | **Dans weebo-si, en interne : `3.git-template/<nom>/`, un dossier par modèle**, poussé vers `weebo-templates/<nom>` par un `CronJob` (§6.3). Contre la proposition du brouillon (un dépôt GitHub importé). Exploitant, 2026-11-30 |
| 3 | Dépôts de projet privés par défaut ? | **Oui.** Exploitant, 2026-11-30 |
| 4 | Accès de la team au dépôt créé ? | **`includesAllRepositories` sur la team `<team>`**, rien à saisir. Exploitant, 2026-11-30 |
| 5 | Quelles organisations ? | **`{team}` et `{team}-*`.** Exploitant, 2026-11-30 |
| 6 | `migrate` par YAML à la main ? | **Toléré** : c'est la team, sa PR est relue. Exploitant, 2026-11-30 |
| 7 | Un opérateur plus ancien devant `bool` ; variables dans un modèle ? | **Il ne démarre pas** (configuration refusée [R9]) : l'ordre de rollback du §13 le dit. **Forgejo 16.0.7 remplace `${REPO_NAME}` et `${REPO_OWNER}`** dans les fichiers listés par `.gitea/template` [R7]. Vérifié le 2026-11-30 |

### Still open

Aucune. Le `CronJob` de synchronisation du §6.3, absent du brouillon, a
l'accord de l'exploitant (2026-11-30).

---

## 16. Implementation phases

| Phase | Content |
| --- | --- |
| 1 | `FieldType::Bool`, message de `named`, case à cocher et aide de champ dans l'UI, fixture du CRD, tests. Utile seule : toute offre peut poser un booléen |
| 2 | weebo-si : politique, `Deny`, `AppProject`, quota (`catalog-teams`) ; `3.git-template/project`, organisation et dépôts modèles, bot et `CronJob` de synchronisation, `includesAllRepositories` (`forgejo`). Le contrôle arrive avant l'offre |
| 3 | L'offre dans les valeurs du portail, `forgejoRepositories.enabled`, observations du §6.P |

---

## 17. References and sources

| # | Source | Pinned at | Supports |
| --- | --- | --- | --- |
| R1 | `crates/catalog-api/src/self_service.rs:112-153` (`OfferField`, `names`, `same_as`, `FieldType`) ; `crates/domain/src/self_service.rs:22` (`FORBIDDEN`), `:90-180` (`check_offer`), `:224-269` (`typed`), `:273-289` (`named`) | weebo-portail `a530d6b` | §2, §4, §6.1, T5 |
| R2 | weebo-forgejo `crates/api/src/repository.rs:12-23` (règles CEL : un seul de `init` / `fromTemplate` / `migrate`), `:60` (`private`), `:101` (`deletionPolicy`, défaut `Orphan`), `:147-177` (`TemplateSource` : `repository`, `protectedBranches`, `gitHooks` et `webhooks` faux par défaut) | weebo-forgejo `dbb9be1` (`v0.12.1`) | §3, §4.1, T2, T5 |
| R3 | weebo-forgejo `crates/application/src/use_cases/admission.rs:162-168` (`templates()` d'un dépôt), test `templates_by_name_are_governed_by_allowed_templates` (`:596`) ; `crates/domain/src/allow_list.rs` (motifs d'organisation, comparaison sans casse) | weebo-forgejo `dbb9be1` | §2, §5, T1, T2 |
| R4 | weebo-si `2.argo/helm/catalog-teams/templates/forgejo-organizations.yaml` (politique et `Deny` générés), `templates/teams.yaml` (`AppProject`, quota) | weebo-si `c344ff90` | §5.2, §6.3 |
| R5 | weebo-si `2.argo/helm/forgejo/templates/operator/declaration-repositories.yaml` (organisation `<team>` sans `ownerRef`, team `<team>`, dans le namespace `forgejo`) | weebo-si `c344ff90` | §2, §12 |
| R6 | `kubectl get component weebodevimage -n team-weebo` : `OwnerNotConfirmed`, « names "WeeboDev" as owner, not "weebo" » | cluster, 2026-11-29 22:27 UTC | §2 |
| R7 | Forgejo `services/repository/generate.go:58-62` (`REPO_NAME`, `TEMPLATE_NAME`, `REPO_OWNER`), `:101-109` (fichier `.gitea/template` et ses motifs) | tag `v16.0.7`, `curl -sfL https://codeberg.org/forgejo/forgejo/raw/tag/v16.0.7/services/repository/generate.go`, 2026-11-30, sha256 `1fb4fa6d3159241a…` | §6.3, décision 7 |
| R8 | `curl https://git.batleforc.fr/batleforc/weebo-si.git/info/refs?service=git-upload-pack` → 200 sans identifiant | 2026-11-30 | §6.3 |
| R9 | `crates/operator/src/main.rs:166` (`offers: Vec<SelfServiceOfferSpec>` dans la configuration) ; `crates/catalog-api/src/self_service.rs:145-153` (`FieldType`, énumération fermée) | weebo-portail `881d3dd` | §13, décision 7 |
