# D-323 — A repeated additional mana cost

[CR 702.33c–g](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[kicker](d178-kicker.md), [CR 601.2b, 601.2f–h](601-casting-602-activating-605-mana.md),
[CR 118.9d](118.9-alternative-costs.md).

- Multikicker is a kicker cost. The caster may choose any number
  of payments, including zero. Announce the number before targets
  and pay all repetitions together with the rest of the spell. A
  discount affects the combined mana requirement once.
- In this implementation each repetition requires positive fixed
  mana. Check that each offered count is payable. A player casting
  for an alternative cost can still pay additional costs.
- CR 707.10. The number of repetitions is a casting choice. A copy
  of the spell keeps it without another payment. It is independent
  of X and the number of mana units actually spent.
- CR 400.7d and 702.33e. Its entry replacement can read the announced
  count directly from the spell. Capture that number for the
  permanent's own linked entry triggers before the spell goes away.
  It remains known if that permanent leaves in response. An unrelated
  entry has no payments. Copying the permanent doesn't copy casting
  choices (707.2).

See [invented games](../../crates/harness/tests/forge_multikicker.rs).
