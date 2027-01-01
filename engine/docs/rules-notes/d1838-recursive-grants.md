# D-1838 Reject grant cycles before expanding another copy

An ability can grant another ability (CR 113.1a, 113.3). The compiler
stores each granted ability as a finite definition. Recursing through the
same SVar would require a cyclic definition and remains unsupported. Check
record identity within the current grant path before lowering each granted
ability. Remove each record when its compilation returns. The existing bound
of three nested grants still applies to acyclic definitions.

Invented scripts cover self-granting and mutually granting activations
with an 8 MiB stack, cyclic and deep static grants, and independent grants
that both resolve on their respective recipients.
