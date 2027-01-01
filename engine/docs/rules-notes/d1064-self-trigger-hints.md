# D-1064 Block recommendations alongside granted combat triggers

See [CR 715.2–4](715-sagas.md), [CR 509.1](508.1-509.1-declarations.md),
[CR 603.2 and 608.2](608-resolution.md), and the
[Forge AI hint inventory](../forge/script-format.md).

A chapter can grant a triggered ability to a Saga creature. A combat
damage trigger then uses the player actually dealt damage. The
ability remains on the permanent after the chapter resolves and
across turn boundaries. Losing the source before the grant resolves
cannot give the ability to another object.

The nested MustBeBlocked SVar is a recommendation for Forge’s AI.
It adds no blocking requirement under CR 509.1c. A real blocking
requirement is implemented independently by the blocking rules.
