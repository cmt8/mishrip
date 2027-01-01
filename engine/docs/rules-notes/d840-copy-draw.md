# D-840 Drawing when a token copy dies

See [CR 603.7, 608.2b, 707.2 and 707.9](d737-copy-group.md),
[grants to new tokens (CR 611.2a,c and 613.1f)](d426-token-keyword-grants.md),
[sacrifice (CR 701.21a)](d118-riders.md) and
[dies triggers (CR 603.10a)](d839-blitz.md).

* Check the target again as the ability resolves. Create the copies
  first. The creatures the effect actually created gain haste and a
  dies trigger. A copy made later does not inherit either grant.
* The delayed trigger remembers that same set of tokens. Its controller
  can sacrifice only those still on the battlefield under their control.
  The new dies ability belongs to each token. Whenever it dies, its
  last controller draws a card when that ability resolves.
* Forge's RememberTokens, Animate on Remembered and immediate Cleanup
  form one local instruction chain. The duration of the grant is
  independent of the one-shot delayed sacrifice.
