# Tapping or untapping and losing keywords (D-145)

The November 6, 2026 rules excerpts already collected here cover the
following cases.

- [601.2c](601-casting-602-activating-605-mana.md) and
  [603.5](603-triggered-abilities.md). Choose targets when putting the
  spell or ability on the stack, even when the instruction is optional.
  Two instances of the word “target” can usually refer to the same object
  ([115.3](d113-several-targets.md)). Explicitly requiring another target
  makes them distinct. Judge each one's legality separately.
- [608.2b–d](608-resolution.md), [701.26a](d080-top100.md) and
  [701.26b](d075-commander-staples.md). The player decides whether to tap
  or untap when the instruction resolves. The permanent's state at that
  point determines which action is possible. An untapped permanent can be
  tapped, a tapped permanent can be untapped. Where the player may decline,
  declining has no effect on subsequent independent instructions.
  Check the legality of the targets as resolution begins. When an
  earlier instruction takes away the flying that made a creature a
  legal target, a later instruction can still damage that same creature.
  If it lost flying before resolution instead, it was already illegal.
- [611.2a,c](611.2-lasting-effects-615-prevention.md) and
  [613.1f, 613.3, 613.7](613-layers.md). Losing a keyword is a continuous
  effect in layer 6. Use the permanent's identity as the effect begins.
  A later grant of that keyword can still apply. The effect lasts until
  end of turn unless the instruction specifies another duration.
- [701.26a–b and 702.14](702-evasion-protection-keywords-701-actions.md),
  [704.4 and 704.5g](704-sba.md). Removing all landwalk abilities affects
  every supported landwalk keyword. When damage is followed by losing
  indestructible, check for lethal damage after resolution.
- [301.5f, 303.4m](d129-host.md) and the [D-140 attachment filters](d140-attachment-counts.md).
  The creature referred to by an Equipment or Aura is the actual host.
  Evaluate an activation condition when activating and read the current or
  last known host on resolution.
- [400.7](614.12a-607.2d-chosen-type-color.md). Even an indefinite effect
  doesn't carry over to a new object when a permanent leaves and returns.

See [Forge Debuff and TapOrUntap](../forge/effects.md) and the invented
games and rejection tests in `crates/harness/tests/forge_tap_or_untap.rs`.
