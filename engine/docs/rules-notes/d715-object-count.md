# D-715 — Count of a single source object

Read [CR 603.4, 608.2h](608-resolution.md) and the existing treatment
of [source conditions](d138-filters.md).

* A filter limited to the source itself has at most one match.
  A requirement of exactly one such match is the same condition
  as at least one. This equivalence does not extend to a union
  with other permanents.
* Check the stated source property at trigger time and again at
  resolution. If a source left in between, use its last known
  characteristics. Counters are read from the object being tested.

Forge IsPresent with PresentCompare EQ1 counts the filtered objects,
independently of a minimum number of counters within that filter.
