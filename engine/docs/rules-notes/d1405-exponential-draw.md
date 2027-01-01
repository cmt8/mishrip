# D-1405 — Drawing two to the power of X cards

CR 107.3a, 601.2b, 608.2h and 707.10 give one value of X on
the spell. The draw count is two raised to that value, including one
at X = 0. A copy retains the same X irrespective of its new targets.

CR 121.2, 121.6a–b and 704.5b require finishing each replacement even
after the library empties. Losing for a failed draw is a state-based
action after resolution. An identical failed draw sets the same flag
again. The supported effects do not trigger on failures. When one
iteration has no decision and produces only draw replacements and
empty-library failures, the identical remaining iterations can be
reported together. A successful draw, a different kind of event, or
a decision at any depth prevents that compression.
