# D-1246. A departure trigger returning a group exiled as a cost

[CR 105.2b, 111.3, 111.8, 118.10, 201.5, 400.7j, 602.2, 603.7b–e, 707.10
and 713.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective November 6, 2026). See also [D-700](d700-token-return.md).

- All five colors specified by a token creation effect are copiable
  characteristics. A token template can repeat that color field
  as display text without giving the token an ability.
- If a player must exile the source permanent and other permanents
  they control, exclude the source from every branch of the selection.
  A different permanent with the same name can qualify. A token can
  be paid but never returns from exile.
- The activation can find the public cards that the payment moved
  to exile, including both component cards of a melded permanent.
  Exclude the source and follow the resulting object identities,
  not names or owners. A copy of the ability uses the same payment.
- Only a resolving activation creates the token and sets up its
  delayed trigger. Each resolution watches its own tokens. A single
  resolution making multiple tokens through replacement effects
  still creates one delayed trigger, waiting for the first departure.
- The delayed ability returns the other cards still in exile tapped
  under their owners' control. Changing control of the token does
  not change this. A card that left exile and later returned is a
  different object, including after another copy returned the card.

Invented examples in `tests/forge_token_exile_cost.rs`.
