# Rapport de nuit — RFC 0007, 0008, 0009

Branche `feat/rfc-0007-0009`, jamais poussée. Suivi du protocole de
`docs/plan-implementation.md`.

## Démarrage (2026-11-29, 02:03)

- Disque : 124 Gio libres sur `/var/mnt/data`.
- Test de la clé `25D243AB4B6AC9E7` : **échec** (« Pas de pinentry »). Les
  commits sont faits avec `--no-gpg-sign --signoff`. Au réveil :
  `git rebase --signoff -S main`.
- Hooks git non installés (`cog install-hook` jamais lancé) : `cog verify`
  et `gitleaks` sont lancés à la main avant chaque commit.
- Écart : les commits portent `Co-Authored-By: Claude Opus 5.5` (le modèle
  qui tourne cette nuit) et non `Claude Fable 5.2` écrit dans le plan.
- `f4a3e16` docs(rfc) : les trois RFC et le plan.

## Lots

| Lot | État | Commit | `du -sh target` |
| --- | --- | --- | --- |

## Gestes du réveil

1. Signer les commits : `git rebase --signoff -S main`.
2. Sondes « à confirmer » de la RFC 0007 §15 (non sondées cette nuit).
