# D-1640 Put counters on both the source and a single target

- [CR 115.1, 608.2b–c](608-resolution.md). Only the other reference is a target. Omitting an optional target permits the placement on the source. An illegal sole target prevents the whole ability from resolving. The target can still receive counters after the source leaves.
- [CR 122.6](122-counters.md), 614.16. Place all counters together. If the target is the source, the instruction puts two counters of a given kind on it at once. Apply placement replacements to that total. Resolve a preceding temporary keyword grant before the placements.
- Forge’s PumpEffect reads the keyword field and ignores CounterNum. Accept a redundant unit only when the following explicit PutCounter instruction places one of each specified kind. A source paired with a target requires a battlefield ability, a fixed unit count and one permanent slot. Reject duplicate kinds and ambiguous prior targets.
