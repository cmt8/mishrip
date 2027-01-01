# D-2123 — Pay for a token once per turn at a triggering spell’s mana value

* CR 202.3e and 608.2h use the value on the stack, including announced X.
  Use last known information if the spell is no longer there. Determine this
  price as the trigger resolves and keep that value for the counters.
* CR 118.3, 118.5 and 119.4 allow declining an affordable price and paying
  zero life even when life cannot change. A positive payment needs both
  permission to change life and enough life to pay the entire amount.
* CR 603.2h and 118.12 limit the optional action. A declined or impossible
  payment leaves the opportunity available. Choosing to pay consumes it,
  including at zero. Other queued triggers resolve without repeating the
  choice, even if token creation was prevented.
* CR 608.2c, 614.6 and 704.4 place the counters after the creation event,
  on each token actually made, before checking state-based actions.
