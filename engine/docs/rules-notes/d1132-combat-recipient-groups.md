# D-1132 Goad and limited optional actions after grouped combat damage

[CR 120, 603.2c–d, 603.3](603-triggered-abilities.md),
[the damaged player's creatures](d838-damaged-controller.md),
[CR 603.2h, 603.5](d346-once-per-turn-action.md),
[Forge damage triggers](../forge/triggers-statics-replacements-keywords.md).

- Group simultaneous combat damage from matching creatures once
  per player who received any. Preserve that player even when the
  group does not identify a single creature as its source.
- Target a creature controlled by that player. Validate control
  again when the goad would resolve.
- A single optional sequence can have multiple instances waiting.
  Declining leaves the choice available. Accepting uses the
  allowance, draws one card and then proliferates, even when
  the player chooses no objects for proliferation. Remaining
  instances resolve without offering another choice this turn.

Invented games in `tests/forge_combat_recipient_groups.rs`.
