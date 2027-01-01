# D-2530 · Keep validation beside the rule it checks

This is a change to code organization. No new rules or decisions.
Preserve the external validation entry point, the order of diagnostics,
and every test of printed or granted abilities. Independent checks
belong to the same module whether the source is a Forge record or
a handwritten script. The importer can reuse a guard without asking
the engine to execute anything.

Keep the borrowing structural walk introduced in D-2528 in card-db.
Before and after each extraction, compare the entire cached library
including blocked scripts, generated tokens and aliases, run the
script and gameplay tests, and check replay identifiers and hashes.
