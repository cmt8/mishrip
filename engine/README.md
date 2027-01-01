# APNAP in mishrip

[APNAP](https://github.com/cmt8/apnap/tree/f5093cd96ced2e03c4752029ad9e1debb55169cd)
was imported at `f5093cd96ced2e03c4752029ad9e1debb55169cd` as a snapshot. The first
import commit preserves that tree. Subsequent commits retire the former desktop
client and connect the rules engine to mishrip. Work on this copy takes place
in this repository.

The root workspace builds the pack opener for desktop, Android and the web.
This directory is a separate Cargo workspace with its own lockfile and Rust
minimum. Run the commands below **from `engine/`** on current stable Rust.
The engine has no graphical client in this integration. The app still opens
packs and stores collections in its existing format.

## What crosses the boundary

- [`card-model`](crates/card-model) and [`engine-core`](crates/engine-core) run
  with `no_std` and `alloc`. They have no dependencies on the pack opener, disk
  cache, network, graphics or agents.
- [`mishrip-bridge`](crates/mishrip-bridge) is the host adapter. Given a
  product and a pull, `PrintingIndex` follows the Scryfall printing ID to an
  Oracle ID and a catalog key. `DeckCard::definition` resolves the key anew for
  each match. Unknown printings, conflicting mappings, extras and token
  definitions are rejected. A matching display name is insufficient.
- The host constructs a `Session` from ordered decks and a seed. It keeps each
  physical pull's image reference, product, finish and serial number against
  its stable card instance. Zone changes may assign fresh object IDs.
  A host should authenticate the seat, send only its `Session::view` and
  submit answers with `Session::respond`. A view includes that player's
  decision, the latest redacted event batch and artwork for visible face-up
  objects. The startup event masks the shuffle seed. The host must forward
  each batch before advancing.
- [`harness`](crates/harness) owns the example, CLI, replay checks and
  the existing random and heuristic test agents. The bridge does not depend
  on those agents. The example leaves the replay format unchanged. A rules
  replay alone cannot restore the cosmetic printing choices.

The bridge accepts prepared decks. Future Box Brawl work can use a separate
box per player and build a 60-card deck from each pool. Deck building, format
rules, game screens and a new AI are outside this integration.

## Working on the engine

The host calls `start` once, then passes each answer to `step`. A pending
choice and its continuation live in the game state so a match can pause
and resume. Reject illegal answers before applying any changes.

Keep action order deterministic. Use the game's seeded random stream and
stable ordering for choices. Read current characteristics through
`layers::chars` so continuous effects apply. Route replaceable events
through `Frame::Apply` before checking triggers.

- [Replay compatibility](docs/replays.md) explains what existing saves and
  hashes depend on.
- [Card support checks](docs/coverage.md) distinguish compilation, replay
  and tested interactions.
- The [Forge grammar](docs/forge/script-format.md), [effects](docs/forge/effects.md)
  and [trigger and keyword reference](docs/forge/triggers-statics-replacements-keywords.md)
  describe the pinned scripts. Check the relevant [Comprehensive Rules](https://magic.wizards.com/en/rules)
  and add a regression test when changing gameplay.

## Checks without card data

```sh
rustup target add thumbv7em-none-eabihf
cargo xtask check-deps
cargo build --locked -p engine-core -p card-model --target thumbv7em-none-eabihf
cargo build --locked -p engine-core --features test-support --target thumbv7em-none-eabihf
cargo test --locked -p mishrip-bridge
cargo test --locked -p harness --test golden --test replay_compatibility --example mishrip
```

The dependency check also scans the mishrip GUI, narrator and agents for
access to host-only state. The fixtures include wrong-seat responses, hidden
draws, face-down casting, duplicate printings and historical replays.

## Check real pulls

Preparation needs Git and network access. Set `APNAP_CACHE_DIR` to place the
cache outside the checkout, or use the default system cache. The data loader
also recognizes an `apnap-data` directory beside the executable. An explicit
`SSL_CERT_FILE` supplies a PEM bundle on networks with a managed trust store.

```sh
cargo run --locked -p harness -- fetch-forge
cargo run --locked -p harness -- fetch-cards
cargo run --locked -p harness -- fetch-bulk
cargo run --locked -p harness --example mishrip -- prepare cmr-draft
```

Forge scripts are pinned to [3d5c95bc](https://github.com/Card-Forge/forge/tree/3d5c95bcaa592f6df72538b63d5d2d890e46dbfd).
Scryfall's Oracle bulk file has one representative per rules card. The
`prepare` command also looks up the actual printing IDs of the selected
product and match samples. It stores just their ID mappings in
`scryfall/printing-ids.json`. Repeated runs skip cached IDs. A null records an
explicit miss. To refresh everything independently, select a new cache
directory and repeat preparation. Keep downloaded data out of version control.

After preparation, both commands run from the cache.

```sh
cargo run --locked -p harness --example mishrip -- match
cargo run --locked -p harness --example mishrip -- coverage cmr-draft > target/cmr-draft.csv
```

Match seed `1019` uses APNAP's 60-card Stompy and Angels lists. Three
Stompy slots receive pulls from the same seeded pack opener as the app.

| Product | Pack seed | Physical copy |
| --- | ---: | --- |
| `4ed` | 10 | Birds of Paradise, Fourth Edition |
| `6ed` | 2 | Birds of Paradise, Classic Sixth Edition |
| `fdn-collector` | 359 | Llanowar Elves, Japan Showcase fracture foil |

The example checks the private hand, public casts and resolved permanents.
It compares choices and both final hashes with a direct APNAP run and reads
the serialized replay back through the existing replay reader.

Coverage writes one CSV row per product entry, retaining alternate printings,
and prints totals on standard error. Pass a different product ID to both
`prepare` and `coverage` to check another product.

| Status | Meaning |
| --- | --- |
| `compiled` | The script compiles and its deck key resolves to the expected definition in a catalog with its tokens. Gameplay can still have bugs. |
| `blocked` | The compiler rejected the script. The reason column lists the blockers. |
| `no script` | No script was found for the Oracle record or its front face. |
| `unresolved` | A printing lacks a unique rules identity or a usable catalog entry. |
| `extra` | Token, art card or other insert excluded from decks. |

The report measures compiler coverage of the product. It does not establish
deck legality or how often a particular deck can be built from a box.
Scryfall data can change, so keep the same cache when comparing runs.

## Full verification

```sh
cargo fmt --all --check
rustfmt --edition 2024 --check crates/harness/tests/forge_*.rs
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

[GitHub Actions](../.github/workflows/checks.yml) runs the app and portable
engine checks on pull requests and pushes to `main`. A manual run also fetches the external data,
exercises the seeded match, uploads the coverage CSV and runs the full engine
suite. Project code is licensed under [GPL-3.0-or-later](LICENSE). See the
[parent notices](../README.md#credits) for third-party material.
