# D-2632. Copy a permanent spell without the legendary supertype once each turn

See [CR 111.13, 603.2h, 603.5, 608.2h, 707.9b, 707.10, 707.10f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[optional spell copies](d2285-haste-on-spell-copies.md) and
[the card entry](https://mtg.wtf/card/msc/626/Iron-Man-Bleeding-Edge).

- Each qualifying cast by the controller can trigger until that
  player takes the optional action. Declining leaves it available.
  Taking it also prevents pending instances from copying again
  that turn.
- Use the triggering spell's choices and last known values if it
  left the stack. The copy goes on the stack without being cast.
  Players can respond before it resolves.
- Removing the legendary supertype is a copiable change. A permanent
  spell copy becomes a token on resolution and skips token creation
  events. The original retains all its supertypes.
