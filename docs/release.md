# Publier une version

Une version part de `main`, par un tag `vX.Y.Z` :

```bash
task version:check          # les fichiers de version sont d'accord
cog bump --auto --dry-run   # la version que les commits donnent
cog bump --auto             # version:set, commit chore(version), tag, CHANGELOG.md
git push --atomic origin main vX.Y.Z
```

`task version:set VERSION=x.y.z` (appelé par `cog bump`) écrit la version dans
`Cargo.toml`, `Cargo.lock`, `ui/package.json`, `ui/openapi.json` et
`Chart.yaml` (`version` et `appVersion`). Ne jamais en éditer une à la main.

Le tag lance `.github/workflows/release.yml`, qui remplit une release en
**brouillon** :

| Artefact | Où |
| --- | --- |
| Image du portail | `ghcr.io/batleforc/weebo-portail:x.y.z` |
| Image de l'opérateur | `ghcr.io/batleforc/weebo-portail-operator:x.y.z` |
| Chart | `oci://ghcr.io/batleforc/charts/weebo-portail`, version `x.y.z` |
| SBOM des deux images, `checksums.txt` et sa signature | la release |

Images et chart sont signés sans clé (cosign, identité du workflow) ; un CVE
corrigeable HIGH ou CRITICAL fait échouer le run. Une personne relit le
brouillon, lance les commandes de vérification de son texte, puis le publie.

Limite : `linux/amd64` seulement.
