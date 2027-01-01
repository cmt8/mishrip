# D-2514 — Separate compiler, replay and interaction evidence

See [the report and commands](../coverage.md). This changes the test harness
only. No rule, production state, random source or client interface changes.

The compiler supplies each status. The driver uses a fresh test scenario and
plays only through public decisions. CR 400.7 gives the card a new object ID
when it changes zones. Follow the physical instance through those changes and
require a matching cast or land-play event (CR 601.2i, 305.1).
A missing legal option, a cancelled attempt or a play of another copy earns
no credit. Compare the original and a JSON-reloaded copy on every response,
including all events, decisions and periodic state hashes.

A replay can consistently reproduce an incorrect interaction. Separately run
named cases against the cached card definitions and label the exact assertion.
For example, a pump changes the power seen before exile (CR 613.4c, 608.2h)
and a countered spell cannot deal its damage (see [CR 701.6a](d107-counter-ability.md)). Keep blocked cards
and untested interactions visible even when showing passes.
