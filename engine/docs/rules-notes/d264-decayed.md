# D-264 — Decayed

[Comprehensive Rules, November 6, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
122.1b, 508.3a, 508.4, 509.1b, 511.2, 603.7, 613.1f and 702.147a.
See [counters](122-counters.md), [layers](613-layers.md),
[combat](506-511-combat-keywords.md) and
[triggered abilities](603-triggered-abilities.md).

> 702.147a Decayed represents a static ability and a triggered ability. […]

- A creature with decayed cannot be declared as a blocker. Determine this
  from its current abilities. It may attack if otherwise eligible.
- Each instance of decayed triggers on declaring the creature as an
  attacker. Putting a creature onto the battlefield attacking bypasses
  that event. A keyword counter grants decayed in layer six. The relative
  timestamps of counters and effects removing abilities matter.
- When the attack trigger resolves it creates a delayed trigger for
  the next end of combat step. That trigger also goes on the stack.
  Removing decayed after the attack does not remove either trigger.
  CR 603.7c and 400.7 apply to the specific attacking permanent. A
  returned card is a new object. CR 701.21a allows a player to sacrifice
  only a permanent they control.
- The actual permanent is the source. The shared rules text carries the
  attack and delayed abilities for printed, granted and counter-based
  instances, independent of the original source of a grant.

Invented games in `crates/harness/tests/forge_decayed.rs`.
