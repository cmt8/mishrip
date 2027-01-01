# D-701 — Face-down hand cards and ordering the library

See [CR 400.7, 401.4, 406.3, 701.20e](400-hidden-information.md),
[CR 608.2c](608-resolution.md) and
[Scroll Rack rulings](https://mtg.wtf/card/cmr/337/Scroll-Rack).

* On resolution the controller chooses any number of cards privately,
  including zero. Move them simultaneously to exile face down. Use
  the resulting cards in exile to determine the amount.
* Put that many cards from the top of the library into the hand.
  This is a move. It creates no draw event. A short library supplies
  only the cards available, without a loss.
* Look at the exiled cards, then put them on top of the library in
  any order. The controller chooses the order privately. No player
  learns the identity of another player's hand or exiled cards.

Forge ChangeZone and Dig remember the selected cards, then
ChangeZoneAll moves them. This script omits ExileFaceDown on the
first move. Require the explicit face-down instruction in the text.
