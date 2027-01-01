# D-907 Read hidden static descriptions on station symbols and AI hints

See [CR 702.184, 722.2](d182-station.md),
[CR 613.1d, 613.1f, 613.4b, 613.6](613-layers.md), and
[Forge static abilities](../forge/triggers-statics-replacements-keywords.md).

- A station symbol grants a static ability while its threshold
  is met. That ability applies in layer six to the current set
  of matching creatures, including a pilot tapped to pay the
  station cost. Falling below the threshold ends the grant.
- Forge's `Secondary$ True` suppresses repeated descriptions.
  Evaluate the referenced static normally. If a separate line
  contains only an AI hint copied by name, it contributes
  no ability. A renamed variable with unknown meaning still
  blocks translation.
- CR 508.3, 608.2c and 608.2h. Count equipped attackers on
  resolution. Check the source's power when instructed after
  drawing. The hint does not attach Equipment or change power.
