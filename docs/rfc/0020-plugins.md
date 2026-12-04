# RFC 0020 — Les plugins : un contrat pour étendre le portail sans le recoudre

| Field       | Value                                                        |
| ----------- | ------------------------------------------------------------ |
| Status      | Accepted (phases 0 à 2 livrées)                               |
| Short       | Plugins                                                       |
| Settles     | Comment on ajoute au portail un onglet ou une page, une source de données, une offre de self-service ou un check, par un module du dépôt activé par configuration, sans retoucher à la main les huit à douze endroits qu'une fonctionnalité touche aujourd'hui |
| Author      | Max Batleforc                                                 |
| Co-author   | Claude Opus 5.5                                               |
| Created     | 2026-12-04                                                    |
| Supersedes  | —                                                             |
| Touches     | nouveau crate `crates/plugins` (contrat, registre, plugins), `crates/catalog-api` (CRD `CatalogPanel`, `tabs` ouvert), `crates/domain` (`Tab` ouvert, `CheckProvider` réutilisé), `crates/application` (`ComponentPass` : passe des plugins), `crates/adapters-inbound` (`run` : une seule liste de plugins), `crates/operator` (`[plugins.*]`), `crates/portal-http` (routes des panneaux, `Me.plugins`), `crates/crdgen`, `ui` (rendu générique des panneaux, registre des onglets et pages), chart (`plugins.*`, RBAC et egress tirés du manifeste), docs |
| Risk        | high                                                          |

> Document de référence (~6 000 mots) : le §1, le §7 et le §15 suffisent pour
> décider. Ne change aucun comportement visible tant qu'aucun plugin n'est
> activé (§13) : la phase 0 est un refactor à rendu identique.

---

## 1. Summary

Le portail grandit par fonctionnalités : technologies, build, interfaces,
exploitation, alertes, déploiements, self-service. Chacune est **cousue à la
main** dans le même réseau d'endroits : une structure `XFeature` et sa
validation dans `operator/src/main.rs`, un champ et un `with_x()` sur
`ComponentPass`, un paramètre générique de plus sur `adapters_inbound::run`
(douze aujourd'hui, `#[expect(clippy::too_many_arguments)]`), un bloc
`{{- if .Values.operator.x.enabled }}` dans `_helpers.tpl`, une règle RBAC et
une règle d'egress écrites à la main dans le chart, une sonde `crd_fields`,
une métrique dans `PassMetrics`, une route et un DTO dans `portal-http`, un
membre de l'union `Route`, une branche `v-else-if` dans `App.vue`, une
cellule codée en dur dans `ProjectCard.vue`, des listes de checks dans
`health.ts`. L'onglet Exploitation a touché 68 fichiers avec Interfaces ; la
première phase des alertes, 43.

Cette RFC introduit un **plugin** : un module de ce dépôt, compilé dans les
deux images, **activé par configuration**, qui déclare dans un manifeste ce
qu'il apporte et ce qu'il lui faut. Quatre choses peuvent être apportées :

1. **un onglet sur un composant ou une page du portail**, rendu par défaut
   à partir de blocs typés (texte, liens, tableau, checks), sans écrire de
   Vue ;
2. **une source de données** derrière un port, choisie par son `kind` ;
3. **une offre de self-service**, avec ses règles propres quand le schéma
   ne suffit pas ;
4. **un check ou une facette** sur la carte d'un projet.

Ce qu'un plugin **déclare** (droits Kubernetes, egress, onglets, checks,
métriques, clés de configuration) est lu à la fois par le chart et par le
Rust, depuis **un seul fichier** : le chart en tire le RBAC et la
NetworkPolicy, l'opérateur et le portail en tirent la validation, et un test
refuse tout écart entre les deux.

Ce n'est **pas** un système de plugins tiers : rien ne se charge à
l'exécution, aucun code hors du dépôt ne tourne dans le portail (§3, §12).
Le contrat est fait pour que cette porte reste possible plus tard
(`CatalogPanel` est une CRD qu'un contrôleur externe pourrait écrire), pas
pour l'ouvrir.

### Before / after

```toml
# configuration de l'opérateur, aujourd'hui : un bloc par fonctionnalité,
# chacun avec sa structure, sa validation et son câblage
[features.operations]
enabled = true
changelog = true
[[features.operations.links]]
title = "Supervision"
url = "https://clickstack.weebo.poc/search?service={component}"

[features.checks]
runbook = true

# avec cette RFC : un bloc par plugin, validé par le plugin lui-même
[plugins.runbook]
enabled = true

[plugins.sonarqube]
enabled = true
url = "https://sonar.weebo.poc"
token_file = "/run/secrets/plugins/sonarqube"
```

```yaml
# crates/plugins/src/sonarqube/plugin.yaml : le manifeste, lu par le chart
# (.Files.Get) et par le Rust (include_str!)
id: sonarqube
title: Qualité du code
provides:
  tabs:
    - id: qualite
      title: Qualité
      on: component          # onglet de la fiche d'un projet
  checks: [quality-gate]
  sources: []
needs:
  egress:
    - from: config.url       # l'hôte de la clé `url`, https seulement
  rbac: []                   # aucun droit Kubernetes en plus
  secrets: [token_file]
metrics: [weebo_plugin_sonarqube_requests_total]
```

```mermaid
flowchart LR
    subgraph T["aujourd'hui"]
        F["fonctionnalité"] --> M1["main.rs : Feature, validation, câblage"]
        F --> M2["ComponentPass : champ + with_x()"]
        F --> M3["run() : paramètre générique"]
        F --> M4["chart : TOML, RBAC, egress à la main"]
        F --> M5["portal-http : route, DTO"]
        F --> M6["ui : Route, App.vue, ProjectCard, health.ts"]
    end
    subgraph W["avec cette RFC"]
        P["plugin : module + plugin.yaml"] --> R["registre (une ligne)"]
        R --> O["opérateur : config, passe, checks, sources"]
        R --> C["chart : RBAC, egress, TOML depuis le manifeste"]
        O -->|"CatalogPanel"| H["portail : routes génériques"]
        H --> U["ui : rendu générique par blocs"]
    end
```

---

## 2. Motivation

**Le coût d'une fonctionnalité ne vient pas de sa logique.** Les relevés
des RFC 0018 et 0019 le montrent : la logique d'une source d'alertes tient
dans un fichier (`adapters-outbound/src/alerts/gatus.rs`) ; ce qui coûte, ce
sont les dix à douze points de couture autour. Ajouter Gatus, une fois le
port posé, a touché quatre fichiers ; poser le port en a touché quarante-trois.

**Les coutures se copient, et les copies divergent.** Exemples constatés le
2026-12-04 :

- les métriques `weebo_catalog_alert_source_up`, `weebo_catalog_alerts_firing`
  et `weebo_catalog_alerts_unmatched` sont émises mais absentes de
  `docs/metriques.md` ;
- la règle du pluriel d'un `kind` existe deux fois, en Rust
  (`OfferKind::plural`) et dans le chart (`weebo-portail.plural`) ;
- la règle « une source `gatus` n'a pas de jeton » existe en Rust
  (`operator/src/alerts.rs`) et dans le chart (`_helpers.tpl`) ;
- les droits d'écriture des objets d'une fonctionnalité éteinte sont
  accordés « même éteinte » pour permettre le balayage, à certains endroits
  avec un `if`, à d'autres sans.

**Les ensembles fermés bloquent l'ajout.** `Tab` (cinq valeurs), `TabObject`
(trois), `Source` (quatre), `SourceKind` (les sources d'alertes), la règle
CEL « `tabs` n'a que les clés `build` et `operations` » et la bande de cinq
cellules de `ProjectCard.vue` sont des listes fermées : un nouvel onglet ou
une nouvelle source passe par une migration de CRD et par toutes les
couches.

**Les besoins qui attendent.** Qualité du code (SonarQube), coût (OpenCost),
sécurité des images (rapports Trivy de l'opérateur), SLO, documentation
générée, inventaire des secrets : chacun est un onglet, une source et un ou
deux checks. Au prix actuel, chacun est une RFC de la taille de la 0019.

---

## 3. Goals / non-goals

### Goals

1. Un plugin s'ajoute en écrivant **un module et un manifeste** et en
   l'inscrivant **sur une ligne** dans le registre ; aucune autre ligne
   hors de son dossier, hors des tests et de la doc.
2. Un plugin peut apporter un **onglet de fiche**, une **page**, une
   **source** derrière un port, une **offre** de self-service et des
   **checks ou facettes**, dans n'importe quelle combinaison.
3. Le **manifeste est la seule source** des droits, de l'egress, des clés de
   configuration, des onglets, des checks et des métriques d'un plugin ; le
   chart et le Rust le lisent tous les deux, un test refuse l'écart.
4. **Éteint, un plugin balaie** ce qu'il a écrit et perd ses droits, par le
   même mécanisme pour tous.
5. **Un plugin en panne n'arrête pas la passe** : délai, borne de taille,
   erreur isolée, dernière valeur gardée avec sa date.
6. **Les invariants de la RFC 0007 tiennent** : portail sans privilège (il
   lit avec le jeton de la personne), opérateur seul à écrire, aucun HTML
   venu d'une source rendu tel quel.
7. Les fonctionnalités existantes peuvent devenir des plugins **une par
   une**, sans rupture de configuration (§13).

### Non-goals

- **Plugins hors du dépôt**, chargés à l'exécution (WASM, bibliothèques
  dynamiques, sidecars, micro-frontends) : écartés pour cette RFC (§12), la
  porte reste ouverte par `CatalogPanel`.
- **Compatibilité avec les plugins Backstage** : déjà écartée par la
  RFC 0007.
- **Compiler sans un plugin** (Cargo features par plugin) : une seule image,
  tous les plugins dedans, l'activation est une affaire de configuration
  (§15, décision 2).
- **Migrer d'un coup** les fonctionnalités existantes : chacune migre quand
  on la retouche (§13, §15 décision 4).
- **Un langage de mise en page** : les blocs du §4.2 sont une liste fermée,
  pas un DSL.

---

## 4. User-facing design

### 4.1 Pour l'exploitant : activer un plugin

Dans les valeurs du chart :

```yaml
plugins:
  sonarqube:
    enabled: true
    config:
      url: https://sonar.weebo.poc
    secret: portal-plugin-sonarqube   # monté sous /run/secrets/plugins/sonarqube
```

Le chart rend `[plugins.sonarqube]` dans la configuration de l'opérateur
(et du portail si le plugin a une partie portail), ajoute les droits et
l'egress du manifeste, et rien d'autre. Une clé inconnue, une URL qui
n'est pas en `https://` quand le manifeste l'exige, un secret manquant :
l'opérateur **refuse de démarrer** avec le nom du plugin et la clé en
cause, comme aujourd'hui pour `[features.*]`.

Le portail affiche les plugins actifs dans « À propos » (id, titre,
version du portail), et `GET /api/me` les expose (`plugins: [{id, title,
tabs, pages}]`) pour que l'interface sache quels onglets et pages
proposer.

### 4.2 Pour l'utilisateur : un onglet de plugin

Un onglet de plugin apparaît dans la bande de la fiche du projet, après les
cinq onglets actuels, avec la même règle de visibilité (§6.4) : absent si
la personne n'a pas le droit de le lire, « Réservé » s'il existe mais que
l'objet n'est pas lisible.

Son contenu est une liste de **blocs typés** écrits par l'opérateur dans
un `CatalogPanel` et rendus par un composant générique :

| Bloc | Contenu | Rendu |
| --- | --- | --- |
| `text` | `title?`, `body` (texte brut, 4 KiB au plus) | paragraphe, jamais du HTML ni du Markdown |
| `facts` | `items: [{label, value, unit?}]` (32 au plus) | liste de définitions |
| `links` | `items: [{title, url}]` (8 au plus) | liens externes, hôtes filtrés (§7) |
| `table` | `columns: [..]` (8 au plus), `rows` (64 au plus, cellules texte ou lien) | tableau |
| `checks` | noms des checks du plugin | les checks de la carte, avec leur raison |
| `stamp` | `observedAt`, `source` | « lu il y a 3 min sur sonarqube » |

```text
QUALITÉ                                        lu il y a 3 min · sonarqube
Quality gate : échoué (couverture 61 %, seuil 80 %)
 Bugs            3
 Vulnérabilités  0
 Dette           2 h 10
Ouvrir dans SonarQube ↗
```

Un plugin peut, s'il le faut, livrer son **propre composant Vue** à la place
du rendu générique (§6.6) ; c'est l'exception, relue comme tel.

### 4.3 Pour l'utilisateur : une page de plugin

Une page de plugin a une entrée dans la navigation et une adresse
`/p/<plugin>/<page>`. Le rendu par défaut est une **liste des panneaux du
plugin pour les projets que la personne peut lire**, regroupés par team :
c'est le modèle de la page Déploiements (RFC 0017), généralisé. Le portail
ne fait aucune lecture que le jeton de la personne ne permet pas.

### 4.4 Pour l'utilisateur : checks, facettes, offres

Un check de plugin s'affiche exactement comme un check existant : sur la
carte, dans « À faire », dans « Ce qui bloque », avec un libellé et une
raison tirés du manifeste. Une facette de plugin rejoint les 32 facettes
de la carte dans le même ordre total. Une offre de plugin est une offre
de self-service comme les autres.

---

## 5. Architecture

```mermaid
flowchart TB
    subgraph REPO["crates/plugins"]
        REG["registry.rs : PLUGINS"]
        P1["runbook/ : mod.rs + plugin.yaml"]
        P2["sonarqube/ : mod.rs + plugin.yaml"]
        REG --- P1 & P2
    end
    subgraph OP["opérateur"]
        CFG["[plugins.*] : validate()"]
        PASS["passe des projets"]
        PP["passe des plugins : sources, panneaux, checks"]
        CFG --> PP
        PASS --> PP
    end
    subgraph K["Kubernetes"]
        CP["CatalogPanel (par composant et par onglet)"]
        CMP["Component.status.checks / facets"]
    end
    subgraph PO["portail"]
        RT["/components/{ns}/{name}/panels/{plugin}/{tab}"]
        ME["/me : plugins actifs"]
    end
    REG --> CFG
    PP -->|"écrit"| CP & CMP
    CP -->|"jeton de la personne"| RT
    RT --> UI["ui : PanelView (blocs)"]
    CH["chart : .Files.Get plugin.yaml"] -->|"RBAC, egress, TOML"| OP
```

Le découpage hexagonal reste : le **domaine** garde les types purs (blocs,
checks, `CheckProvider`), l'**application** garde les passes et les ports,
les **adaptateurs** gardent les appels sortants. Un plugin est un **module
transversal** qui fournit, pour chacune de ces couches, ce qui lui est
propre, et le registre le branche aux points de jonction existants. Le
crate `plugins` dépend de `domain`, `application` et `catalog-api` ; ni
l'opérateur ni le portail ne connaissent un plugin par son nom.

---

## 6. Detailed design

### 6.1 Le manifeste

`crates/plugins/src/<id>/plugin.yaml`, validé par un schéma JSON commité
(`crates/plugins/plugin.schema.json`) et par un test :

| Clé | Sens | Contraintes |
| --- | --- | --- |
| `id` | identifiant | étiquette DNS, 1 à 30 caractères, unique, **ne change jamais** |
| `title` | nom affiché | 1 à 40 caractères |
| `provides.tabs[]` | `{id, title, on: component\|brick}` | `id` étiquette DNS, unique dans le plugin |
| `provides.pages[]` | `{id, title}` | idem |
| `provides.checks[]` | noms de checks | préfixés par l'id du plugin s'ils ne sont pas `<id>` (§6.5) |
| `provides.facets` | booléen | |
| `provides.sources[]` | `{port, kind}` | `port` parmi les ports ouverts (§6.3) |
| `provides.offers[]` | `{id, behavior}` | §6.7 |
| `needs.egress[]` | `{from: config.<clé>}` ou `{host, port}` | `https` hors cluster, `http` vers `*.svc` seulement (même règle que la RFC 0019) |
| `needs.rbac[]` | règles Kubernetes `{apiGroups, resources, verbs}` | lecture seule sauf exception relue (§7, T3) ; jamais `secrets` |
| `needs.secrets[]` | clés de config qui désignent un fichier | sous `/run/secrets/plugins/<id>/` |
| `needs.features[]` | autres plugins ou fonctionnalités requis | vérifié au démarrage |
| `config` | schéma JSON des clés du plugin | `additionalProperties: false` |
| `metrics[]` | noms des métriques | préfixe `weebo_plugin_<id>_` |
| `side` | `operator`, `portal` ou les deux | |

Le **chart** lit les manifestes par `.Files.Get` (ils sont copiés dans
`deploy/charts/weebo-portail/plugins/` par `task recu`, comme les CRD
aujourd'hui) et en tire, pour chaque plugin activé :

- les règles RBAC de l'opérateur (`needs.rbac`) dans un `ClusterRole`
  `catalog-operator-plugin-<id>` à part, lié seulement si le plugin est
  activé ;
- l'egress (`needs.egress`) dans la NetworkPolicy de l'opérateur ;
- le bloc `[plugins.<id>]` de la configuration, par `toToml` sur
  `plugins.<id>.config` (aucun gabarit à la main) ;
- le montage du secret `plugins.<id>.secret`.

Le **Rust** inclut le manifeste par `include_str!`, le désérialise au
démarrage et valide `[plugins.<id>]` contre `config` avant d'appeler le
`validate()` du plugin. Le test `manifests_match_the_code` vérifie que les
checks, onglets, sources et métriques que le code du plugin déclare sont
ceux du manifeste, et que la copie du chart est à jour.

### 6.2 Le contrat Rust

```rust
// crates/plugins/src/lib.rs (esquisse)
pub trait Plugin: Send + Sync + 'static {
    /// Le manifeste, include_str!("plugin.yaml") désérialisé une fois.
    fn manifest(&self) -> &'static Manifest;

    /// Valide [plugins.<id>] (déjà conforme au schéma) et prépare l'état.
    /// Une erreur arrête le démarrage, avec l'id et la clé.
    fn start(&self, cfg: &toml::Value, ctx: &StartContext)
        -> Result<Box<dyn Running>, PluginError>;
}

pub trait Running: Send + Sync {
    /// Appelé une fois par passe des projets, après les fonctionnalités
    /// cœur, avec ce que la passe sait déjà (composants, forges, Argo CD).
    /// Borné par `budget` (délai, taille) ; une erreur ne touche que ce
    /// plugin.
    fn pass<'a>(&'a self, facts: &'a PassFacts, budget: Budget)
        -> BoxFuture<'a, Result<PluginOutput, PluginError>>;

    /// Les sources que ce plugin enregistre (§6.3).
    fn sources(&self) -> Vec<RegisteredSource> { Vec::new() }

    /// Les règles d'offre (§6.7).
    fn offer_behavior(&self, offer: &str) -> Option<&dyn OfferBehavior> { None }
}

pub struct PluginOutput {
    pub panels: Vec<PanelWant>,     // (composant, onglet) -> blocs
    pub checks: Vec<(ComponentRef, Check)>,
    pub facets: Vec<(ComponentRef, Facet)>,
}
```

Deux choix assumés :

- **`dyn` à la frontière du plugin, et seulement là.** Les ports actuels
  sont des RPITIT sans `dyn`, ce qui oblige `run` à porter un paramètre
  générique par fonctionnalité. Une liste hétérogène de plugins demande un
  objet trait ; le coût (une allocation de future par plugin et par passe)
  est négligeable devant un appel réseau. Les ports internes ne changent
  pas.
- **Le plugin rend des intentions, il n'écrit pas.** `PluginOutput` passe
  par les mêmes écrivains que le cœur : `StatusWriter` pour les checks (la
  règle T1 de la RFC 0008 tient), l'ordre total et la borne de 32 pour les
  facettes, et un écrivain de `CatalogPanel` qui compare et n'écrit que sur
  changement. Un plugin n'a pas de client Kubernetes en écriture.

`PassFacts` expose en lecture ce que la passe a déjà lu (composants,
`ApplicationView`, forges par `ForgeView` et la lecture de fichiers bornée
`read_files`), pour qu'un plugin ne relise pas le cluster ni les forges.

### 6.3 Sources : des ports ouverts par `kind`

Un port devient **ouvert** quand ses adaptateurs sont choisis par une
chaîne `kind` dans un registre plutôt que par un `enum` fermé. Cette RFC
ouvre deux ports, ceux qui ont déjà plusieurs adaptateurs ou en attendent :

- `AlertSource` : `SourceKind` devient une table `kind -> constructeur`,
  alimentée par le cœur (`alertmanager`, `gatus`, `uptime-kuma`) et par les
  plugins (`provides.sources: [{port: alerts, kind: clickstack}]`). La règle
  « a-t-il un jeton » passe dans le constructeur, et le chart la lit dans le
  manifeste au lieu de `ne .kind "gatus"` ;
- `EolSource` : même traitement, pour une source d'EOL interne.

Les autres ports (`ComponentStore`, `Forge`, `OfferStore`…) restent fermés :
ils sont le cœur, pas des points d'extension.

### 6.4 Onglets : `CatalogPanel` et l'accès par onglet ouvert

**La CRD.** `CatalogPanel` (`catalog.weebo.io/v1alpha1`, namespacée), un
objet par composant, plugin et onglet, nommé
`<composant>.<plugin>.<onglet>` (tronqué et suffixé d'un hachage au-delà de
253 caractères), avec une référence de propriétaire vers le `Component`
(il part avec lui). `status` porte `blocks[]` (§4.2), `observedAt`,
`source`, `error?`. Taille bornée à **64 KiB** sérialisés : au-delà, le
panneau est écrit avec un seul bloc `text` « contenu trop grand » et une
métrique compte le refus. Labels `catalog.weebo.io/plugin`,
`catalog.weebo.io/tab`, `catalog.weebo.io/component`.

**L'accès.** Aujourd'hui `ComponentSpec.tabs` n'accepte que `build` et
`operations` (CEL, `maxProperties = 2`). Il devient une table ouverte dont
les clés sont `build`, `operations` ou `<plugin>.<onglet>` (CEL : motif
`^(build|operations|[a-z0-9-]+\.[a-z0-9-]+)$`, `maxProperties = 16`). La
règle de lecture (`tab_access`, RFC 0008) ne change pas : défaut de la
team, puis ce que `tabs.<clé>` dit. `TabGrants` passe d'une liste de deux
entrées littérales à une liste construite depuis le registre : un
`ClusterRole` `catalog-panel-reader` unique (lecture de `catalogpanels`)
et un `RoleBinding` par (namespace, plugin, onglet) qui le restreint par
`resourceNames`, nommés comme aujourd'hui avec le préfixe de l'onglet.

**Le portail.** Une route générique
`GET /components/{ns}/{name}/panels/{plugin}/{tab}` lit le `CatalogPanel`
avec le jeton de la personne (namespace de la team d'abord, copie publique
ensuite, comme `read_operations`). Un refus rend 404, pas 403 : on ne dit
pas qu'un onglet existe à qui ne peut pas le lire. `get_component` ajoute
au DTO la liste des onglets de plugins lisibles, lue en parallèle comme
l'onglet Exploitation.

**L'interface.** `ui/src/route.ts` gagne un membre `{ page: "component",
tab: "p:<plugin>.<onglet>" }` et un membre `{ page: "plugin", plugin, id }` ;
la bande de `ProjectCard.vue` itère sur les onglets cœur puis sur ceux de
`/me.plugins` ; `App.vue` gagne une branche pour les pages de plugin. Plus
aucun ajout de plugin ne touche ces fichiers.

### 6.5 Checks et facettes

Un plugin réutilise `CheckProvider` (domaine) : `tab()` vaut l'onglet du
plugin, ou `Tab::Code` pour un check de carte sans onglet. Les checks
produits passent par `StatusWriter` ; un check dont le nom n'est pas
déclaré dans le manifeste est **refusé** (journal d'erreur et métrique),
pas écrit. Le nom est `<id>` ou `<id>-<nom>` : aucun plugin ne peut
écraser `ci`, `argocd` ou un check d'un autre plugin.

La règle « une source muette garde son dernier check » (aujourd'hui
recopiée pour `branch-protection` et `runbook`) devient celle du registre :
si `pass()` échoue ou dépasse son budget, les checks et panneaux du plugin
gardent leur dernière valeur, `stamp` montre son âge, et au-delà de
`stale_after` (trois passes par défaut) les checks passent à `unknown`
avec la raison `plugin-stale`.

Les libellés et raisons d'un check viennent du manifeste
(`checks[].label`, `checks[].reasons{}`), servis par `/me`, au lieu des
listes de `health.ts` et `messages.ts` codées en dur.

`Facet.source` est aujourd'hui un `enum` fermé (`Argocd`, `Angos`,
`Batlehub`, `Authentik`). Il devient une chaîne (cœur ou id de plugin),
avec le même ordre total et la même borne de 32.

### 6.6 Composant Vue propre à un plugin

Quand les blocs ne suffisent pas (un graphe, une carte), un plugin peut
livrer `ui/src/plugins/<id>/<onglet>.vue`, inscrit dans
`ui/src/plugins/index.ts` (une ligne, `defineAsyncComponent` pour qu'il ne
pèse que s'il s'affiche). Il reçoit le `CatalogPanel` déjà lu et ne fait
**aucun appel réseau propre** : une règle eslint
(`no-restricted-imports` sur le client HTTP dans `ui/src/plugins/**`)
l'impose. Les revues accessibilité et écoconception s'appliquent comme à
toute interface.

### 6.7 Offres de self-service

Les offres sont déjà des données (`selfService.offers`, rendues par
`toToml`). Ce qui manque est la place pour une **règle propre** à une offre
quand le schéma de la CRD cible ne suffit pas : aujourd'hui `owner_only()`
(dans `routes/self_service.rs`) et le sens de `server_set` sont codés pour
`ForgejoOrganization`. Le contrat :

```rust
pub trait OfferBehavior: Send + Sync {
    /// Valeurs posées par le serveur, jamais par le formulaire.
    fn server_set(&self, viewer: &Viewer, form: &FormValues) -> Vec<(Path, Value)>;
    /// Refus propre à l'offre, après la validation par le schéma.
    fn check(&self, viewer: &Viewer, form: &FormValues) -> Result<(), OfferRefusal>;
}
```

Une offre de la configuration désigne sa règle par
`behavior: <plugin>.<règle>` ; `ForgejoOrganization` devient le premier
plugin d'offre (`forgejo-org`), à comportement identique. Le portail
n'obtient aucun droit de plus : l'offre ouvre toujours une pull request
avec le jeton OAuth de la personne (RFC 0010).

### 6.8 Configuration, démarrage et balayage

```toml
[plugins.<id>]
enabled = true          # absent ou false : éteint
# ... clés du plugin, validées par son schéma puis par start()
```

Au démarrage, pour chaque plugin du registre :

1. lire `[plugins.<id>]` ; absent ou `enabled = false` : le plugin est
   **éteint** ;
2. valider contre le schéma du manifeste, puis `needs.features` ;
3. appeler `start()` ; une erreur arrête le processus ;
4. sonder la CRD `CatalogPanel` si le plugin a des onglets (comme
   `crd_fields` aujourd'hui) : absente ou ancienne, les onglets du plugin
   sont coupés avec une erreur, ses checks continuent.

**Éteint veut dire balayé.** À chaque passe, l'écrivain de `CatalogPanel`
supprime les panneaux dont le label `catalog.weebo.io/plugin` désigne un
plugin éteint ou inconnu, et les checks d'un plugin éteint sont retirés des
statuts (filtre par préfixe de nom). Les droits du balayage (`delete` sur
`catalogpanels`) sont ceux de l'opérateur, une fois pour tous les plugins ;
le `ClusterRole` propre d'un plugin éteint n'est plus lié par le chart.

### 6.9 Métriques

Un jeu commun, émis par le registre pour chaque plugin activé :

| Métrique | Type | Labels |
| --- | --- | --- |
| `weebo_plugin_up` | gauge | `plugin` (1 si la dernière passe a réussi) |
| `weebo_plugin_pass_seconds` | histogramme | `plugin` |
| `weebo_plugin_last_success_seconds` | gauge | `plugin` |
| `weebo_plugin_refused_total` | compteur | `plugin`, `reason` (`undeclared-check`, `panel-too-large`, `budget`) |

Plus les métriques propres déclarées dans le manifeste, préfixées
`weebo_plugin_<id>_`. `docs/metriques.md` gagne une section générée depuis
les manifestes par `task recu`, ce qui ferme l'oubli constaté pour les
alertes.

### 6.10 Ce qui reste du cœur

Ne deviennent **pas** des plugins : la lecture des forges et des
descripteurs, la passe des composants, les droits par team
(`NamespaceGrants`), le catalogue des briques, le graphe, l'authentification.
Ce sont les faits sur lesquels les plugins s'appuient. Les fonctionnalités
existantes (technologies, build, interfaces, exploitation, alertes,
déploiements, usage des workspaces, self-service) **peuvent** migrer ; la
§13 fixe l'ordre et la règle.

---

## 7. Security

Le modèle de menace de la RFC 0007 s'applique ; cette RFC ajoute :

| # | Menace | Parade |
| --- | --- | --- |
| T1 | Un plugin écrit un check sous le nom d'un autre (`argocd`, `ci`) et masque un problème | Noms préfixés par l'id, déclarés au manifeste, refusés sinon (§6.5) ; `StatusWriter` reste le seul écrivain |
| T2 | Un plugin obtient plus de droits qu'il n'en faut | RBAC tiré du manifeste, dans un `ClusterRole` par plugin, lié seulement s'il est activé ; un test du chart refuse `secrets`, `*`, et tout verbe d'écriture hors d'une liste d'exceptions commitée et relue |
| T3 | Un plugin appelle n'importe quel hôte | Egress tiré du manifeste et de la config validée (`https` hors cluster, `http` vers `*.svc`, pas de `@` ni de `{…}` dans l'hôte) ; la NetworkPolicy bloque le reste |
| T4 | Contenu hostile dans un panneau (HTML, script, lien `javascript:`) | Blocs en texte brut, jamais `v-html` ; liens `https://` seulement, hôte dans `link_hosts` de la config du plugin (comme les sources d'alertes, RFC 0019) ; bornes de taille par bloc et par panneau |
| T5 | Fuite d'un panneau à une team qui ne doit pas le voir | Même règle d'accès par onglet que la RFC 0008, appliquée par `RoleBinding` restreint par `resourceNames` ; le portail lit avec le jeton de la personne et rend 404 sur refus |
| T6 | Un plugin lent ou en panne bloque la passe des projets | Budget par plugin (délai, défaut 20 s ; taille), erreur isolée, dernière valeur gardée (§6.5) ; un `panic` est rattrapé à la frontière du plugin et compté |
| T7 | Un composant Vue de plugin appelle une API à lui | Aucun appel réseau dans `ui/src/plugins/**` (règle eslint), il reçoit des données déjà lues |
| T8 | Un secret de plugin lu par un autre plugin | Un montage par plugin sous `/run/secrets/plugins/<id>/`, chemin vérifié au démarrage (pas de `..`, pas de lien hors du dossier) |

Un plugin est du code de ce dépôt : il passe par la même revue, les mêmes
lints (`clippy -D warnings`, gardes de la RFC 0007), les mêmes audits. Le
contrat ne protège pas contre un plugin malveillant ; il rend visible et
vérifiable ce qu'un plugin honnête demande.

---

## 8. Supply chain

Aucune dépendance nouvelle : les manifestes sont lus par `serde-saphyr`
(déjà le parseur YAML du dépôt, avec budget) et la configuration d'un
plugin est validée par `jsonschema` (déjà au graphe, épinglé `=0.63.2`,
utilisé par le self-service). Un plugin qui ajoute une dépendance la
justifie dans sa PR ; `task audit` la couvre comme le reste.

---

## 9. Data and privacy

Un panneau contient ce que sa source dit d'un composant : rien de
personnel n'est attendu. Un plugin qui affiche des personnes (auteurs,
astreinte) le déclare dans son manifeste (`personal_data: true`) et suit la
règle de la RFC 0018 pour le contact : un identifiant de team ou un canal,
pas une personne, sauf décision écrite.

---

## 10. Operability

- **Diagnostic.** `weebo_plugin_up` et `weebo_plugin_last_success_seconds`
  par plugin ; un panneau montre son `stamp` et son `error` ; « À propos »
  liste les plugins actifs.
- **Alerte proposée.** `weebo_plugin_up == 0` pendant 15 min sur un plugin
  activé (avertissement).
- **Couper un plugin.** `enabled: false` dans les valeurs ; la passe
  suivante balaie ses panneaux et checks, le chart retire son rôle et son
  egress.
- **Retour arrière du portail.** Un portail plus ancien ignore
  `CatalogPanel` (la CRD reste, inerte) ; à supprimer à la main si on ne
  revient pas.

---

## 11. Other concerns

**Écoconception.** Le registre ne lance un plugin que s'il est activé ; une
passe de plugin s'appuie sur les faits déjà lus (`PassFacts`) au lieu de
relire ; les composants Vue de plugins sont chargés à la demande ; les
panneaux ne sont réécrits que sur changement.

**Accessibilité.** Le rendu générique des blocs est écrit et revu une fois
(RGAA 4 / WCAG 2.1 AA) ; chaque plugin en hérite. Un composant Vue propre
passe la revue accessibilité.

**Documentation.** `docs/plugins.md` : écrire un plugin (le manifeste, le
contrat, un exemple complet, la liste de contrôle de revue), et la liste
des plugins du dépôt, générée depuis les manifestes.

---

## 12. Alternatives considered

| Option | Pour | Contre | Décision |
| --- | --- | --- | --- |
| **A. Statu quo** : chaque fonctionnalité cousue à la main | rien à écrire | le coût du §2 croît avec chaque ajout ; les copies divergent déjà | écartée |
| **B. Modules du dépôt, manifeste et registre** (cette RFC) | un endroit par plugin, droits et egress vérifiables, invariants de la RFC 0007 gardés, une seule image | `dyn` à la frontière ; CRD nouvelle ; migration du `tabs` | **retenue** |
| **C. Cargo features par plugin** | image plus petite sans un plugin | une image par combinaison, CI multipliée ; écarté par la RFC 0007 pour Backstage pour la même raison | écartée (compatible plus tard si la taille compte) |
| **D. Service HTTP par plugin, déclaré par CRD** | plugins hors dépôt, par les teams, langage libre | un service et un egress de plus par plugin ; le portail ou l'opérateur appelle du code non relu ; contrat réseau à versionner | écartée pour maintenant ; `CatalogPanel` la rend possible (un contrôleur externe écrit des panneaux) |
| **E. WASM dans l'opérateur** | bac à sable, hors dépôt possible | runtime à embarquer et auditer, interface hôte à concevoir (lecture des faits, HTTP sortant), outillage immature pour un gain que personne ne demande encore | écartée |
| **F. Micro-frontends** (module fédéré par plugin) | UI libre par plugin | bundle et version par plugin, surface XSS large, contraire à « aucun HTML venu d'une source » | écartée |
| **G. Plugins Backstage** | écosystème | déjà écarté par la RFC 0007 (image à reconstruire par plugin, modèle de droits différent) | écartée |

---

## 13. Rollout and compatibility

**Phase 0 à rendu identique.** Le registre, le manifeste, le chart
générique et la CRD `CatalogPanel` arrivent sans aucun plugin activé : le
TOML rendu, le RBAC et la NetworkPolicy des valeurs par défaut et des
valeurs de test sont **identiques octet pour octet** à ceux de la version
précédente (test du chart). C'est la garantie que le refactor ne change
rien.

**Configuration.** `[features.*]` reste lu. Une fonctionnalité qui migre
garde ses clés : `[features.checks] runbook = true` est lu comme
`[plugins.runbook] enabled = true` jusqu'à la version qui l'annonce
retirée (au moins deux versions mineures, comme `dashboardUrl` pour la
RFC 0018), avec un avertissement au démarrage.

**CRD.** `tabs` s'ouvre de façon compatible : toute valeur valide avant
l'est après. `Facet.source` passe d'un `enum` à une chaîne de même valeur.
Le chart applique les CRD avant l'opérateur (Argo CD le fait à la
synchro) ; un opérateur nouveau sur une CRD ancienne coupe les onglets de
plugins et garde le reste (§6.8).

**Ordre de migration des fonctionnalités** (chacune quand on la retouche,
§15 décision 4) : `runbook` et `branch-protection` (des checks seuls,
pilotes de la phase 1), puis l'offre `forgejo-org`, puis les sources
d'alertes, puis `technologies`. Exploitation et Build restent des onglets
cœur tant que rien ne pousse à les migrer : leurs objets
(`CatalogOperations`, `CatalogBuild`) ne sont pas réécrits en
`CatalogPanel`.

---

## 14. Test plan

- **Manifestes** : schéma JSON, unicité des ids, préfixes des checks et
  métriques, `manifests_match_the_code`, copie du chart à jour.
- **Chart** : rendu identique sans plugin (phase 0) ; avec le plugin
  d'exemple, `ClusterRole` propre, egress, TOML ; refus de `secrets`, `*`
  et des verbes d'écriture non listés ; `kubeconform` ; assertions de
  `assert-render.sh` avec un cas négatif par règle.
- **Opérateur** : un plugin factice (`testkit`) qui réussit, échoue, dépasse
  son budget, panique, écrit un check non déclaré, rend un panneau trop
  grand ; vérifier l'isolement, la dernière valeur gardée, `unknown` après
  `stale_after`, le balayage quand il est éteint.
- **Envtest** : `CatalogPanel` lisible par la team, illisible par une autre
  (T5), lisible par la copie publique quand `tabs` le dit ; `chart_rbac.rs`
  étendu aux rôles de plugins.
- **Portail** : route des panneaux (200, 404 sur refus), `/me.plugins`,
  dérive OpenAPI.
- **UI** : rendu de chaque bloc (vitest), liens filtrés, texte jamais
  interprété ; onglet de plugin dans la bande ; page de plugin.
- **Fuzz** : désérialisation des blocs d'un panneau et du manifeste.
- **Plugin d'exemple** livré avec la phase 3 (§16) et ses tests enregistrés
  (`testkit`, comme les forges et les alertes).

---

## 15. Decisions and open questions

Toutes tranchées le 2026-12-04 par l'exploitant, comme proposé ; la
décision 8, sans proposition dans la version initiale, est prise sur le
constat de ce que weebo-si déploie.

| # | Question | Décision (2026-12-04) |
| --- | --- | --- |
| 1 | Un crate par plugin ou un crate `plugins` avec un module par plugin ? | **Un crate, un module par plugin** : moins de `Cargo.toml`, un seul point de dépendance ; à revoir si un plugin tire une dépendance lourde |
| 2 | Compiler sans les plugins éteints (Cargo features) ? | **Non** : une image, activation par configuration (§12 C) |
| 3 | `CatalogPanel` neuf, ou étendre `CatalogOperations` ? | **Neuf** : `CatalogOperations` garde son contrat (RFC 0018, 0019) ; un panneau générique n'hérite pas de ses champs |
| 4 | Migrer les fonctionnalités existantes d'un coup ? | **Non** : quand on les retouche, dans l'ordre du §13 ; Exploitation et Build restent cœur |
| 5 | Composants Vue propres aux plugins autorisés dès le début ? | **Oui, en exception** : rendu par blocs par défaut, composant propre sans appel réseau, relu (§6.6) |
| 6 | Métriques : `weebo_plugin_<id>_*` ou `weebo_catalog_*` ? | **`weebo_plugin_*`** : le préfixe dit d'où vient la série, et le jeu commun est le même pour tous |
| 7 | Un plugin côté portail seul (sans opérateur) ? | **Oui pour les pages qui agrègent des données déjà lisibles** (comme Déploiements) ; **non** pour tout appel sortant du portail : le portail reste sans egress nouveau (RFC 0007) |
| 8 | Premier plugin réel après les pilotes ? | **Kyverno, les `PolicyReport`** (`wgpolicyk8s.io`) : Kyverno est déjà déployé par weebo-si, ses rapports sont dans le cluster, par namespace. Le plugin `kyverno` lit les `PolicyReport` des namespaces de team (droit `list` seul, aucun egress, aucun secret), rattache chaque résultat à son composant par le label de l'objet, écrit un onglet « Conformité » (blocs `facts` et `table` : règle, objet, résultat) et un check `kyverno` (`todo` s'il y a un échec, `watch` s'il n'y a que des avertissements). SonarQube, Trivy et OpenCost ne sont pas déployés : ils attendront d'exister. **Rouverte le 2026-12-04** (phase 3) : weebo-si coupe les rapports de Kyverno (`2.argo/helm/hook/main/templates/kyverno/kyverno.yaml` : reporting désactivé, CRD `wgpolicyk8s.io` supprimées), il n'y a donc pas de `PolicyReport` à lire. La phase 3 livre le socle seul, exercé par un plugin de test ; le premier plugin réel est à choisir |
| 9 | `maxProperties` de `tabs` : 16 ? | **16** ; à ajuster si plus d'un plugin par team a besoin d'un réglage d'accès |
| 10 | Le webhook de réveil (RFC 0019) ouvert aux sources de plugins ? | **Oui si la source le déclare** (`provides.sources[].webhook`), même authentification |

---

## 16. Implementation phases

| Phase | Contenu | Visible ? |
| --- | --- | --- |
| **0** | Crate `plugins`, manifeste et schéma, registre vide, `[plugins.*]` lu, chart générique (`.Files.Get`, RBAC, egress, TOML), CRD `CatalogPanel` (non utilisée), `tabs` et `Facet.source` ouverts, métriques communes ; test de rendu identique | non |
| **1** | Checks et facettes par le registre ; pilotes `runbook` et `branch-protection` migrés, `[features.checks]` lu comme alias ; libellés depuis le manifeste | non (même rendu) |
| **2** | Ports ouverts : `AlertSource` et `EolSource` par `kind` ; sources d'alertes du cœur inscrites dans la table ; règle « a un jeton » sortie du chart | non |
| **3** | Onglets et pages : écrivain de `CatalogPanel`, `TabGrants` depuis le registre, route générique, `/me.plugins`, rendu par blocs, bande et navigation itérées ; le premier plugin réel est reporté (décision 8 rouverte) | non (aucun plugin à onglet) |
| **4** | Offres : `OfferBehavior`, `forgejo-org` migré ; composant Vue propre (§6.6) si le plugin de la phase 3 en a besoin (aucun : reporté) | non |
| **5** | `docs/plugins.md`, section générée de `docs/metriques.md`, retrait annoncé des alias `[features.*]` migrés | doc |

Chaque phase est une PR, verte sur `task lint`, `task test`,
`task chart:test`, et livrable seule.

---

## 17. References and sources

- [R1] RFC 0007, portail sans privilège, décision 1 « hexagonale à feature
  flags », non-goal Backstage : `docs/rfc/0007-portail-catalogue.md`.
- [R2] RFC 0008, accès par onglet, `CheckProvider`, invariant T1 :
  `docs/rfc/0008-catalogue-etendu-sante.md`.
- [R3] RFC 0010, self-service par pull request :
  `docs/rfc/0010-self-service.md`.
- [R4] RFC 0017, page Déploiements (modèle des pages de plugin) :
  `docs/rfc/0017-deploiements-et-revisions.md`.
- [R5] RFC 0018 et 0019, liens, `dashboardUrl` déprécié, port
  `AlertSource`, webhook : `docs/rfc/0018-exploitation-liens-runbook-contact.md`,
  `docs/rfc/0019-alertes-par-composant.md`.
- Relevé des coutures (2026-12-04, `6179682`) :
  `crates/adapters-inbound/src/lib.rs` (`run`, douze paramètres
  génériques) ; `crates/operator/src/main.rs` (`Features`, `parse`,
  `components`, `crd_fields`) ; `crates/application/src/components.rs`
  (`ComponentPass`, `run_full`) ; `crates/domain/src/build.rs` (`Tab`,
  `TabObject`, `CheckProvider`, `tab_access`) ; `crates/catalog-api/src/lib.rs`
  (`tabs`, règle CEL, `Source`, `Facet`, `MAX_FACETS`) ;
  `crates/adapters-outbound/src/components.rs` (`TabGrants`) ;
  `deploy/charts/weebo-portail/templates/_helpers.tpl`, `operator.yaml`,
  `networkpolicy.yaml`, `catalog.yaml` ; `ui/src/route.ts`, `App.vue`,
  `ProjectCard.vue`, `health.ts`.
- Commits de mesure : `df368d3` (Interfaces et Exploitation, 68 fichiers),
  `cd2b634` (alertes phase 1, 43 fichiers), `8055a6c` et `d493dd6` (une
  source d'alertes de plus, 4 à 9 fichiers), `a2d6eab` (check `runbook`,
  15 fichiers), `2a7413a` (page Déploiements, 21 fichiers).

---

## 18. Écarts à l'implémentation

Phase 0 (branche `feat/rfc-0020-phase-0`, 2026-12-04) :

- **`Facet.source` reste un `enum`.** Le passer en chaîne change l'ordre
  des facettes (ordre de déclaration aujourd'hui, alphabétique pour une
  chaîne) et touche une vingtaine d'endroits ; aucun plugin prévu
  n'apporte de facette (`kyverno` apporte un onglet et un check). Il
  s'ouvre avec le premier plugin qui en a besoin.
- **Les métriques communes** (§6.9) arrivent avec la passe des plugins
  (phase 1) : en phase 0 rien ne tourne, il n'y a rien à mesurer.
- **Pas de `plugin.schema.json`.** La structure `Manifest`
  (`deny_unknown_fields`) et `Manifest::check` sont le seul validateur ;
  un schéma JSON à côté serait une seconde copie de la règle, le défaut
  que le §2 relève.
- **Les noms de checks sont complets dans le manifeste** (`kyverno`,
  `sonarqube-quality-gate`), pas des suffixes : c'est le nom écrit dans le
  statut, vérifié tel quel.
- **Egress `{host, port}`** : le port est gardé, mais `assert-render.sh`
  n'accepte que 443 vers un FQDN, comme pour les sources d'alertes.
- **Le portail ne lit pas encore `[plugins.*]`** : le chart ne le rend que
  pour l'opérateur (`side` `operator` ou `both`) ; la partie portail vient
  avec les onglets (phase 3).
- **Le chart vérifie le rendu** avec un plugin de test
  (`tests/plugin-fixture.yaml`, copié dans une copie du chart par
  `task chart:test`) : le registre est vide, le chemin générique est
  quand même exercé. Le rendu des valeurs par défaut, de
  `values-forges.yaml` et de `values-paths.yaml` est identique à `main`
  octet pour octet (CRD exceptées : `catalogpanel.yaml` s'ajoute, et la
  règle CEL de `tabs` s'ouvre).

Phase 1 (branche `feat/rfc-0020-phase-1`, 2026-12-04) :

- **Le contrat se coupe en deux.** Les checks d'un composant viennent
  d'un crochet **synchrone et sans I/O**, `Running::component_checks`,
  appelé par la passe des projets avec ce qu'elle a déjà lu
  (`ComponentFacts` : statut en cours, `protected` de la tête) : c'est ce
  dont `runbook` et `branch-protection` ont besoin, et cela garde
  l'écriture par composant telle quelle. Le `pass()` asynchrone avec son
  budget, `stale_after` et `plugin-stale` arrivent avec le premier plugin
  qui lit quelque chose (`kyverno`, phase 3) ; il préparera ce que le
  crochet lit. Le contrat vit dans `catalog_application::plugins` (le
  crate `plugins` en dépend), réexporté par `catalog_plugins`.
- **« Pas de réponse »** : le crochet rend `None`, et les checks du
  plugin gardent leur valeur précédente (la règle de `branch-protection`,
  désormais celle du registre). Une panique est rattrapée et vaut `None`.
- **Ordre des checks.** Les checks des plugins sont écrits après ceux du
  cœur : `branch-protection` passe après `argocd` dans
  `status.checks`. Un statut réécrit une fois après la mise à jour, rien
  d'autre.
- **Les libellés restent dans l'interface** (`health.ts`,
  `messages.ts`) pour les deux pilotes, que l'interface connaît déjà ; les
  libellés servis par `/me` depuis le manifeste viennent avec le premier
  plugin qu'elle ne connaît pas (phase 3).
- **Métriques** : `weebo_plugin_up` et `weebo_plugin_refused_total`
  (`undeclared-check`, `panic`) ; `weebo_plugin_pass_seconds` et
  `weebo_plugin_last_success_seconds` avec le `pass()` asynchrone.
- **Chart** : `operator.checks.branchProtection` et `.runbook` sont rendus
  en `[plugins.branch-protection]` et `[plugins.runbook]` par le chemin
  générique ; l'opérateur lit encore `[features.checks]` comme alias, avec
  un avertissement au démarrage.

Phase 2 (branche `feat/rfc-0020-phase-2`, 2026-12-04) :

- **La table des `kind` du cœur est un fichier**, `crates/plugins/kinds.yaml`
  (`kind`, `token`, `webhook`), copié dans le chart en
  `plugins/_kinds.yaml` ; un plugin ajoute les siens par
  `provides.sources[]` (`token` et `webhook` en plus de `port` et `kind`).
  Le Rust (validation de `[features.alerts]`, `eol_kind`) et le chart
  (`token_file` rendu ou non) lisent cette table : le `ne .kind "gatus"`
  du chart a disparu. Un plugin ne reprend jamais un `kind` du cœur.
- **Le constructeur reste dans le code** : les `kind` du cœur gardent
  leurs adaptateurs (`HttpAlertSource`, `EndOfLife`), ceux d'un plugin
  viennent de `Running::alert_source` / `Running::eol_source`, derrière
  `OpenAlertSource` / `OpenEolSource` (cœur ou objet `dyn`). Une source
  d'alertes de plugin s'attache par étiquettes, comme Alertmanager
  (`SourceKind::Plugin`).
- **`eol_kind`** (défaut `endoflife`) est la seule clé de configuration
  ajoutée ; le chart ne la rend pas tant qu'aucun plugin n'apporte de
  source d'EOL (rendu identique).
- Aucun plugin du dépôt n'apporte encore de source : le chemin est testé
  par un plugin factice (`kinds_are_the_cores_then_the_enabled_plugins`)
  et, dans le chart, par le `kind` `fixture-am` du plugin de test.

Phase 3 (branche `feat/rfc-0020-phase-3`, 2026-12-04) :

- **Le socle sans plugin réel.** `kyverno` n'a rien à lire (décision 8
  rouverte) ; l'écrivain, les droits, la route et le rendu sont exercés
  par un plugin de test, de bout en bout dans envtest
  (`crates/portal-http/tests/panels.rs`) : écriture par le compte de
  l'opérateur sous la politique d'admission, lecture par chacun avec son
  identité, balayage. Le `pass()` asynchrone, `stale_after` et les
  libellés servis par `/me` attendent toujours le premier plugin qui lit
  quelque chose.
- **Le crochet des panneaux est synchrone**, comme celui des checks :
  `Running::component_panels` rend les onglets d'un composant ; `None`
  garde les panneaux du plugin tels quels (ni réécrits ni balayés). Un
  onglet hors manifeste est refusé (`undeclared-tab`), un statut de plus
  de 64 Kio est remplacé par un bloc « contenu trop grand »
  (`panel-too-large`).
- **Panneaux des projets confirmés seulement** (team connue), comme le
  Build ; un nom de plus de 253 caractères n'est pas écrit.
- **Droits** : `catalog-panel-reader` (lecture de `catalogpanels`) lié
  par namespace à la team (`catalog-team-panel-readers`), et un `Role`
  `catalog-tab-<plugin>.<onglet>-<composant>` par partage (`tabs.<clé>`,
  `resourceNames`) ; la politique `catalog-operator-grants` admet ces
  `Role` et la liaison à `catalog-panel-reader`, son préfixe passe de
  `catalog-tab-build-`/`catalog-tab-operations-` à `catalog-tab-`.
- **Pas de copie publique des panneaux** : un onglet de plugin est lu dans
  le namespace de la team seulement ; `visibility: Public` sur la clé
  d'un onglet de plugin ne l'ouvre pas encore à tous. La route lira la
  copie publique quand l'opérateur en écrira.
- **Le portail lit `[plugins.<id>] enabled`** (le chart ne lui rend que
  cela) et connaît titres et onglets par le registre ; un id inconnu
  l'arrête au démarrage. La route ne relaie que l'onglet d'un plugin
  activé. `get_component` ajoute `panels` (les clés lisibles), un `get`
  par onglet, côte à côte.
- **Adresse** : `/projets/<ns>/<nom>/<plugin>.<onglet>`, la clé telle
  qu'écrite dans `spec.tabs`, au lieu de `p:<plugin>.<onglet>` : un point
  ne peut pas être un onglet du cœur.
- **Pas de pages de plugin** (`{ page: "plugin" }`) : aucun plugin n'en
  déclare ; elles viennent avec le premier.

Phase 4 (branche `feat/rfc-0020-phase-4`, 2026-12-04) :

- **`OfferBehavior` dit quoi poser, pas comment le lire.** Une règle rend
  ses chemins et, pour chacun, une `ServerValue` d'une liste fermée
  (`ForgejoUserRef` seule) ; le portail lit la valeur avec le jeton de la
  personne, comme avant. Une règle n'apporte donc ni droit ni lecture
  nouvelle au portail (T3), et le crate `plugins` ne dépend pas du
  relais. `check()` (refus propre à l'offre) attend la première offre qui
  en a besoin ; `forgejo-org` n'en a pas.
- **Manifeste** : `provides.offers[]` vaut `{id, group, kind}` (au lieu de
  `{id, behavior}`) : la règle ne s'applique qu'à ce `kind`. Une offre la
  nomme par `behavior: <plugin>.<règle>` (nouveau champ de
  `SelfServiceOffer`, vérifié par le §4.3 de la RFC 0010).
- **`forgejo-org`** est un plugin `side: portal` (ni droit, ni egress,
  ni clé), règle `owner`. **Alias** : une offre avec `server_set`, sans
  `behavior`, sur `ForgejoOrganization` vaut `forgejo-org.owner`
  (`behavior_of`, domaine) ; le chart active `forgejo-org` dès qu'une offre
  a un `server_set` sans `behavior`. Rendu de `values-forges.yaml` :
  `[plugins.forgejo-org]` s'ajoute à la configuration du portail, rien
  d'autre.
- **Fermée si la règle manque** : une offre dont la règle est éteinte,
  d'un autre `kind` ou qui ne pose pas exactement son `server_set` est
  `InvalidOffer` (test `an_organization_is_owned_by_the_developers_forgejo_user`).
- **Pas de composant Vue propre** (§6.6) : aucun plugin n'en a besoin.

Phase 5 (branche `feat/rfc-0020-phase-5`, 2026-12-04) :

- **`docs/plugins.md`** : activer un plugin, en écrire un (manifeste,
  contrat, exemple), la liste de contrôle de revue, et la liste des
  plugins du dépôt **générée** depuis les manifestes. `docs/metriques.md`
  gagne la section générée des métriques propres (vide : aucun plugin
  n'en déclare). Les deux sont écrites par `task plugins:doc` (binaire
  `plugins-doc`, lancé par `task recu`) entre deux commentaires HTML, et
  `the_generated_docs_match_the_manifests` échoue si elles ont dérivé.
- **Retrait annoncé pour 0.10.0** : v0.8.0 est sortie sans les plugins,
  qui arrivent en 0.8.1 ; les alias restent lus en 0.8.x et 0.9.x, une
  période de recouvrement, comme `dashboard_url` (RFC 0018) :
  `[features.checks]` et `operator.checks.*`, et l'offre avec
  `server_set` sans `behavior`. L'opérateur l'écrit au démarrage pour
  chacun ; `values-forges.yaml` garde l'alias exprès, pour qu'il reste
  testé jusque-là. Les alias des sources d'alertes et de `technologies`
  n'existent pas : ces fonctionnalités ne sont pas migrées (§13).

