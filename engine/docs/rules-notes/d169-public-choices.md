# D-169 — Choosing permanents or cards from public zones

Use the November 6, 2026 Comprehensive Rules and these extracts.

- [CR 101.4–c](117-priority-101.4-apnap.md). When players choose
  simultaneously, take the choices in APNAP order and perform the
  actions together. Each later player knows the earlier choices,
  except for hidden cards. Expose public selections during this
  decision without exposing any library or hand selections.
- [CR 400.2, 400.7](400-hidden-information.md). Graveyards and the
  battlefield are public. Check the object's current zone and identity.
  CR 400.3 puts a card into its owner's hand, even when controlled or
  chosen by someone else. Use the permanent's current controller to
  identify the battlefield objects a player controls.
- [CR 608.2d](d115-for-each.md). Players make choices as the effect
  instructs during resolution. Selection here does not target or
  search. Choose as many as possible if a mandatory count cannot be
  met (CR 609.3). CR 110.2a determines who controls entering permanents
  when the text identifies who puts them onto the battlefield.

See [Forge ChangeZone](../forge/effects.md) section 1, hidden-origin
mode. Hidden requests a choice on resolution, even for public zones.
DefinedPlayer identifies whose cards are available, by default chosen
by that player. With no DefinedPlayer, battlefield or graveyard choices
use the combined pool. ChangeType still filters those objects. Chooser
and GainControl are separate from whose zone this is.

For a separate choice from the owner's hand to shuffle cards into
their own library, follow [CR 701.24c–d](701-search-scry-surveil-library.md).
Move the chosen set and shuffle the library once. Even an empty set
still causes the specified player's library to be shuffled. There is no
selection of the order that the cards enter a shuffled library.
