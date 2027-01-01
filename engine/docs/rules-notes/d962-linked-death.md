# D-962. Replace the card linked by a death trigger

[CR 118.12, 400.7, 603.7c, 607.2a, 607.3, 608.2d, 707.2, 707.8a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See [D-961](d961-linked-discard.md).

- Check whether the nontoken creature that died is still represented
  by the same card in its graveyard. Only then can the player choose
  to exile that card. Declining or losing that object leaves all prior
  links alone.
- The return is conditional on the exile payment. Exile the new card
  first, then return each other linked card to its owner's graveyard.
  This order follows the rules text even though the script clears its
  stored card before adding the new one.
- The activation uses the link at resolution. Copy a card's copiable
  values in exile, including both faces for a double-faced token.
  Haste is granted to the token. The next end step exiles the tokens
  made by this activation and does not move the exiled original.
  The source need not survive after activation.
