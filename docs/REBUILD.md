# Beat Rack source and library replacement

Beat Rack is free software under GPL version 3 or later. See LICENSE and the notices in Help → Licenses & Privacy. The project is maintained at https://github.com/liam-newberry/beat-rack. Find the matching version in About Beat Rack. Keep the matching source archive beside the installer when distributing it.

MP3 export uses LAME (https://lame.sourceforge.io) through mp3lame-encoder and mp3lame-sys. The wrappers use LGPLv3. The bundled native source contains GNU Library GPL v2-or-later notices. See docs/NOTICES.txt for the texts and native credits. You may change the libraries and rebuild the app, including for debugging modifications.

## Offline build

Use the Beat Rack source archive with the vendor directory. GitHub's automatically generated source zip does not include Cargo dependencies. You need an Apple silicon Mac, Xcode command line tools, Python 3 and a stable Rust toolchain with rust-docs. See BUILD-INFO.txt for the tested versions. Extract the archive and open Terminal in the folder containing Cargo.toml.

```sh
export CARGO_NET_OFFLINE=true
cargo build --release --locked
./scripts/make-app.sh target/release/beat-rack "target/Beat Rack.app"
```

A local build is unsigned and needs no developer signing identity; the released disk image is signed and notarized. Run cargo test --release --locked to exercise the test suite.

## Replace the encoder

To modify LAME without changing Cargo's checksummed vendor tree, copy the complete wrapper to a separate local directory. Its lame-4.0 subdirectory contains the native sources. For a fresh extracted tree run the following once.

```sh
cp -R vendor/mp3lame-sys-0.2.0 local-lame
printf '\n[patch.crates-io]\nmp3lame-sys = { path = "local-lame" }\n' >> Cargo.toml
```

Edit the sources in local-lame or replace them with compatible code, adjusting its build.rs if necessary. Run cargo build --offline --release without --locked once to update Cargo.lock for the local path. Verify the compiler output names local-lame. Run the make-app command above again. To change the Rust encoder wrapper, use the same approach with mp3lame-encoder-0.3.0 and the mp3lame-encoder patch key. Review any changed license files before redistributing a modified version.

## Maintainers

From a clean checkout, run ./scripts/check-release.sh followed by ./scripts/source-archive.sh and ./scripts/package.sh. Distribute the source archive, checksum, notices and installer together. The source archive contains the exact locked dependencies including native LAME. The Mac SDK and build tools are separate prerequisites.
