<!--
SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
SPDX-License-Identifier: MIT
-->

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Replace shell scripts with rust release and setup commands ([1b75eb3](https://github.com/RAprogramm/cargo-quality/commit/1b75eb31626cd5bce34c85b9bf4ece241ccd70aa))
- Add nushell shell completions support ([06655c2](https://github.com/RAprogramm/cargo-quality/commit/06655c2a5b71c6d031c14445c3709db1dd69ac7d))

### CI/CD

- Drop codecov flags and flag_management to fix unknown badge ([f6e6025](https://github.com/RAprogramm/cargo-quality/commit/f6e6025e13b145dfc507d3f832db80d38427d016))

### Documentation

- Update changelog [skip ci] ([411e97c](https://github.com/RAprogramm/cargo-quality/commit/411e97c5eb6743da4d60f43272384ff54b1b8804))

### Fixed

- Use imported helpers in splitter render and verify ([9eaad3f](https://github.com/RAprogramm/cargo-quality/commit/9eaad3fdb238cf4c7a1b1cac05a66b4540faf814))

### Miscellaneous

- Bump version to 0.8.0 ([769a169](https://github.com/RAprogramm/cargo-quality/commit/769a169b31c76995b57a98c420cfd833cd774c87))
- Up deps ([9d0186e](https://github.com/RAprogramm/cargo-quality/commit/9d0186eaff23f4ff58b404211150d7a021e93c4d))

## [0.7.0] - 2026-12-19

### Added

- **splitter**: Add regex item filters and fix split correctness ([aab232d](https://github.com/RAprogramm/cargo-quality/commit/aab232d759be25101c37d0807482dbaca78fdbc0))
- **splitter**: Complete implementation with watch mode and parallel processing ([c79de24](https://github.com/RAprogramm/cargo-quality/commit/c79de24a3d8eb9fd0f8dda80571ce4bbfdd913b7))
- **splitter**: Implement impl facade splitting - extract methods from impl blocks to child modules ([a4912f9](https://github.com/RAprogramm/cargo-quality/commit/a4912f99d5d589f433c9c3d4c896272d08742778))
- **splitter**: Enhance SplitConfig with new fields ([0e7d573](https://github.com/RAprogramm/cargo-quality/commit/0e7d573aefb7bca088a6d03fbf731a093c727be3))
- **splitter**: Add incremental split API ([703bf75](https://github.com/RAprogramm/cargo-quality/commit/703bf7577cca9f2b80b8f41175372a32cacb8cc8))
- **splitter**: Improve error context for cargo check failures ([cec674e](https://github.com/RAprogramm/cargo-quality/commit/cec674e6e6c66e70e0a8a191aba7404c11506e88))
- **splitter**: Add diff_plan for idempotent dry-run with diff output ([583ed4f](https://github.com/RAprogramm/cargo-quality/commit/583ed4f12e4ee5d99cb2d3df4c694325af804ed8))
- **splitter**: Add pre-flight checks before write_plan ([5a07749](https://github.com/RAprogramm/cargo-quality/commit/5a07749996fb2ef2bc0ce0dd76fae654c47f52c3))
- **splitter**: Improve path fixup for type positions and generics ([6e74538](https://github.com/RAprogramm/cargo-quality/commit/6e74538a5f69672019e78f0d48922529df37fcac))
- **splitter**: Add macro export detection for moved items ([e3dff47](https://github.com/RAprogramm/cargo-quality/commit/e3dff47c333513ed872a50e694d703459b539fd6))
- **splitter**: Implement proper CallGraph clustering strategy using SCCs ([c2dbd38](https://github.com/RAprogramm/cargo-quality/commit/c2dbd38bcff3aea021f1029c74efe243eff3d5ae))
- Add package metadata constants from Cargo.toml ([2ff4017](https://github.com/RAprogramm/cargo-quality/commit/2ff4017e71bd029e3419b59752c6118d9a2f091d))
- Integrate split and lines commands into CLI with pure lines threshold ([c53d4e3](https://github.com/RAprogramm/cargo-quality/commit/c53d4e37616d48e3f3cd2c36cca9479e04d72dcc))
- Add file splitter with pure code counter and test distribution ([f2633b3](https://github.com/RAprogramm/cargo-quality/commit/f2633b325bed3a8fa9344a571646dd825b07d9e1))

### CI/CD

- Replace deprecated test-results action with codecov-action report_type ([52b027c](https://github.com/RAprogramm/cargo-quality/commit/52b027c01f73326021505313d6570ff8b90b85d8))
- Use valid config_file input for yamllint action ([f77a0b1](https://github.com/RAprogramm/cargo-quality/commit/f77a0b109e5a32fb9b1647cd7a11cb89db5b80f9))

### Changed

- Centralize config defaults in constants module ([507fabd](https://github.com/RAprogramm/cargo-quality/commit/507fabd001ceae28a0a46d5d74925ed38105f946))

### Documentation

- Update changelog [skip ci] ([92122f7](https://github.com/RAprogramm/cargo-quality/commit/92122f713064223d8b0bf67173cf8b043cd00e56))
- Update changelog [skip ci] ([f7096f2](https://github.com/RAprogramm/cargo-quality/commit/f7096f21bc62a66b55c9d64858aaf3eab4984315))

### Fixed

- Resolve split command directory handling and empty line issues ([542cb60](https://github.com/RAprogramm/cargo-quality/commit/542cb6037a6edb988e32f1317362fb668dd673b8))
- Remove homepage field from the `Cargo.toml` ([afbb257](https://github.com/RAprogramm/cargo-quality/commit/afbb257bfe0db9eb4f8b0e50a7a6f2a5ad0b7354))
- Remove empty line in run_lines function (line 922) ([8e22401](https://github.com/RAprogramm/cargo-quality/commit/8e224010350b148c1389284f87ed14598d9adc59))
- Remove empty line in run_lines function (line 922) ([3dc5c6a](https://github.com/RAprogramm/cargo-quality/commit/3dc5c6a688104088e21c52506607ba386c304fab))
- Resolve all code quality issues and clippy warnings ([88f9e2c](https://github.com/RAprogramm/cargo-quality/commit/88f9e2cdf86514e697a2078ed1ca9cac1288bee4))

### Miscellaneous

- Bump version to 0.7.0 ([37035c0](https://github.com/RAprogramm/cargo-quality/commit/37035c0a3ad96709ed20fc500378a9b0b877d9b4))
- Fixed by itself ([be5f2bb](https://github.com/RAprogramm/cargo-quality/commit/be5f2bbe1dda15b35e03746db8f420845640e7eb))
- Up deps ([7aee4d9](https://github.com/RAprogramm/cargo-quality/commit/7aee4d9ee79f543c3b6ef54fdd3be4c6a08dcc36))
- Add release automation script ([4b715fa](https://github.com/RAprogramm/cargo-quality/commit/4b715fab9ff54981d1939d5bbdd21088952904d8))
- Up deps ([e165ebd](https://github.com/RAprogramm/cargo-quality/commit/e165ebdaf52caa5aa3037146744f3881c068c961))
- Update dependencies and fix rust-version ([2314716](https://github.com/RAprogramm/cargo-quality/commit/23147169732a8114555cef128712d8ce8261a59f))
- Ignore .opencode directory ([6c96b23](https://github.com/RAprogramm/cargo-quality/commit/6c96b234821ee128412aa4fee1b20fad6781fa7a))
- Up deps ([bd3074d](https://github.com/RAprogramm/cargo-quality/commit/bd3074dcfb6273ced3568e3f5cbb777d61f1bb00))

### Testing

- Use manifest dir instead of hardcoded path in find_manifest_dir test ([037a429](https://github.com/RAprogramm/cargo-quality/commit/037a42988d4de38d0cff4d7ec16536dbae1d578f))
- **splitter**: Add comprehensive tests for edge cases ([e2fc1e4](https://github.com/RAprogramm/cargo-quality/commit/e2fc1e42465cf160fae2d7df8197049736ac8a8d))

### Deps

- Bump the rust-dependencies group with 2 updates ([#123](https://github.com/RAprogramm/cargo-quality/issues/123)) ([fd9e14d](https://github.com/RAprogramm/cargo-quality/commit/fd9e14d97689f0a7b9a1fc9dbfdd45ee1820ef89))
- Bump the rust-dependencies group with 2 updates ([#122](https://github.com/RAprogramm/cargo-quality/issues/122)) ([f428214](https://github.com/RAprogramm/cargo-quality/commit/f428214067b820f545ab7d5a95183ad3d07f1378))
- Bump syn from 3.0.9 to 3.0.10 in the rust-dependencies group ([#121](https://github.com/RAprogramm/cargo-quality/issues/121)) ([fad7b97](https://github.com/RAprogramm/cargo-quality/commit/fad7b973ccbbadfe8b4b44c130e1d7c957fc4032))
- Bump the rust-dependencies group with 2 updates ([#120](https://github.com/RAprogramm/cargo-quality/issues/120)) ([b916dcf](https://github.com/RAprogramm/cargo-quality/commit/b916dcf8efa41e0d4e706bdd452bcb14a8b4bf59))
- Bump the rust-dependencies group across 1 directory with 4 updates ([#119](https://github.com/RAprogramm/cargo-quality/issues/119)) ([41a3661](https://github.com/RAprogramm/cargo-quality/commit/41a36612d70de7c0071db8a079065dffe767937d))
- Bump the rust-dependencies group with 2 updates ([#117](https://github.com/RAprogramm/cargo-quality/issues/117)) ([4e00695](https://github.com/RAprogramm/cargo-quality/commit/4e00695f794f67277625ba1222e221d6d29ebc47))
- Bump masterror in the rust-dependencies group ([#116](https://github.com/RAprogramm/cargo-quality/issues/116)) ([098156c](https://github.com/RAprogramm/cargo-quality/commit/098156c38680354cd3debbc105bb598f6e201cb7))
- Bump owo-colors from 4.3.0 to 4.4.0 in the rust-dependencies group ([#115](https://github.com/RAprogramm/cargo-quality/issues/115)) ([911c203](https://github.com/RAprogramm/cargo-quality/commit/911c203cc2ca0108901c8755a95f1b2984e5a508))

## [0.6.0] - 2026-08-25

### CI/CD

- Bump the github-actions group across 1 directory with 3 updates ([#61](https://github.com/RAprogramm/cargo-quality/issues/61)) ([1c5543c](https://github.com/RAprogramm/cargo-quality/commit/1c5543c666ca1170fd7ad6c92ed9f51c6e1fbf91))

### Documentation

- Update changelog [skip ci] ([d54a346](https://github.com/RAprogramm/cargo-quality/commit/d54a3462edbc175f66715f7a6db89ce9d0a9c230))

## [0.5.0] - 2026-08-25

### Documentation

- Update changelog [skip ci] ([20cc7b4](https://github.com/RAprogramm/cargo-quality/commit/20cc7b4a8255cafa7731f755eb6598b49e11647f))

## [0.4.1] - 2026-07-13

### Documentation

- Update changelog [skip ci] ([80c7e4d](https://github.com/RAprogramm/cargo-quality/commit/80c7e4ddde3e9fdb4e38af65f4d92140e47bdd7e))

### Deps

- Bump ignore from 0.4.27 to 0.4.28 in the rust-dependencies group ([#99](https://github.com/RAprogramm/cargo-quality/issues/99)) ([16a07ef](https://github.com/RAprogramm/cargo-quality/commit/16a07efbb43d87b92722050e7c349d923fe75027))

## [0.4.0] - 2026-07-11

### Documentation

- Update changelog [skip ci] ([ac3044e](https://github.com/RAprogramm/cargo-quality/commit/ac3044e9b453816748c2cc89fe42aa6ada07e31d))
- Update changelog [skip ci] ([fec8f07](https://github.com/RAprogramm/cargo-quality/commit/fec8f070b5ec8d172ceba408395939860f52b7f9))
- Update changelog [skip ci] ([fcca9b2](https://github.com/RAprogramm/cargo-quality/commit/fcca9b23b3c3c97f685917d4cef1463e3ea0734b))
- Update changelog [skip ci] ([1e8d65e](https://github.com/RAprogramm/cargo-quality/commit/1e8d65ef0ab2f67ac2e3934bec2046160f56f761))
- Update changelog [skip ci] ([b073009](https://github.com/RAprogramm/cargo-quality/commit/b0730091a45d31272060fef96a65bc8196a693f5))
- Update changelog [skip ci] ([bd17245](https://github.com/RAprogramm/cargo-quality/commit/bd172458af491c31acd1f1e415fa780e0aa42ec8))
- Update changelog [skip ci] ([c30eff5](https://github.com/RAprogramm/cargo-quality/commit/c30eff5324ce74f3e2dd8d09ad58e3725a37172b))
- Update changelog [skip ci] ([7abfe7c](https://github.com/RAprogramm/cargo-quality/commit/7abfe7c4b6f4e83a5a046739edcfda9e0cb5ef3f))

## [0.3.0] - 2026-07-10

### CI/CD

- Bump the github-actions group across 1 directory with 2 updates ([#52](https://github.com/RAprogramm/cargo-quality/issues/52)) ([8b0c350](https://github.com/RAprogramm/cargo-quality/commit/8b0c350b3a56a7b012fd14ff492128ad8d939780))
- Bump the github-actions group across 1 directory with 4 updates ([#50](https://github.com/RAprogramm/cargo-quality/issues/50)) ([5f25817](https://github.com/RAprogramm/cargo-quality/commit/5f25817306496e1cf47f033bac3f47703de76f31))

### Documentation

- Update changelog [skip ci] ([42c1d42](https://github.com/RAprogramm/cargo-quality/commit/42c1d42fa3aedad1eda93a9fd82bb94ed1c80ac0))
- Update changelog [skip ci] ([a6265cd](https://github.com/RAprogramm/cargo-quality/commit/a6265cde1476d47c361ff129e3c743c59b5e25c4))
- Update changelog [skip ci] ([d0351e4](https://github.com/RAprogramm/cargo-quality/commit/d0351e426be93465682ed4323cd1f7ba076128d9))
- Update changelog [skip ci] ([4a82974](https://github.com/RAprogramm/cargo-quality/commit/4a829749ff9c6a42af4e3b044c6abab7978176d7))
- Update changelog [skip ci] ([d939ec0](https://github.com/RAprogramm/cargo-quality/commit/d939ec074a8776a60f965c410a17bcecd3da1df7))
- Update changelog [skip ci] ([c0c6f9a](https://github.com/RAprogramm/cargo-quality/commit/c0c6f9ad652a337383fa214b8de4f141220a563c))
- Update changelog [skip ci] ([4db64eb](https://github.com/RAprogramm/cargo-quality/commit/4db64ebe5248603908c13073b00f7d4cd7a0f5db))
- Update changelog [skip ci] ([0e4febe](https://github.com/RAprogramm/cargo-quality/commit/0e4febe3a09353b0176658dfc2046c16fc632131))
- Update changelog [skip ci] ([4303b29](https://github.com/RAprogramm/cargo-quality/commit/4303b2905ba7bdd9dc46bd00ac5838345faced10))

### Deps

- Bump the rust-dependencies group with 3 updates ([#62](https://github.com/RAprogramm/cargo-quality/issues/62)) ([66e7200](https://github.com/RAprogramm/cargo-quality/commit/66e7200f932ffdda9e1ba73d530188403182801d))
- Bump the rust-dependencies group with 2 updates ([#59](https://github.com/RAprogramm/cargo-quality/issues/59)) ([388c079](https://github.com/RAprogramm/cargo-quality/commit/388c079e5223868c9821cdd4b68f77903da5e968))
- Bump ignore from 0.4.25 to 0.4.26 in the rust-dependencies group ([#57](https://github.com/RAprogramm/cargo-quality/issues/57)) ([aa37009](https://github.com/RAprogramm/cargo-quality/commit/aa37009af47bfa4e529d70ebcaab578e3d4d1a4c))
- Bump clap_complete in the rust-dependencies group ([#56](https://github.com/RAprogramm/cargo-quality/issues/56)) ([3c23728](https://github.com/RAprogramm/cargo-quality/commit/3c23728176e3945401fae8e9415d16ab2b6575cf))
- Bump clap_complete in the rust-dependencies group ([#55](https://github.com/RAprogramm/cargo-quality/issues/55)) ([e05db7f](https://github.com/RAprogramm/cargo-quality/commit/e05db7ff465fdb507111e6d52e59963491745574))
- Bump clap_complete in the rust-dependencies group ([#54](https://github.com/RAprogramm/cargo-quality/issues/54)) ([cea4535](https://github.com/RAprogramm/cargo-quality/commit/cea453574e01a5be5f3eeab062a5769ce1c3b0f0))
- Bump the rust-dependencies group with 2 updates ([#53](https://github.com/RAprogramm/cargo-quality/issues/53)) ([ff8f908](https://github.com/RAprogramm/cargo-quality/commit/ff8f908ba8d833615b1ea6bdae5bb2eba216c1df))
- Bump clap_complete in the rust-dependencies group ([#51](https://github.com/RAprogramm/cargo-quality/issues/51)) ([3e2112f](https://github.com/RAprogramm/cargo-quality/commit/3e2112fb5dd230b3ec0e9471a4a51a4e43e6d3f7))
- Bump terminal_size in the rust-dependencies group ([#49](https://github.com/RAprogramm/cargo-quality/issues/49)) ([bd4970b](https://github.com/RAprogramm/cargo-quality/commit/bd4970bd7179b26810a2fa6d6fe172c278681612))
- Bump the rust-dependencies group with 4 updates ([#47](https://github.com/RAprogramm/cargo-quality/issues/47)) ([8dfdabe](https://github.com/RAprogramm/cargo-quality/commit/8dfdabed16e58f501f3a1cfc3ed76de5aee04827))
- Bump quote from 1.0.44 to 1.0.45 in the rust-dependencies group ([#46](https://github.com/RAprogramm/cargo-quality/issues/46)) ([b723c9c](https://github.com/RAprogramm/cargo-quality/commit/b723c9c6d96e23af36c3cd2b876fb52dc7f4001b))
- Bump tempfile from 3.25.0 to 3.26.0 in the rust-dependencies group ([#44](https://github.com/RAprogramm/cargo-quality/issues/44)) ([b9bdc11](https://github.com/RAprogramm/cargo-quality/commit/b9bdc11e6c1040248720d8d513352ef94d05a3d8))
- Bump the rust-dependencies group with 3 updates ([#43](https://github.com/RAprogramm/cargo-quality/issues/43)) ([2e18ba6](https://github.com/RAprogramm/cargo-quality/commit/2e18ba6e777c2f4e096e8521a8558d06ba7d1841))
- Bump the rust-dependencies group with 4 updates ([#42](https://github.com/RAprogramm/cargo-quality/issues/42)) ([b673acf](https://github.com/RAprogramm/cargo-quality/commit/b673acf5648e5ecc59b3fefb95b4186d2a15bb47))
- Bump the rust-dependencies group with 2 updates ([#41](https://github.com/RAprogramm/cargo-quality/issues/41)) ([2169daf](https://github.com/RAprogramm/cargo-quality/commit/2169daf3a08aa956bee4ace86e61dd33d7422536))
- Bump clap from 4.5.54 to 4.5.56 in the rust-dependencies group ([#40](https://github.com/RAprogramm/cargo-quality/issues/40)) ([dfe594d](https://github.com/RAprogramm/cargo-quality/commit/dfe594d8f5ce812163ba457f788e49245598b7f0))

## [0.2.0] - 2026-01-29

### Added

- Add mod-rs subcommand for direct module style conversion ([1db63a5](https://github.com/RAprogramm/cargo-quality/commit/1db63a5991e5adc49cc61e766fb706daf3dcd3e2))
- Add mod_rs analyzer for detecting legacy module style ([083cf10](https://github.com/RAprogramm/cargo-quality/commit/083cf100ec9ddcce78f411f447672ec68a8801cf))

### CI/CD

- Add nightly toolchain to test job for format_code test ([ad47a85](https://github.com/RAprogramm/cargo-quality/commit/ad47a858906e167069da87fa12c5d8e031072626))
- Bump the github-actions group with 3 updates ([#34](https://github.com/RAprogramm/cargo-quality/issues/34)) ([e5aba1e](https://github.com/RAprogramm/cargo-quality/commit/e5aba1ed9454192be726137bb0d563887db85a9a))

### Documentation

- Update changelog [skip ci] ([bf0468f](https://github.com/RAprogramm/cargo-quality/commit/bf0468fc93207c49dab6a1de7c18316a08772085))
- Update changelog [skip ci] ([ac92b55](https://github.com/RAprogramm/cargo-quality/commit/ac92b55ec169b519b3d43bc08c77a29ac3f226c8))
- Update changelog [skip ci] ([de61af1](https://github.com/RAprogramm/cargo-quality/commit/de61af10616829cfcfdd594835319128c97ca949))

### Fixed

- Resolve clippy unnecessary_unwrap warnings ([bc2efd2](https://github.com/RAprogramm/cargo-quality/commit/bc2efd22ba6c737800a310892c3168d92e768c96))
- Simplify CLI structure for proper cargo subcommand integration ([677130f](https://github.com/RAprogramm/cargo-quality/commit/677130f3492b4843d3b0e702087ee80f3ad61fe4))

### Testing

- Ignore format_code_execution test that hangs in CI ([b724dff](https://github.com/RAprogramm/cargo-quality/commit/b724dff76447a3c80f47ac4cbb660ec3909a629d))

### Deps

- Bump the rust-dependencies group with 2 updates ([#39](https://github.com/RAprogramm/cargo-quality/issues/39)) ([127c58c](https://github.com/RAprogramm/cargo-quality/commit/127c58c14de82e6d84583d89c379cd5ac24251c2))
- Bump the rust-dependencies group with 4 updates ([#38](https://github.com/RAprogramm/cargo-quality/issues/38)) ([4c1b5ca](https://github.com/RAprogramm/cargo-quality/commit/4c1b5ca8ec48339a7e632bee338e8a3b6344b986))
- Bump the rust-dependencies group with 3 updates ([#37](https://github.com/RAprogramm/cargo-quality/issues/37)) ([74c3202](https://github.com/RAprogramm/cargo-quality/commit/74c32025c396710211b8490f9966f2a919509e94))
- Bump the rust-dependencies group with 2 updates ([#36](https://github.com/RAprogramm/cargo-quality/issues/36)) ([ba71e59](https://github.com/RAprogramm/cargo-quality/commit/ba71e594c6ee71666220df1fbe9e8cc2be6aecc1))
- Bump the rust-dependencies group with 2 updates ([#35](https://github.com/RAprogramm/cargo-quality/issues/35)) ([54a983a](https://github.com/RAprogramm/cargo-quality/commit/54a983a32651ae5e48af4eeca104b207ff225843))
- Bump criterion from 0.8.0 to 0.8.1 in the rust-dependencies group ([#33](https://github.com/RAprogramm/cargo-quality/issues/33)) ([09b803c](https://github.com/RAprogramm/cargo-quality/commit/09b803cab090add730f7742d5eec3bb8949ac250))
- Bump criterion from 0.7.0 to 0.8.0 in the rust-dependencies group ([#32](https://github.com/RAprogramm/cargo-quality/issues/32)) ([be3b7ff](https://github.com/RAprogramm/cargo-quality/commit/be3b7ffff765ebefa4db8af5b60acd03756082c4))

## [0.1.5] - 2025-11-28

### Documentation

- Regenerate changelog with SPDX header [skip ci] ([1a9ef06](https://github.com/RAprogramm/cargo-quality/commit/1a9ef06154672d2eceab9696670c738d6f624b0a))
- Update changelog [skip ci] ([90c28e5](https://github.com/RAprogramm/cargo-quality/commit/90c28e5278b3b6bb92141581e2c03fa7cea583c6))
- Update changelog [skip ci] ([db91869](https://github.com/RAprogramm/cargo-quality/commit/db9186981b44aff8f9ec953a21666f67d5f9b671))

### Fixed

- Add SPDX header to generated CHANGELOG ([33d3c14](https://github.com/RAprogramm/cargo-quality/commit/33d3c145bb7436543a4fdf8cfd5b847d2334b7c4))
- Allow dirty publish for CI artifacts ([f4fbfb0](https://github.com/RAprogramm/cargo-quality/commit/f4fbfb05edd686fd340422da9b836de61a67328f))

### Miscellaneous

- Release 0.1.5 ([8494a78](https://github.com/RAprogramm/cargo-quality/commit/8494a78ec09a24a4e3dd7c7ae1fcc260f32e280c))
- Bump version to 0.1.3 ([c7a1dcf](https://github.com/RAprogramm/cargo-quality/commit/c7a1dcf739ce7c218e264f723adbfdbb0ee0b86d))

## [0.1.2] - 2025-11-28

### Documentation

- Update changelog [skip ci] ([797682b](https://github.com/RAprogramm/cargo-quality/commit/797682b2f592092fb571e8bab8e2fee6d04aa85a))
- Update changelog [skip ci] ([30355aa](https://github.com/RAprogramm/cargo-quality/commit/30355aa22f2402014d558b18d4b1cd1091b5a871))

### Fixed

- Add REUSE header to CHANGELOG.md ([d90f923](https://github.com/RAprogramm/cargo-quality/commit/d90f923e2211243c93452a0f92758f7534b06a41))

### Miscellaneous

- Bump version to 0.1.2 ([396bc28](https://github.com/RAprogramm/cargo-quality/commit/396bc28d7d38b3c8aa06e4c016b721aef4983cac))

## [0.1.1] - 2025-11-28

### Added

- Improve PR comment with progress bars and links ([8a661d3](https://github.com/RAprogramm/cargo-quality/commit/8a661d3b5a9f328fa8a58ebf236b21c60392be55))

### CI/CD

- Refactor release pipeline with staged jobs ([30382e6](https://github.com/RAprogramm/cargo-quality/commit/30382e6c8ade8bc9dd380f4dc251d120183e540b))

### Changed

- Professional PR comment UI with GitHub alerts and collapsible sections ([7a756bd](https://github.com/RAprogramm/cargo-quality/commit/7a756bdcff98dea9ae64fceb3972fe6ab0e594dd))

### Documentation

- Update README with GitHub Action details and PR comment preview ([d9f331e](https://github.com/RAprogramm/cargo-quality/commit/d9f331e73974ead60bcacc3577b3b4ca6f096f2b))

### Miscellaneous

- Bump version to 0.1.1 ([92591f0](https://github.com/RAprogramm/cargo-quality/commit/92591f0662543c9add677a97de6a31209b7ab10f))

## [0.1.0] - 2025-11-25

### CI/CD

- Publish releases without draft ([a5389f8](https://github.com/RAprogramm/cargo-quality/commit/a5389f893fbe922d8956f7f834597c36cbaa470d))
- Fix changelog job dependencies ([5830f4f](https://github.com/RAprogramm/cargo-quality/commit/5830f4f594b630e1e1a9ac80c01da65c49bc6c6b))
- Auto-update major version tag on release ([de22c47](https://github.com/RAprogramm/cargo-quality/commit/de22c4723fe3d69454dbd50d24d18298e8db7159))
- Restrict build job to tag releases only ([8ef7c8a](https://github.com/RAprogramm/cargo-quality/commit/8ef7c8acb47b7c6afaa3590ff4a36ca96571557b))
- Bump the github-actions group with 4 updates ([34bd9ba](https://github.com/RAprogramm/cargo-quality/commit/34bd9baefdbd5e95a235c4e3cc59ea4f238899f8))

### Changed

- Modular architecture for responsive diff display ([1505540](https://github.com/RAprogramm/cargo-quality/commit/150554095914c28bec382d90aef2ba078cd5f910))

### Miscellaneous

- Update criterion to v0.7.0 ([33a91d2](https://github.com/RAprogramm/cargo-quality/commit/33a91d22f7b29dafd2fbed76cb300c22e8d7aebd))

### Deps

- Bump the rust-dependencies group with 7 updates ([#26](https://github.com/RAprogramm/cargo-quality/issues/26)) ([0523797](https://github.com/RAprogramm/cargo-quality/commit/0523797e9ae1100d2eaa2ea42734ed7861cce35b))

[Unreleased]: https://github.com/RAprogramm/cargo-quality/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/RAprogramm/cargo-quality/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/RAprogramm/cargo-quality/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/RAprogramm/cargo-quality/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/RAprogramm/cargo-quality/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/RAprogramm/cargo-quality/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/RAprogramm/cargo-quality/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/RAprogramm/cargo-quality/compare/v0.1.5...v0.2.0
[0.1.5]: https://github.com/RAprogramm/cargo-quality/compare/v0.1.2...v0.1.5
[0.1.2]: https://github.com/RAprogramm/cargo-quality/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/RAprogramm/cargo-quality/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/RAprogramm/cargo-quality/releases/tag/v0.1.0

