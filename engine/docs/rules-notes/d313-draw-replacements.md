# Draw replacements (D-313)

[Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Core Set 2021 release notes](https://magic.wizards.com/en/news/feature/core-set-2021-and-jumpstart-release-notes-2020-06-20),
[draw-step tracking](d195-draws-and-hand-counts.md) and [dredge](d262-dredge.md).
Paraphrases follow.

- CR 121.2, 121.6a–b. Draw cards one at a time, starting with the
  active player for an instruction to multiple players. Even an
  empty library produces a proposed draw. Finish a replacement,
  including its resulting draws, before the next original draw.
- CR 121.5, 504.1 and 614.6. An exception for the first card drawn
  during a player's own draw step depends on successful draws.
  An earlier upkeep draw, putting a card in hand, and a draw
  replaced by dredge do not consume the exception.
- CR 614.5 and 616.1e–f. The affected player chooses between
  available effects, including optional dredge. A mandatory effect
  rules out declining all of them. Draws resulting from doubling
  or redirection inherit the effects already applied to this draw.
  A new player drawing gets their own choice among effects now
  applicable. Two doublers yield four draws.
- CR 104.2b, 121.6a. A win replacing an empty draw ends the game
  immediately. Nobody attempted a draw from an empty library.
- CR 119.7, 119.10 and 614.1a. Test the life threshold immediately
  before gaining life. There is no gain to replace for an amount
  of zero or a player who cannot gain life.

Tests in `forge_draw_replacements.rs` cover multiplayer choices,
save and replay, and repeated checks during a single instruction.
