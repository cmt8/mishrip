# D-176. Sacrificing permanents in groups

CR effective 2026-11-06. Extracts in [triggered abilities](603-triggered-abilities.md),
[simultaneous choices](117-priority-101.4-apnap.md), [resolution](d115-for-each.md)
and [zone changes](400-hidden-information.md).

> 701.21a To sacrifice a permanent, its controller moves it from the battlefield directly to its owner’s graveyard. A player can’t sacrifice something that isn’t a permanent, or something that’s a permanent they don’t control. Sacrificing a permanent doesn’t destroy it, so regeneration or other effects that replace destruction can’t affect this action.

> 603.10a Some zone-change triggers look back in time. These are leaves-the-battlefield abilities, abilities that trigger when a player sacrifices a permanent, abilities that trigger when a card leaves a graveyard, and abilities that trigger when an object that all players can see is put into a hand or library.

> 603.2c An ability triggers only once each time its trigger event occurs. However, it can trigger repeatedly if one event contains multiple occurrences.

> 101.4. If multiple players would make choices and/or take actions at the same time, the active player (the player whose turn it is) makes any choices required, then the next player in turn order (usually the player seated to the active player’s left) makes any choices required, followed by the remaining nonactive players in turn order. Then the actions happen simultaneously. […]

> 101.4b A player knows the choices made by the previous players when making their choice, except as specified in 101.4a.

- For a sacrifice of all matching permanents, use one batch of moves.
  Each permanent satisfies the union at most once. Affected permanents
  include indestructible ones. The player sacrificing each is its
  controller immediately before the action, including layer 2 effects.
  A controller restriction can prevent a delayed “you sacrifice it”
  from sacrificing a permanent someone else controls.
- Detect sacrifices against the abilities and characteristics before
  that batch, including the source of a trigger when it too leaves.
  Match the actual sacrifice events after replacements, including an
  object exiled instead of hitting a graveyard. Destruction cannot
  trigger these abilities. See CR 603.3b for stacking them.
- For choices (608.2d, 609.3), players choose among their own matching
  permanents. If asked for more than available they sacrifice all they
  can. An optional quantity can be zero. Show prior public sacrifices as
  later players choose. Do not show cards chosen for discard. Resolve the
  simultaneous sacrifices together, then perform later instructions in
  order (608.2c). Use last known characteristics to count sacrifices
  (608.2h), and track previously moved public cards by object (400.7j).

[Forge effects](../forge/effects.md) sections 18 and 51 describe
Sacrifice and SacrificeAll. The latter has no choice. Defined names
specific permanents, ValidCards filters the battlefield, and Controller
restricts the resulting set. SacMessage in Sacrifice is prompt text.
Optional permits zero through Amount absent StrictAmount. CR 101.4
governs simultaneous choices even where Forge processes each player's
sacrifices serially.

[CR 603.12](d106-reflexive-and-lasting-triggers.md) treats a reflexive trigger created
during resolution as looking for the event earlier in that resolution.
If the only triggering object is a source the effect just sacrificed,
the public graveyard object it became (400.7e, 400.7j) is excluded by
“another target ... card in your graveyard”. Do not select a different
card by name or a new incarnation after an intervening move.
