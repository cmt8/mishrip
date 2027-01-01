# D-979. Return cards linked to a discard trigger

[CR 113.7a, 400.3, 400.7, 602.2b, 607.2a, 608.2, 701.9](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06). See [D-961](d961-linked-discard.md).

- A discard trigger finds the new card in its controller's graveyard.
  It cannot follow a later move. Only a card exiled by that trigger
  receives the link, bound to this particular source.
- An activated ability exists independently of its source after
  announcement. Sacrificing the source is compatible with returning
  the linked cards. The ability checks those cards at resolution.
- Return all remaining linked cards simultaneously to their owners'
  hands. A change of control does not change the links or ownership.
  A discard trigger that resolves later can exile another card, but
  that card missed the return.
