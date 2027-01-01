# D-125 — continuous effects on one qualifying permanent

The verbatim extracts for these rules are already in the notes for the **November 6,
2026** Comprehensive Rules. See [611.3a, 613.1, 613.5–6 and 613.8a](613-layers.md),
[301.5a, 301.5f, 303.4b and 303.4m](d114-attach.md),
[110.5 and 702.26b](d108-phasing.md), [506.4 and 508.1k](306-planeswalkers.md)
and [122.1–2](d105-counter-filters.md).

## How the rules apply

- A static ability can affect just its own source, or just the permanent that source
  is attached to. The source of a granted ability is the permanent that has it. Each
  walk tests that one permanent against the current layer view. Tapping, attacking,
  leaving combat, changing a counter count or moving an attachment can all change the
  result immediately (611.3a, 613.5).
- Being equipped requires an Equipment attached to the permanent. Being enchanted
  requires an Aura. Check the attachment's subtype in the view, regardless of who
  controls it. Conversely, to find the host of a particular source, follow its
  attachment directly (301.5f, 303.4m).
- Evaluate the selector in the first applicable layer. A later effect in that same
  layer can change the set, even through the type of a third object attached to the
  permanent (613.8a). Keep the resulting set for the rest of this walk (613.6).
  The grant of a keyword and the change to power and toughness can be parts of the
  same effect.
- In [Forge's static ability grammar](../forge/triggers-statics-replacements-keywords.md),
  `AffectedDefined$` selects the object and `Affected$` narrows the result. A separate
  condition on the static ability still controls whether the effect exists. The
  [Defined forms](../forge/script-format.md) include `AttachedBy Self` for the host.
  A test of final power or toughness in this set is outside the layer walk's supported
  selectors.

Invented examples and refusals are in `crates/harness/tests/forge_qualified_statics.rs`.
