# D-967. Copy every card a trigger has exiled

[CR 107.3b, 603.3b, 607.1c, 607.2a, 608.2g, 609.3, 704.5e,
707.12](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06), [D-479](d479-copy-in-exile.md),
[release notes](https://magic.wizards.com/en/news/feature/streets-new-capenna-release-notes-2022-04-20)
and [Forge trigger ordering](https://github.com/Card-Forge/forge/blob/master/forge-gui/src/main/java/forge/player/PlayerControllerHuman.java#L2335-L2352).

- The cast count includes earlier casts of either qualifying
  type this turn, even before the source entered. Players order
  multiple simultaneous triggers as usual. Forge's
  `OrderDuplicates` requests that prompt for identical triggers.
- A trigger that exiles cards and reads its own exiled cards is
  linked to itself. Make the random selection in the controller's
  graveyard on resolution. Track only the card actually exiled.
  With no eligible card, continue with any earlier links.
- Make all copies in exile first. Casting those copies is optional.
  The controller chooses the order, can stop after any cast, and
  cannot cast the original with this permission. The original
  triggering spell normally remains on the stack. Additional
  costs still apply. An otherwise undefined X in the mana cost
  is zero. Uncast copies cease to exist at the next state check.
- A later incarnation of the source has no access to old links.
  Separate permanents with the same name each track their own cards.
