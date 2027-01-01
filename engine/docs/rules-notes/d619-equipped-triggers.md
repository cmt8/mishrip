# D-619 — Extra triggers of an equipped source and its Equipment

Comprehensive Rules effective November 6, 2026.
[CR 603.2c–d](614-doublers-603.2d-additional-triggers.md),
[CR 301.5, 603.10a, 608.2h](d140-attachment-counts.md),
[Forge static fields](../forge/triggers-statics-replacements-keywords.md).

- Check the ability's actual source and the attachment relationship
  at the trigger event. An equipped permanent is one with at least
  one Equipment attached to it, regardless of controller.
- A qualifying source or an Equipment attached to it triggers
  one additional time. Two Equipment do not triple the host's
  trigger. An Aura, a different creature or an unattached Equipment
  does not qualify. A copied or delayed ability is not an additional
  trigger of the permanent.
- For death triggers use the attachment state just before the
  simultaneous departures. Removing the Equipment after a trigger
  fired cannot take away a trigger already waiting.

Invented games in the harness test forge_equipped_triggers.rs.
