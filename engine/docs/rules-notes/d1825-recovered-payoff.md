# D-1825 Check which milled cards reached hand

See [CR 400.7, 608.2c–d, 608.2h, 614.6, 701.17](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-375](d375-milled-return.md).

- A single resolution first mills and then offers a choice among exactly
  those cards in the specified public destinations. An explicit maximum
  of one or an omitted maximum permits none or one. The damage-trigger
  form allows any subset when the printed text says any number and the
  same trigger amount supplies both counts.
- After selection, record actual moves to hand through the replacement
  pipeline. Test their last public characteristics. Declining, having no
  candidates and moving no cards to hand all count as zero. Never search
  the hand for matching cards.
- For the token instruction, a positive sum of two counts is satisfied by
  controlling the subtype or returning a card of that subtype. Even when
  both hold, create the token only once. A separate form grants life for
  returning the specified subtype, and another puts a counter on the
  source if no card was returned.
- Translation requires a local mill, filters tied to that mill, both flags
  replacing the remembered set and a terminal cleanup. Other amounts,
  destinations and conditions stay blocked. See `forge_recovered_payoff`
  for decline, selection, exile replacement and save/resume cases.
