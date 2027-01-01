# D-847 Comparing the player dealt damage with every other player

See [triggers (CR 603.2–4)](603-triggered-abilities.md),
[resolution (CR 608.2c,h)](608-resolution.md) and
[leaving the game (CR 800.4i)](800.4-leaving-the-game.md).

* Dealing damage to a player triggers the ability. Record the
  actual recipient. Each copy and each source of combat damage
  uses its own recipient.
* A condition following an instruction checks at the time of
  that instruction. It is not an intervening condition on the
  trigger. Failure does not prevent later instructions.
* A strict comparison with each other player fails on a tie.
  Use current life totals, numbers of cards in hand, and numbers
  of lands controlled, including effects that change a
  permanent's types or controller.
* A player who has left the game is no longer one of the
  other players. If the named recipient has left, their last
  known information still answers the comparison. Retain
  public counts only, without identifying cards in hand.

Forge expresses each check as a strict comparison between a
TriggeredTarget quantity and the corresponding maximum over
PlayerCountDefinedNonTriggeredTarget.
