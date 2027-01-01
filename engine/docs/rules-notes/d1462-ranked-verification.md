# D-1462. Verify eligible cards by rank

Use the cached Commander legality and EDHREC rank for this snapshot.
A rank cutoff includes tied cards and does not fill gaps. Require a
nonempty set and the printed data check. Resolve split names before
the front of a two-sided card, and map interchangeable printings
(CR 201.3) to the same game definition. Keep blocked and unscripted
entries in the failure list.

Use an empty base catalog to ensure built-in definitions cannot hide
a missing import. Check each deck name and its script against the same
definition in the combined catalog, including its token dependencies.
Compilation and catalog lookup alone do not test gameplay.
