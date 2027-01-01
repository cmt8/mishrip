# D-303 — Eternalize and embalm

[CR 702.128–129, effective November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [graveyard activation costs](d248-encore.md),
[copy effects and exceptions](707-copies.md), [resolution](608-resolution.md)
and [modified token batches](d224-token-instructions.md).
Tests in `crates/harness/tests/forge_eternalize.rs`.

- CR 702.128a, 702.129a, 602.2, 307.5. Activate a card in your
  graveyard only as a sorcery. Exile the card along with paying
  the listed costs. The token is created on resolution.
- CR 608.2h, 707.2, 707.9b,d. Copy the card with no mana cost
  and add Zombie to the copied creature types. Embalm sets white.
  Eternalize sets black and 4/4. These values are copiable, including
  mana value zero (CR 202.3a). Setting power and toughness excludes
  abilities that define them.
- CR 702.128b, 707.3, 707.5, 616.1c. A token created by a resolving
  embalm ability is embalmed. An as-entering copy choice that tests
  that fact checks this creation event. Copying such a token later
  copies its modified values but does not itself embalm the new token.
- CR 614.1a, 701.7b. Extra copies from a doubler have the same
  exceptions. Replacing the template or adding unrelated tokens
  leaves those other tokens' characteristics intact.

## Reviewed import

[Review procedure and CR 108.1](d250-reviewed-imports.md). One printed
enters ability uses the optional-decider field where the mandatory
Oracle trigger has no choice after targeting. CR 603.3d, 608.2b–d
require choosing an available legal target and returning a still-legal
target on resolution. Remove only that field under both pinned
fingerprints. Verify with the reviewed-import tests and an invented
graveyard retrieval trigger.
