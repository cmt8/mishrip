# D-1124 — Temporary haste for an entire group of token copies

CR 107.3, 514.2, 603.7c, 608.2b, 611.2c and 707.2.
See [D-782](d782-copy-grant.md) and [D-737](d737-copy-group.md).

* X controls how many copies are made. One legal target is needed
  even at X = 0. A lost target prevents the entire spell from resolving.
* A separate temporary haste grant applies to all copies actually
  created, including extras from replacements. A later copy does
  not copy this grant.
* The next-end-step sacrifice tracks this same group independently.
  A spell resolving during an end step can lose its haste grant in
  cleanup before that sacrifice is due.
* When a copy spell omits PumpDuration, extend the existing D-782
  duration check only to a separate plural instruction explicitly
  specifying the keyword and its duration.

Tests in `forge_copy_grants` cover X, a fixed plural count, doubling,
cleanup, an unrelated copy, an illegal target and an inconsistent grant.
