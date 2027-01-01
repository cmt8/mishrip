# D-823 Gain life equal to damage dealt

See [damage](d121-damage.md),
[life loss replacements](d458-life-loss-replacement.md) and
[CR 119.7, 119.10, 120.3, 120.4, 608.2c, 615.6, 702.15](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Count damage that the preceding instruction actually dealt
  to all recipients. Resolved damage replacements and prevention
  change this number. Effects changing how much life a player
  loses, or preventing that loss entirely, do not.
- Finish dealing damage and processing its results before
  carrying out the next instruction. The life gain uses the
  normal replacement pipeline. It is independent of lifelink,
  which can also gain life as a result of this damage.
- One life-gain instruction uses the total for the batch,
  even for multiple damaged opponents. Zero gain produces
  no life-gain event.
