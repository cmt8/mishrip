# D-1237 — Return a creature with lesser mana value

Comprehensive Rules effective November 6, 2026.
See [CR 202.3, 603.3d, 603.10a, 608.2b,h](d456-lower-mana-value.md),
[CR 400.7e, 701.21](d550-sacrificed-permanent.md),
[CR 603.2h, 603.5](d346-once-per-turn-action.md),
[Bloomburrow release notes](https://magic.wizards.com/en/news/feature/bloomburrow-release-notes)
and [Streets of New Capenna release notes](https://magic.wizards.com/en/news/feature/streets-new-capenna-release-notes-2022-04-20).

- For each sacrifice, retain the mana value of the creature as it
  last existed on the battlefield, even when a replacement sends it
  to exile. The target must be in the ability controller's graveyard
  and have strictly lower mana value. A card that lost its copied
  characteristics may itself qualify.
- When a death trigger requires another card, exclude the resulting
  graveyard object even if it qualifies after losing copied values.
  Use the object created by that specific death. Simultaneous deaths
  can each generate a separate trigger with a different exclusion.
- Choose a legal target as each ability goes on the stack. For a
  once-per-turn optional return, spend the choice only on acceptance,
  before the move. A declined return or an illegal target leaves
  subsequent triggers available. Pending triggers share the limit.

Invented games in `tests/forge_lesser_returns.rs`.
