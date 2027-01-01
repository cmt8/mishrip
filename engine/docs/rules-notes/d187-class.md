# Class levels (D-187)

- [CR 717 (November 6, 2026)](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
  Each bar pairs a sorcery-speed activation with a continuous grant.
  Check the preceding level at activation. Set the new level on
  resolution, even if the original controller no longer controls
  the source. Grant each section from its threshold upward, keeping
  the abilities above the first bar at every level.
- [CR 603.2e, 603.10](603-triggered-abilities.md). Trigger from the new
  battlefield state, including the section just gained. A copy of
  the activation can set the level first. Setting that same level
  again has no event for a “becomes” trigger.
- [CR 707.2](707-copies.md) and 717.2b, d. Levels belong to
  permanents. They survive type and ability changes, are independent
  of counters and do not copy. Start at one for a new permanent.
- [CR 702.21a](d089-ward-dig-until.md). A level may grant a static
  ability which gives other permanents ward. Watch each recipient
  becoming a target of an opponent's spell or ability. The same
  trigger and payment apply to ward granted until end of turn.
- [CR 604.3a, 613.4a–c](613-layers.md). When an animation gives a
  land a static ability setting its power and toughness by counting
  permanents, that text is a layer 7b effect. Recompute the count as
  the battlefield changes. Apply later base settings in timestamp
  order and add bonuses after them.
- [Forge format](../forge/triggers-statics-replacements-keywords.md).
  `Class:2` and `Class:3` supply costs and references to granted
  abilities. `ClassLevelGained` with an explicit level and source
  represents the change to that level.

Invented games in `crates/harness/tests/forge_class.rs`.
