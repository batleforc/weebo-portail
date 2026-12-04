# Les plugins (RFC 0020)

Un plugin ajoute au portail un check, un onglet sur la fiche d'un projet, une
source d'alertes ou de fin de vie, ou une règle d'offre de self-service, sans
retoucher les couches du cœur. C'est un module de `crates/plugins`, relu
comme le reste du dépôt, et activé par la configuration (`plugins.<id>` du
chart). Le contrat complet et ses raisons : [RFC 0020](rfc/0020-plugins.md) ;
ce qui diffère de la RFC : son §18.

## Les plugins du dépôt

Liste générée depuis les manifestes par `task recu` (`task plugins:doc`) ;
`the_generated_docs_match_the_manifests` échoue si elle n'est pas à jour.

<!-- plugins:start -->
| Plugin | Titre | Côté | Apporte | Droits | Egress | Secrets |
| --- | --- | --- | --- | --- | --- | --- |
| `runbook` | Runbook | opérateur | check `runbook` | — | — | — |
| `branch-protection` | Protection de branche | opérateur | check `branch-protection` | — | — | — |
| `forgejo-org` | Organisation Forgejo | portail | règle d'offre `forgejo-org.owner` (ForgejoOrganization) | — | — | — |
<!-- plugins:end -->

## L'activer

Dans les valeurs du chart :

```yaml
plugins:
  sonarqube:
    enabled: true
    secret: portal-plugin-sonarqube   # quand le manifeste a needs.secrets
    config:                           # ses clés, vérifiées par son schéma
      url: https://sonar.weebo.poc
```

Le chart lit le manifeste copié dans `deploy/charts/weebo-portail/plugins/`
et en tire, pour ce plugin seulement : `[plugins.<id>]` dans la
configuration de l'opérateur (et `enabled` dans celle du portail), son
`ClusterRole` `catalog-operator-plugin-<id>`, son egress, et le montage de
son Secret sous `/run/secrets/plugins/<id>/`. Un id inconnu, une clé que le
schéma refuse, une URL non `https://` ou un secret manquant **arrêtent le
démarrage** avec le nom du plugin et la clé.

## Écrire un plugin

1. Un dossier `crates/plugins/src/<module>/` avec `plugin.yaml` et `mod.rs`.
2. Une ligne dans `PLUGINS` (`crates/plugins/src/lib.rs`).
3. `task recu` : copie le manifeste dans le chart et régénère ces listes.

### Le manifeste

```yaml
# Une phrase : ce que le plugin lit, ce qu'il rend.
id: sonarqube                 # étiquette DNS de 1 à 30 caractères, ne change jamais
title: Qualité du code        # 1 à 40 caractères
side: operator                # operator (défaut), portal ou both
provides:
  checks: [sonarqube-quality-gate]          # <id> ou <id>-<nom>
  tabs: [{ id: qualite, title: Qualité, on: component }]
  sources: [{ port: alerts, kind: sonar, token: true, webhook: false }]
  offers: [{ id: owner, group: forgejo.weebo.io, kind: ForgejoOrganization }]
needs:
  egress: [{ from: config.url }]            # ou { host, port: 443 }
  rbac: [{ apiGroups: [x.io], resources: [reports], verbs: [get, list] }]
  secrets: [token_file]                     # clés de config qui désignent un fichier
  features: []                              # autres plugins requis
config:                                     # le schéma JSON de [plugins.<id>]
  type: object
  additionalProperties: false
  properties:
    url: { type: string }
    token_file: { type: string }
metrics: [weebo_plugin_sonarqube_requests_total]
personal_data: false
```

`Manifest::check` refuse : un id hors forme, un check ou une métrique sans le
préfixe du plugin, un droit d'écriture, sur `secrets` ou en `*`, un schéma de
configuration qui accepte des clés inconnues.

### Le code

```rust
pub struct Sonarqube;

impl Plugin for Sonarqube {
    fn manifest_yaml(&self) -> &'static str {
        include_str!("plugin.yaml")
    }

    /// `config` : [plugins.sonarqube] déjà validé par le schéma, sans `enabled`.
    fn start(&self, config: &toml::Table) -> Result<Box<dyn Running>, PluginError> {
        Ok(Box::new(Sonarqube))
    }
}

impl Running for Sonarqube {
    /// Synchrone, sans I/O : ce que la passe des projets a déjà lu.
    fn component_checks(&self, facts: &ComponentFacts<'_>) -> Option<Vec<Check>> {
        Some(Vec::new())
    }

    /// Les onglets d'un composant, par id d'onglet : des blocs, jamais du HTML.
    fn component_panels(&self, facts: &ComponentFacts<'_>)
        -> Option<Vec<(String, CatalogPanelStatus)>> {
        Some(Vec::new())
    }
}
```

Les autres crochets, tous facultatifs : `Running::alert_source` et
`Running::eol_source` (un `kind` de source déclaré dans `provides.sources`),
et `Plugin::offer_behavior` (une règle déclarée dans `provides.offers`, qui
dit quels chemins le portail pose et d'où vient la valeur, dans la liste
fermée `ServerValue`).

**`None` veut dire « pas de réponse »** : les checks et les panneaux du
plugin gardent leur dernière valeur. Une panique est rattrapée, comptée
(`weebo_plugin_refused_total{reason="panic"}`) et vaut `None`. Un check ou un
onglet absent du manifeste est refusé et compté, jamais écrit.

### Un onglet

Un onglet devient un `CatalogPanel` `<composant>.<plugin>.<onglet>` dans le
namespace de la team, possédé par le `Component`, borné à 64 Kio. Ses blocs
(`text`, `facts`, `links`, `table`, `checks`, `stamp`) sont rendus par
`PanelTab.vue`, une fois pour tous les plugins : du texte, des liens en
`https://` seulement. Qui le lit suit la règle des onglets
([Build et accès par onglet](build-et-onglets.md)) : la team, plus ce que
`spec.tabs."<plugin>.<onglet>"` partage ; l'interface le montre à son
adresse `/projets/<ns>/<nom>/<plugin>.<onglet>`.

## Liste de contrôle de revue

- [ ] Le manifeste dit en une phrase ce que le plugin lit et rend ; ses
      droits sont en lecture et les plus étroits possibles (T2).
- [ ] Son egress vient du manifeste ou d'une URL de sa configuration ;
      aucun hôte en dur dans le code (T3).
- [ ] Ses blocs ne contiennent ni HTML ni Markdown ; ses liens sont en
      `https://` et pointent vers la source lue (T4).
- [ ] Un check ou un onglet ne montre rien qu'une team ne puisse déjà lire
      (T5) ; `personal_data: true` s'il montre des personnes.
- [ ] Ses crochets sont rapides et sans I/O ; une erreur rend `None`, pas une
      valeur inventée (T6).
- [ ] Ses secrets sont des fichiers sous `/run/secrets/plugins/<id>/` (T8).
- [ ] Un test unitaire par check ; un test du chart quand il apporte un
      droit, un egress ou un secret ; la revue accessibilité s'il apporte un
      composant d'interface.
- [ ] `task recu` passé : manifeste copié, listes de cette page et de
      [Les métriques](metriques.md) à jour.

## Alias en voie de retrait

Ces anciennes façons d'activer un plugin sont lues avec un avertissement au
démarrage, et **refusées à partir de 0.10.0** (les plugins arrivent en 0.9.0 : une version de recouvrement) :

| Ancien | Remplacé par |
| --- | --- |
| `[features.checks]` de l'opérateur, `operator.checks.branchProtection` et `.runbook` du chart | `plugins.branch-protection` et `plugins.runbook` (`enabled: true`) |
| une offre avec `server_set` et sans `behavior` (l'organisation Forgejo) | `behavior: forgejo-org.owner` sur l'offre, et `plugins.forgejo-org.enabled: true` |
