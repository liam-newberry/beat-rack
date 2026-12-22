# Supplemental information for Beta 3 users

The original 0.1.0-beta.3 installer included a package table but omitted third-party license texts. The locked dependency versions remain the same in Beta 4. Existing users can obtain the [license texts, font notices and LAME credits](NOTICES.txt), [dependency inventory](THIRD_PARTY.md) and [GPL](../LICENSE) here.

The [original source revision](https://github.com/liam-newberry/beat-rack/tree/81db2bc3838168feb05cf699f68fd12bab62605a) includes the lockfile and build scripts for Beta 3. The native MP3 encoder is in the lame-4.0 subdirectory of [mp3lame-sys 0.2.0](https://docs.rs/crate/mp3lame-sys/0.2.0/source/). See [REBUILD.md](REBUILD.md) for library replacement instructions. To apply them in a fresh Beta 3 checkout, first run the following from its root with an internet connection.

```sh
cargo vendor --locked --versioned-dirs vendor > vendor-config.toml
printf '\n' >> .cargo/config.toml
cat vendor-config.toml >> .cargo/config.toml
```

The recorded Fischer kit was removed from new builds because its redistribution history could not be fully confirmed. Preserve an audio export if you need the earlier sound. Beta 4 plays existing references using synthesized alternatives. Other user-supplied samples and plugin content remain subject to their respective terms.
