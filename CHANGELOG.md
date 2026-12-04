# Changelog
All notable changes to this project will be documented in this file. See [conventional commits](https://www.conventionalcommits.org/) for commit guidelines.

- - -
## [v0.8.1](https://github.com/batleforc/weebo-portail/compare/68ee0cebd9aed70fc3a12ddae04c717a64b962b6..v0.8.1) - 2026-12-04
#### Features
- (**plugins**) RFC 0020 phase 4, offer rules and forgejo-org as a plugin - ([9945b13](https://github.com/batleforc/weebo-portail/commit/9945b13a37e6536b24f7bc7684d38006217ee4d4)) - Max Batleforc, Claude Opus 5.5
- (**plugins**) RFC 0020 phase 3, plugin tabs without a real plugin yet - ([ac960cc](https://github.com/batleforc/weebo-portail/commit/ac960cc499d250868e523c8a135ebc97efb90fe3)) - Max Batleforc, Claude Opus 5.5
- (**plugins**) RFC 0020 phases 1 and 2, checks and open ports as plugins - ([88e5d9c](https://github.com/batleforc/weebo-portail/commit/88e5d9ce6db5e703703b92934b3cd34675305934)) - Max Batleforc, Claude Opus 5.5
- (**plugins**) RFC 0020 phase 0, the plugin contract with no plugin yet - ([e8ba1ed](https://github.com/batleforc/weebo-portail/commit/e8ba1ed0b2b161a591a4c88cbbb72c7f5f0c75db)) - Max Batleforc, Claude Opus 5.5
#### Bug Fixes
- (**chart**) the operator may read the Resource CRD it checks at start - ([aacbf4a](https://github.com/batleforc/weebo-portail/commit/aacbf4a707c7e4c357a9e6e012f8a02d75a299d7)) - Max Batleforc, Claude Opus 5.5
#### Documentation
- (**plugins**) the plugins ship in 0.8.1, the aliases stay refused from 0.10.0 - ([54e258f](https://github.com/batleforc/weebo-portail/commit/54e258f68239cc5919e3897a3cfb91dc8ada13a3)) - Max Batleforc, Claude Opus 5.5
- (**plugins**) the aliases are refused from 0.10.0, not 0.9.0 - ([c0bce03](https://github.com/batleforc/weebo-portail/commit/c0bce03a0c28c28ca6ceaaa1cd560ec362adfa02)) - Max Batleforc, Claude Opus 5.5
- (**plugins**) RFC 0020 phase 5, the plugin guide and generated lists - ([9aedd25](https://github.com/batleforc/weebo-portail/commit/9aedd255f4fc8851fac9619873fba2ca8f5a0faf)) - Max Batleforc, Claude Opus 5.5
- (**reprise**) state of 2026-12-04, RFC 0020 merged and what is left - ([0300c68](https://github.com/batleforc/weebo-portail/commit/0300c6806ea3c514c09b7783647d7f8feabb361e)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0020, the open questions settled as proposed - ([7f1607f](https://github.com/batleforc/weebo-portail/commit/7f1607fe265cf53af7c84544698d027aa9f88b7c)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0020 draft, plugins - ([68ee0ce](https://github.com/batleforc/weebo-portail/commit/68ee0cebd9aed70fc3a12ddae04c717a64b962b6)) - Max Batleforc, Claude Opus 5.5

- - -

## [v0.8.0](https://github.com/batleforc/weebo-portail/compare/32abb35ede0801fe18773c5375ca3e712c5d8c4c..v0.8.0) - 2026-12-04
#### Features
- (**alerts**) Uptime Kuma source and its Prometheus text parser (RFC 0019 phase 5) - ([d493dd6](https://github.com/batleforc/weebo-portail/commit/d493dd643c415312335faefcb12e011f42d73b8f)) - Max Batleforc, Claude Opus 5.5
- (**alerts**) Gatus and Grafana sources (RFC 0019 phase 4) - ([8055a6c](https://github.com/batleforc/weebo-portail/commit/8055a6cfbc164081fa85f99f8d2e78afb76884e8)) - Max Batleforc, Claude Opus 5.5
- (**alerts**) a webhook that only wakes the next pass (RFC 0019 phase 3) - ([bb8dfef](https://github.com/batleforc/weebo-portail/commit/bb8dfefe1fe4799fb7eb7d6e74e6af4cc49dcba3)) - Max Batleforc, Claude Opus 5.5
- (**alerts**) firing alerts in « Ce qui bloque » (RFC 0019 phase 2) - ([1fc3a65](https://github.com/batleforc/weebo-portail/commit/1fc3a6534aefc83284ca7420fa51c443ff6f000d)) - Max Batleforc, Claude Opus 5.5
- (**alerts**) firing alerts per component from Alertmanager (RFC 0019 phase 1) - ([cd2b634](https://github.com/batleforc/weebo-portail/commit/cd2b634da9163fb45444c378162cc027a9355693)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) what changed, from CHANGELOG.md or the release (RFC 0017 phase 3) - ([4d043d8](https://github.com/batleforc/weebo-portail/commit/4d043d83d2f6c34ca55f9228f949307c3658d030)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) weebo-portail's own catalog-info.yaml, with its relations - ([94eb697](https://github.com/batleforc/weebo-portail/commit/94eb697a14473a7ca43e75faa6522d7ff3101b11)) - Max Batleforc, Claude Opus 5.5
- (**chart**) a forgejo forge outside the cluster leaves by FQDN - ([4cee18f](https://github.com/batleforc/weebo-portail/commit/4cee18fc4e0d123660b9ed48384dedbab0694ef3)) - Max Batleforc, Claude Opus 5.5
- (**dashboard**) « Mes workspaces » shows the repository a workspace clones - ([8bf6e4b](https://github.com/batleforc/weebo-portail/commit/8bf6e4bfe37a43feec9e5a173dd763e0484f5738)) - Max Batleforc, Claude Opus 5.5
- (**metrics**) the portal counts sign-ins, apiserver requests and clone checks - ([80115a2](https://github.com/batleforc/weebo-portail/commit/80115a2f03f9f08fcfd360b845fef4c634aaf005)) - Max Batleforc, Claude Opus 5.5
- (**metrics**) the operator counts projects, rights, checks and end of life - ([063e087](https://github.com/batleforc/weebo-portail/commit/063e087a3a410db519c65a341422bb0dc08c89e5)) - Max Batleforc, Claude Opus 5.5
- (**operations**) the runbook and its opt-in check (RFC 0018 phase 3) - ([a2d6eab](https://github.com/batleforc/weebo-portail/commit/a2d6eab6ac62d99466c9d55733d824107e44bbfc)) - Max Batleforc, Claude Opus 5.5
- (**operations**) the team's contact from its namespace (RFC 0018 phase 2) - ([7eedf07](https://github.com/batleforc/weebo-portail/commit/7eedf077f4582c94636c806caedf5f251dc36659)) - Max Batleforc, Claude Opus 5.5
- (**operations**) parameterized links in the Exploitation tab (RFC 0018 phase 1) - ([8c09a43](https://github.com/batleforc/weebo-portail/commit/8c09a43f94e7309444e34b5d18bfe2b19e2fc175)) - Max Batleforc, Claude Opus 5.5
- (**operator**) weebo_catalog_source_up, one gauge per configured source - ([02c8e0f](https://github.com/batleforc/weebo-portail/commit/02c8e0fea17bc7aef280170b6ab540324cf6a1bb)) - Max Batleforc, Claude Opus 5.5
- (**operator**) leader election on the catalog-operator Lease - ([1e903dc](https://github.com/batleforc/weebo-portail/commit/1e903dc9924cdf1f56394eeff8f718e10d3fb169)) - Max Batleforc, Claude Opus 5.5
- (**ui**) keep the bay on screen while the page scrolls - ([d22f77a](https://github.com/batleforc/weebo-portail/commit/d22f77a9a42fdc29ac49a502bdb981124f6c0fdc)) - Max Batleforc, Claude Opus 5.5
- (**ui**) Déploiements page, one row per Argo CD Application (RFC 0017 phase 4) - ([2a7413a](https://github.com/batleforc/weebo-portail/commit/2a7413a7f5fd29126b9852d8f9ad7d5bc9663f99)) - Max Batleforc, Claude Opus 5.5
- (**ui**) a theme preference, System, Light or Dark - ([48074b0](https://github.com/batleforc/weebo-portail/commit/48074b031a6abc7c681b7c63b4d968d778bc9f3c)) - Max Batleforc, Claude Opus 5.5
- (**ui**) a team filter and the bricks in « Ce qui bloque » (RFC 0018 phase 4) - ([c4e34ed](https://github.com/batleforc/weebo-portail/commit/c4e34edb176d194dc9cc64f5cf385ad112331063)) - Max Batleforc, Claude Opus 5.5
- RFC 0017 phase 2, deployed version by image or chart tag - ([acf198c](https://github.com/batleforc/weebo-portail/commit/acf198c8e191f2e35e49b634467c0ac4f1f98032)) - Max Batleforc, Claude Opus 5.5
- deployments and revisions, phase 1 (RFC 0017) - ([a25d29f](https://github.com/batleforc/weebo-portail/commit/a25d29fde5d999eeff53a4419501b3468baecfc0)) - Max Batleforc, Claude Opus 5.5
#### Bug Fixes
- (**alerts**) a brick whose Application name is ambiguous takes no alert - ([70e195e](https://github.com/batleforc/weebo-portail/commit/70e195e680375ac292fb603d5b8e0916077b5cfa)) - Max Batleforc, Claude Opus 5.5
- (**alerts**) bound the webhook's headers, keep a source read when its webhook secret fails - ([00b45c9](https://github.com/batleforc/weebo-portail/commit/00b45c9984eb4268484ccaf62469e7d1b6b5b119)) - Max Batleforc, Claude Opus 5.5
- (**dashboard**) sort the home alerts before the cut, read them eight at a time - ([a776009](https://github.com/batleforc/weebo-portail/commit/a776009aebf70e18e92bd21d305e689e530babc1)) - Max Batleforc, Claude Opus 5.5
- (**deps**) pin-project-lite 0.2.18 was yanked, take 0.2.19 - ([d88d979](https://github.com/batleforc/weebo-portail/commit/d88d979748a8d0f32f2070d02c782778837502f5)) - Max Batleforc, Claude Opus 5.5
- (**operator**) refuse a link_hosts entry that is not a host name, under its own key - ([162d123](https://github.com/batleforc/weebo-portail/commit/162d12303ff006d35ded471c31609db22d8d17a6)) - Max Batleforc, Claude Opus 5.5
- (**ui**) no bay on the self-service page - ([150f1b0](https://github.com/batleforc/weebo-portail/commit/150f1b04f8182dd77b6ff700810b54969b3e1af8)) - Max Batleforc, Claude Opus 5.5
- (**ui**) override cross-spawn to 7.1.2 (GHSA-ghv9-86vm-4v8m) - ([ec3e0e0](https://github.com/batleforc/weebo-portail/commit/ec3e0e0aa7f3daa5fc0d9edf2f06ac53b3ad4625)) - Max Batleforc, Claude Opus 5.5
- (**ui**) the contact link's accessible name starts with its visible text - ([d574616](https://github.com/batleforc/weebo-portail/commit/d57461682a30a409a4c0f4f7cc38b8218353631f)) - Max Batleforc, Claude Opus 5.5
- (**ui**) the bricks' Argo CD words are English in « Ce qui bloque » - ([23af757](https://github.com/batleforc/weebo-portail/commit/23af7575db8ce195eea3838b2420a75fe7f3447b)) - Max Batleforc, Claude Opus 5.5
#### Performance Improvements
- (**catalog**) the project list sends each check's name and value only - ([0669013](https://github.com/batleforc/weebo-portail/commit/0669013b42a3947962c04f9174156b8c59bf679b)) - Max Batleforc, Claude Opus 5.5
#### Documentation
- (**alerts**) say when a source must carry namespaces, and set Grafana's timestamp - ([9b09b59](https://github.com/batleforc/weebo-portail/commit/9b09b5918de82448ae8f3c3b1de4345d0e03c39c)) - Max Batleforc, Claude Opus 5.5
- (**metrics**) write the invalid_client alert, list source_up and leader - ([e1550da](https://github.com/batleforc/weebo-portail/commit/e1550da728d34ecbd522826314bc9f06faecd420)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0017 draft, what is deployed and what changed - ([905ec0d](https://github.com/batleforc/weebo-portail/commit/905ec0d3ab543f0b9d85f31cffd417eec5124ddd)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0018 and 0019 implemented, revision against the tree - ([8109fdc](https://github.com/batleforc/weebo-portail/commit/8109fdc29e615cbf18160ebab2b90f6911b2bebf)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0018 and 0019 accepted, operations links and alerts - ([32abb35](https://github.com/batleforc/weebo-portail/commit/32abb35ede0801fe18773c5375ca3e712c5d8c4c)) - Max Batleforc, Claude Opus 5.5
- reprise of 2026-12-03, RFC 0019 delivered and the CI state - ([1c19b9e](https://github.com/batleforc/weebo-portail/commit/1c19b9e3b1972d17af1ac63900c26f31a16eaddf)) - Max Batleforc, Claude Opus 5.5
- metrics, theme, workspace repository and CRD drift of 2026-12-03 - ([6c9340f](https://github.com/batleforc/weebo-portail/commit/6c9340fb8b37673f61c6b37c5049c795cafb3170)) - Max Batleforc, Claude Opus 5.5
- the cluster checklist of RFC 0007 to 0019, and the §18 the code now covers - ([973690a](https://github.com/batleforc/weebo-portail/commit/973690a1b3e1396e707be9116e4cf68d9969ccd0)) - Max Batleforc, Claude Opus 5.5
#### Tests
- (**crds**) the CRDs vendored from weebo-forgejo are compared with it - ([2554edb](https://github.com/batleforc/weebo-portail/commit/2554edb12569481673ce7ca80a5e25643026a2b6)) - Max Batleforc, Claude Opus 5.5
- (**self-service**) every shipped path matches its offers - ([087157d](https://github.com/batleforc/weebo-portail/commit/087157df81d27b55344d9325ade70037222d5441)) - Max Batleforc, Claude Opus 5.5
- (**self-service**) a team left between the click and Forgejo's return writes nothing - ([cda3d29](https://github.com/batleforc/weebo-portail/commit/cda3d292dc161c9f775e0d05d4f43eee662bc2f5)) - Max Batleforc, Claude Opus 5.5
#### Build system
- (**lint**) wire Spectral on the OpenAPI spec (task openapi:lint) - ([9ae1c7c](https://github.com/batleforc/weebo-portail/commit/9ae1c7c995b98e65b09ba1e6c8438fcb91beeaeb)) - Max Batleforc, Claude Opus 5.5
#### Continuous Integration
- give the conventional commits step a git identity - ([b8b7fd5](https://github.com/batleforc/weebo-portail/commit/b8b7fd5a7119140cfed44b72f80396d55d62883e)) - Max Batleforc, Claude Opus 5.5
#### Miscellaneous Chores
- ignore Claude Code agent worktrees - ([0d1ea12](https://github.com/batleforc/weebo-portail/commit/0d1ea12e2548759a4346842c795a285aa147b2c7)) - Max Batleforc, Claude Opus 5.5

- - -

## [v0.7.0](https://github.com/batleforc/weebo-portail/compare/8c55bafd6099d052b8843156542e3f5290aa1c99..v0.7.0) - 2026-11-30
#### Features
- (**auth**) come back to the asked page after signing in (RFC 0015 phase 3) - ([dc14ccc](https://github.com/batleforc/weebo-portail/commit/dc14ccccc36923f0f89bd8f14a2e2e4fb1d2bbc3)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) a brick says what it uses (RFC 0016 phase 1) - ([da2388f](https://github.com/batleforc/weebo-portail/commit/da2388f27ea1ad338bc51a0a66ed0d6e22d68414)) - Max Batleforc, Claude Opus 5.5
- (**ui**) the viewer's workspaces in the graph (RFC 0016 phase 2) - ([fa5d4dc](https://github.com/batleforc/weebo-portail/commit/fa5d4dccbab5b1aeceadb7d1359d40f703d28888)) - Max Batleforc, Claude Opus 5.5
- (**ui**) real addresses instead of #/ (RFC 0015 phase 2) - ([9fa4d9d](https://github.com/batleforc/weebo-portail/commit/9fa4d9dcbea96b1951048cb834ed52d515990b59)) - Max Batleforc, Claude Opus 5.5
- (**ui**) a graph that scales, overview and centred view (RFC 0015 phase 1) - ([e208476](https://github.com/batleforc/weebo-portail/commit/e208476531f5612688bb01f0cf49ffd18bdc8619)) - Max Batleforc, Claude Opus 5.5
#### Documentation
- (**rfc**) RFC 0016 accepted, bricks and workspaces in the graph - ([8d34c34](https://github.com/batleforc/weebo-portail/commit/8d34c3422252c9938f7cb6f2227731de78b49e1f)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0015 accepted, a graph that scales and real addresses - ([8c55baf](https://github.com/batleforc/weebo-portail/commit/8c55bafd6099d052b8843156542e3f5290aa1c99)) - Max Batleforc, Claude Opus 5.5

- - -

## [v0.6.0](https://github.com/batleforc/weebo-portail/compare/1e313a564a9b0bd149e0f3a9640975db8a32675a..v0.6.0) - 2026-11-30
#### Features
- (**catalog**) technologies found in the tree, package.json read (RFC 0014 phase 3) - ([1e313a5](https://github.com/batleforc/weebo-portail/commit/1e313a564a9b0bd149e0f3a9640975db8a32675a)) - Max Batleforc, Claude Opus 5.5
#### Bug Fixes
- (**deps**) sha2 0.11.2 was yanked, take 0.11.3 - ([73a92d1](https://github.com/batleforc/weebo-portail/commit/73a92d14c18e832eadec411c9075cac880ebee6e)) - Max Batleforc, Claude Opus 5.5

- - -

## [v0.5.0](https://github.com/batleforc/weebo-portail/compare/4ee2d81ae4bb70db7b8d51280f6f0f2e2f8f56a1..v0.5.0) - 2026-11-30
#### Features
- (**catalog**) who uses whom, on the card (RFC 0014 phase 1) - ([77ee9d0](https://github.com/batleforc/weebo-portail/commit/77ee9d01a886bf4cbd3c9538a001aed542fc12c3)) - Max Batleforc, Claude Opus 5.5
- (**operator**) say when the installed Component CRD is too old (RFC 0014 §6.3) - ([393e9df](https://github.com/batleforc/weebo-portail/commit/393e9df9c6df0a7b1389f52c8016265419e99ce1)) - Max Batleforc, Claude Opus 5.5
- (**ui**) a Graphe page of who uses whom (RFC 0014 phase 2) - ([4acf78c](https://github.com/batleforc/weebo-portail/commit/4acf78c6cc4820ea2759cb701807a101672956be)) - Max Batleforc, Claude Opus 5.5
- (**ui**) a card one reads in one go (RFC 0013 phase 3) - ([007d62d](https://github.com/batleforc/weebo-portail/commit/007d62d780e83d65f93ae2282402d8084c395bd1)) - Max Batleforc, Claude Opus 5.5
- (**ui**) a home page that says what is mine (RFC 0013 phase 2) - ([c6b6c87](https://github.com/batleforc/weebo-portail/commit/c6b6c87a0c2d1d9875a9ff01c2cf40b1d05be5f1)) - Max Batleforc, Claude Opus 5.5
- (**ui**) a bay with counts and a catalogue that filters (RFC 0013 phase 1) - ([b50b586](https://github.com/batleforc/weebo-portail/commit/b50b586db66749e0600030b9c61855aaee1d3591)) - Max Batleforc, Claude Fable 5.2
#### Bug Fixes
- (**ui**) the catalogue speaks to a screen reader (RFC 0013 phase 1 end) - ([85a6e62](https://github.com/batleforc/weebo-portail/commit/85a6e6210545a7aba784786ee3fac17b28429c02)) - Max Batleforc, Claude Opus 5.5
#### Documentation
- (**rfc**) RFC 0014 accepted again, its two reopened questions settled - ([add7b56](https://github.com/batleforc/weebo-portail/commit/add7b563ebb58439e5726368f02d67c09073514d)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0014 reopened by its final review - ([434f835](https://github.com/batleforc/weebo-portail/commit/434f835e6df6d3e73a25c88358456805f64be433)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0014 accepted, who uses whom and where the files are - ([9e90179](https://github.com/batleforc/weebo-portail/commit/9e901797b5e9a3c7b9be7a3ef56a3d42123cac2c)) - Max Batleforc, Claude Opus 5.5
- (**rfc**) RFC 0013 accepted, a layout where one finds one's objects - ([2cd0888](https://github.com/batleforc/weebo-portail/commit/2cd088860f407721e3d911cc8eec53fd2d710166)) - Max Batleforc, Claude Fable 5.2
- the handover says both repositories are pushed - ([2f6269e](https://github.com/batleforc/weebo-portail/commit/2f6269e70f86e92cf473021a79b8f559638be759)) - Max Batleforc, Claude Fable 5.2
- the handover between two work sessions - ([652b6ff](https://github.com/batleforc/weebo-portail/commit/652b6ff3075397e52eacc45210cda29a5d2443ba)) - Max Batleforc, Claude Fable 5.2
#### Tests
- (**self-service**) the tampered state always differs from the real one - ([bde2925](https://github.com/batleforc/weebo-portail/commit/bde2925b4cfe203e229c1e2347fb7b795341d63c)) - Max Batleforc, Claude Fable 5.2
#### Miscellaneous Chores
- (**version**) version:set also updates the lockfile of fuzz/ - ([4ee2d81](https://github.com/batleforc/weebo-portail/commit/4ee2d81ae4bb70db7b8d51280f6f0f2e2f8f56a1)) - Max Batleforc, Claude Fable 5.2

- - -

## [v0.4.0](https://github.com/batleforc/weebo-portail/compare/8b361e4f0e1b3b45b8f206816ee68edade43024d..v0.4.0) - 2026-11-30
#### Features
- (**metrics**) pass and request metrics on a port of their own - ([85f7835](https://github.com/batleforc/weebo-portail/commit/85f78352829e24c12c069d07e26401a1816b5150)) - Max Batleforc, Claude Fable 5.2
- (**self-service**) paths, one form and one pull request for several offers (RFC 0012 phases 1 and 2) - ([aa034ef](https://github.com/batleforc/weebo-portail/commit/aa034efea4ddc09ef47f65606a2e1800ddbc4cd6)) - Max Batleforc, Claude Fable 5.2
#### Bug Fixes
- the twenty findings of the whole-project review - ([56e906a](https://github.com/batleforc/weebo-portail/commit/56e906ab86a80a3601939fc2938cf3553311417c)) - Max Batleforc, Claude Fable 5.2
#### Documentation
- (**rfc**) RFC 0012 accepted, the operator's decisions 3 to 7 - ([a1a70d5](https://github.com/batleforc/weebo-portail/commit/a1a70d55ad93e169281387cd7735626fa8dd756c)) - Max Batleforc, Claude Fable 5.2
- (**rfc**) draft RFC 0012, a path that chains the self-service offers - ([4b2f879](https://github.com/batleforc/weebo-portail/commit/4b2f8795455973b7eb3446bc868e211f86a0e545)) - Max Batleforc, Claude Fable 5.2
- record RFC 0011 delivered and the faster refresh [skip ci] - ([8b361e4](https://github.com/batleforc/weebo-portail/commit/8b361e4f0e1b3b45b8f206816ee68edade43024d)) - Max Batleforc, Claude Fable 5.2

- - -

## [v0.3.0](https://github.com/batleforc/weebo-portail/compare/881d3dd6ddabf2adb92544c4b2c6d0a4dcc062f6..v0.3.0) - 2026-11-30
#### Features
- (**self-service**) boolean fields, and a name bounded by the team or its prefix (RFC 0011 phase 1) - ([ed30440](https://github.com/batleforc/weebo-portail/commit/ed30440c9efaeff7c28542f2f2a773bcf32603c1)) - Max Batleforc, Claude Fable 5.2
#### Documentation
- (**rfc**) RFC 0011 in review, the operator's decisions 2 to 6 - ([5a533b3](https://github.com/batleforc/weebo-portail/commit/5a533b30b35d890ac8f655e4a96c51033257d239)) - Max Batleforc, Claude Fable 5.2
- (**rfc**) draft RFC 0011, creating a project repository from the self-service - ([881d3dd](https://github.com/batleforc/weebo-portail/commit/881d3dd6ddabf2adb92544c4b2c6d0a4dcc062f6)) - Max Batleforc, Claude Fable 5.2

- - -

## [v0.2.0](https://github.com/batleforc/weebo-portail/compare/8b7392c627a3b00fddc336b98ee32fce7ae130d7..v0.2.0) - 2026-11-29
#### Features
- « Mon compte », the token's claims next to the apiserver's view of them - ([0dc0fb9](https://github.com/batleforc/weebo-portail/commit/0dc0fb9f74b1b80cb0b93874e8c554ca2daf609f)) - Max Batleforc, Claude Fable 5.2
#### Documentation
- record the private declaration repositories and what was observed [skip ci] - ([30419cf](https://github.com/batleforc/weebo-portail/commit/30419cf9b27c0e74cf93df35d1fcba746eb22a52)) - Max Batleforc, Claude Fable 5.2
- record the self-service offer observed open on the cluster [skip ci] - ([4ce1853](https://github.com/batleforc/weebo-portail/commit/4ce1853005a853b1ebb7e4d9c2fca594c730d1f5)) - Max Batleforc, Claude Fable 5.2
- record the first deployment and the four defects it found [skip ci] - ([8b7392c](https://github.com/batleforc/weebo-portail/commit/8b7392c627a3b00fddc336b98ee32fce7ae130d7)) - Max Batleforc, Claude Fable 5.2

- - -

## [v0.1.1](https://github.com/batleforc/weebo-portail/compare/26a56f04da88a64beb22433c8bfc18de80e1c0fc..v0.1.1) - 2026-11-29
#### Bug Fixes
- (**ci**) generate the API client before the UI lint and tests - ([26a56f0](https://github.com/batleforc/weebo-portail/commit/26a56f04da88a64beb22433c8bfc18de80e1c0fc)) - Max Batleforc, Claude Fable 5.2
- install a rustls provider at start, the operator crashed on its first TLS client - ([a99f9f3](https://github.com/batleforc/weebo-portail/commit/a99f9f36e34bd01e4309ecb8dda63cf672497bcc)) - Max Batleforc, Claude Fable 5.2
#### Documentation
- (**rfc**) RFC 0010 decision 26, Forgejo token lifetimes stay at their defaults - ([64e6dc8](https://github.com/batleforc/weebo-portail/commit/64e6dc87ba468d9d3a72566c77935b2a99ed6855)) - Max Batleforc, Claude Fable 5.2
- (**rfc**) land RFC 0010, decision 25 and the revision against the tree - ([8d18bbf](https://github.com/batleforc/weebo-portail/commit/8d18bbf74e556b3956812cd3ed28659fbd931ebe)) - Max Batleforc, Claude Fable 5.2
- record the merge of weebo-si into develop [skip ci] - ([da60341](https://github.com/batleforc/weebo-portail/commit/da6034127dc86d83ea204f083dde0235ae0fd0c8)) - Max Batleforc, Claude Fable 5.2
- record the declaration teams' members and approvals [skip ci] - ([b03b48b](https://github.com/batleforc/weebo-portail/commit/b03b48ba43d204100b64adc2d862efd4fed0ed22)) - Max Batleforc, Claude Fable 5.2
- record the team repositories declared through the Forgejo CRDs [skip ci] - ([aa8f9b3](https://github.com/batleforc/weebo-portail/commit/aa8f9b3728d63edf8edc48c068c150a7448b2b46)) - Max Batleforc, Claude Fable 5.2
- record the weebo-forgejo v0.12.1 release and the landed RFC 0010 [skip ci] - ([c470895](https://github.com/batleforc/weebo-portail/commit/c470895d47348cd96c4f775801524ea7094021d7)) - Max Batleforc, Claude Fable 5.2
- record the weebo-forgejo v0.12.0 tag and its blocked image scan [skip ci] - ([8d04a5c](https://github.com/batleforc/weebo-portail/commit/8d04a5c918b61976f32964a61335f77d2b24d75a)) - Max Batleforc, Claude Fable 5.2
- record the published release, the merged operators and the weebo-forgejo blocker [skip ci] - ([5bcf871](https://github.com/batleforc/weebo-portail/commit/5bcf871ba058cef892b298160dd3f8d99b2797b0)) - Max Batleforc, Claude Fable 5.2
- record the public repository, the v0.1.0 release and what remains [skip ci] - ([0fb5b7e](https://github.com/batleforc/weebo-portail/commit/0fb5b7ebf435b626d8b51172fba492750b528d1a)) - Max Batleforc, Claude Fable 5.2

- - -

## [v0.1.0](https://github.com/batleforc/weebo-portail/compare/7ce7c11382376dfd1a28d771047b670686793725..v0.1.0) - 2026-11-29
#### Features
- (**catalog**) add the API kind, IngressRoute hosts, api checks and CatalogOperations - ([df368d3](https://github.com/batleforc/weebo-portail/commit/df368d3913df8be402361f1fe339f5d358762580)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) add the angos, batlehub and authentik sources and the objects check - ([635b10d](https://github.com/batleforc/weebo-portail/commit/635b10d0d914b705c1e55aa0c8252fad59f581e9)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) add the Build tab, commit statuses, tab access rights and the home blocks - ([78e635d](https://github.com/batleforc/weebo-portail/commit/78e635df0c4a1d43de230c2fdf85e2b00ebeb257)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) add project technologies, their end of life and the runtime checks - ([2d5eda3](https://github.com/batleforc/weebo-portail/commit/2d5eda3d4c685fbd41e39b09d33294a987a6b9f4)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) add the github App and gitlab forges, the mirror check and the public copy - ([c533567](https://github.com/batleforc/weebo-portail/commit/c533567eb3a396d06a958aa75e8ac14507d6dc82)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) add the argocd health check, the tabbed project card and the team todo page - ([5f3b459](https://github.com/batleforc/weebo-portail/commit/5f3b4599646ae51dda2ab9eb3b233059a6be690f)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) add the Projets pages with the Component CRD, forgejo forge and team read rights - ([19a63aa](https://github.com/batleforc/weebo-portail/commit/19a63aa6ebbeac8325d68912c0cc48909ba56361)) - Max Batleforc, Claude Opus 5.5
- (**catalog**) add the Briques page with the Resource CRD and the portal OIDC relay - ([fe3fe3d](https://github.com/batleforc/weebo-portail/commit/fe3fe3d001dd1fd16b677ec13d50316af75c8df5)) - Max Batleforc, Claude Opus 5.5
- (**dashboard**) add the clone check with a masked tail of the init log - ([ff9dcb5](https://github.com/batleforc/weebo-portail/commit/ff9dcb5787cd45ea92c0846e82326dbf5c42cd38)) - Max Batleforc, Claude Opus 5.5
- (**dashboard**) add WorkspaceUsage, the Longhorn and quota sources and the workspace-volume check - ([57332f9](https://github.com/batleforc/weebo-portail/commit/57332f9679bf26309366a4170bab007bcd2433a1)) - Max Batleforc, Claude Opus 5.5
- (**dashboard**) add the Mes workspaces home and workspace card, read with the viewer's token - ([a85cb32](https://github.com/batleforc/weebo-portail/commit/a85cb325b9c6ae488b87e071dfe388b0e3d6815a)) - Max Batleforc, Claude Opus 5.5
- (**self-service**) the forgejo-organization offer (RFC 0010 phase 3) - ([86ef9ba](https://github.com/batleforc/weebo-portail/commit/86ef9ba4f6a9208717c20ada6bad70ce668de4a7)) - Max Batleforc, Claude Fable 5.2
- (**self-service**) offers, render and pull requests under the developer's identity (RFC 0010 phases 1-2) - ([c457f99](https://github.com/batleforc/weebo-portail/commit/c457f9970ea20e48764b28657c0d4bcd4a2aacfd)) - Max Batleforc, Claude Fable 5.2
- (**socle**) bootstrap the workspace, UI, chart, CI and envtest harness - ([aac2136](https://github.com/batleforc/weebo-portail/commit/aac2136a705c6ae171df70714576e65921f71a39)) - Max Batleforc, Claude Opus 5.5
- (**ui**) rebuild the home around what blocks me, with a command bar and the daily band - ([7b8d8a6](https://github.com/batleforc/weebo-portail/commit/7b8d8a6cd3533eadb7b0ea6adf7b881764a30798)) - Max Batleforc, Claude Fable 5.2
#### Bug Fixes
- (**crd**) write integral schema bounds so trivy scans the CRDs, and add a stub UI mode - ([056650e](https://github.com/batleforc/weebo-portail/commit/056650e968261ffeebd0bf77363100c9a3a5edba)) - Max Batleforc, Claude Fable 5.2
#### Documentation
- (**rfc**) add RFC 0010, self-service, and amend RFC 0007 Q26 - ([a3ae416](https://github.com/batleforc/weebo-portail/commit/a3ae416d73ae1b218756763767ec71971fba790b)) - Max Batleforc, Claude Fable 5.2
- (**rfc**) add RFC 0007, 0008, 0009 and the implementation plan - ([0fdbe03](https://github.com/batleforc/weebo-portail/commit/0fdbe03c0fd6a69d939e818040469fd49fa7aa3b)) - Max Batleforc, Claude Opus 5.5
- record the kit v0.34.0 release and the operators' bump branches - ([d4feccd](https://github.com/batleforc/weebo-portail/commit/d4feccde9fc0537a69aa87b9a1d5f0a9f830664f)) - Max Batleforc, Claude Fable 5.2
- close the night report - ([7bf6b7a](https://github.com/batleforc/weebo-portail/commit/7bf6b7af29f1fdabef59e67ec109a0e0fb8a9030)) - Max Batleforc, Claude Opus 5.5
#### Continuous Integration
- (**release**) version tasks and the tag-triggered release workflow - ([24219ad](https://github.com/batleforc/weebo-portail/commit/24219adbc443fe6fa73918725345e25f5971d17e)) - Max Batleforc, Claude Fable 5.2

- - -

Changelog generated by [cocogitto](https://github.com/cocogitto/cocogitto).