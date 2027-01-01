# D-615 — One or more opponents each lose exactly one life

Comprehensive Rules effective November 6, 2026.
[CR 119.2–5, 120.3a](d104-life-this-turn.md),
[CR 120.4c, 614.5](d458-life-loss-replacement.md),
[CR 603.2–2c](603-triggered-abilities.md),
[Forge trigger fields](../forge/triggers-statics-replacements-keywords.md).

- A loss of life can result from an instruction, a payment or
  damage. Use the actual loss after replacements. A prevented
  loss does not count, nor does poison from infect.
- Evaluate one simultaneous event at a time. Total that event's
  losses for each opponent separately. A simultaneous gain
  does not cancel a loss. Two sources dealing one combat damage
  each to the same player cause a single loss of two life.
- Trigger once if at least one opponent lost exactly the named
  amount. Another opponent's larger or smaller loss does not
  remove a qualifying occurrence. Separate instructions, even
  in the same resolution, provide separate opportunities.
- A group supplies no single triggering player. Keep effects
  that refer to one specific player blocked.

Invented games in the harness test forge_group_life_loss.rs.
