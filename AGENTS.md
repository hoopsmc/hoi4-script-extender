# HOI4 Script Extender
This optional Windows extension gives Hearts of Iron IV mod authors new triggers, map effects, scenes and interface controls.
Start at `docs/ABILITIES.md` and `docs/INTERFACE.md`. Check `docs/CHANGELOG.md` for shipped work and open issues and pull requests for plans.
Use the demo mod, examples and validation scripts to exercise the interface.

## Build and test
- Use Windows x64, Rust, Visual Studio build tools and Python 3. Work from the repository root.
- Set CARGO_PROFILE_RELEASE_PANIC to unwind, then build examples with `cargo build --release --locked --examples --features scene,lua`.
- Run `cargo build --release --locked --features scene,lua`. Point HSE_TEST_PROFILE at the absolute target/release folder for the next command.
- Run `cargo test --release --locked --features scene,lua --target-dir target/tests`, restore the previous variable and run `python scripts/abilities.py --check`.
- Run `cargo test --release --locked` as in `CONTRIBUTING.md`. Game-dependent checks can skip when game files are absent.
- Run `cargo test --release --locked --manifest-path setup/Cargo.toml` and `cargo build --release --locked --manifest-path setup/Cargo.toml`.

## Run
- Close the game first. Never overwrite another tool's winmm.dll.
- Put the built winmm.dll beside the game executable and start the supported game with the demo enabled.
- Read hse.log under the local application data folder for hoi4-script-extender. Check the reported build and ON or the OFF reason.
- Unknown builds must stay off. Test the fallback with the DLL removed as well.

## Package
- Run `python scripts/package.py` after the release build. Inspect the dist artifacts from `.github/workflows/build.yml`.
- CI uploads build artifacts. A successful build alone does not publish a release or establish game compatibility.
- A v tag or manual dispatch starts the build. Verify the archive contents against the source version before distributing it.
