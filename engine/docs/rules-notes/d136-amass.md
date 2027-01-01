# Amass (D-136)

[Comprehensive Rules effective November 6, 2026, rule 701.47](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)

> 701.47a […] Choose an Army creature you control. […]

- **701.47a**. Check for an Army creature controlled by the player amassing.
  If there is none, that player creates a black 0/0 creature token with the
  specified subtype and Army. Then choose from among the Army creatures they
  now control. Put the stated number of +1/+1 counters on the chosen creature.
  If it lacks the specified subtype, add that subtype without removing any
  existing types.
- **701.47b–d**. Completing the process counts as amassing even if a part
  proved impossible. A later reference to the amassed Army identifies the
  chosen creature, including when it got no counters. Older untyped printed
  instructions now use the Zombie subtype.
- [111.2–3 and replacement effects](614-doublers-603.2d-additional-triggers.md),
  [614.6](614-616-replacement-prevention.md) and [122.1a](122-counters.md).
  Process token and counter replacements separately. If two tokens were
  created, let the player choose between them. If a replacement left no Army
  creature, skip the remaining impossible actions.
- [608.2c–d, 608.2h](608-resolution.md) and [115.10a](d114-attach.md).
  Make this choice during resolution. It doesn't target. No state-based
  actions can remove a 0/0 token between creation and the counter instruction
  ([704.4, 704.5f](704-sba.md)).
- [611.2a,c](611.2-lasting-effects-615-prevention.md), [613.1d](613-layers.md)
  and [702.73a](d119-type-setting.md). Use current creature types, including
  changeling. A type added by amassing lasts indefinitely on that object.

Forge's `RememberAmass$ True` records only the chosen Army for later
instructions in the same resolution, including when none was created.
Follow the [same-chain memory rules](608.2c-400.7j-those-cards.md) for removal.

See [Forge's Amass parameters](../forge/effects.md) and invented games
in `crates/harness/tests/forge_amass.rs`.
