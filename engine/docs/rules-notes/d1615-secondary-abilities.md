# D-1615 Compile additional static and granted trigger descriptions

See [CR 603.1b and 603.2c](d112-zone-change-triggers.md), [CR 613](613-layers.md),
[secondary statics](d907-secondary-statics.md) and
[Forge presentation fields](../forge/script-format.md).

- Forge suppresses repeated text with `Secondary$ True`. A hidden
  continuous effect still has its own duration, recipient, condition
  and layer. Apply simultaneous increases cumulatively and test
  complementary restrictions separately.
- For two granted event conditions, compile each in its own context.
  Accept one shared instruction with equal bodies and no optional
  differences, activation limits or intervening conditions. A single
  occurrence triggers the ability once. Separate occurrences, even
  while a spell is resolving, each produce their own trigger.
- CR 113.7a, 603.3a and 121.2. The recipient of the grant is the
  source. Check its controller’s casts and individual draws. If the
  grant ends, an ability already on the stack can still resolve.

Tests in `crates/harness/tests/forge_secondary_abilities.rs`.
