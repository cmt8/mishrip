# D-700 — A face-down card and its token's departure

Read with [CR 400.7, 406.3, 701.20e](400-hidden-information.md),
[CR 603.7a–e](603-delayed.md) and the
[2019 rulings on Ugin, the Ineffable](https://mtg.wtf/card/war/2/Ugin-the-Ineffable).

* Exile the actual top card as the ability resolves. Only that
  ability's controller may look. This permission continues while
  the card remains in exile. Control of the source or token has
  no effect on who may look. An empty library supplies no card
  and does not prevent token creation.
* Use the tokens actually created by this resolution, including
  replacements. A single delayed ability waits for the first of
  those tokens to leave. Even if several leave at once, the
  delayed ability can trigger only once. If countered, another
  departure does not let the ability trigger again.
* The delayed ability keeps its original controller and source.
  If the face-down card is still in exile on resolution, move
  that object to its owner's hand without revealing or drawing it.

Forge DigEffect sets ExileFaceDown and TokenEffectBase records
ImprintTokens. EffectEffect keeps the links via ImprintCards.
The delayed ability and permission are separate from the token's
own characteristics.
