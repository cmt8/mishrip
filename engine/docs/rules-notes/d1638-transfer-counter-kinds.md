# D-1638 Move missing kinds of counters and require a positive total

- [CR 122.5](122-counters.md), 608.2b. Use the existing [counter transfer](d316-move-counters.md) checks for a live donor and recipient, removal and placement. Neither endpoint needs counters for a target to be legal. Compare each movable kind with the destination before any part of this instruction moves.
- CR 608.2d. Choose a total across kinds without committing an intermediate move. The last allocation must send at least one counter if no earlier allocation did. No allocation is offered if nothing can move.
- CR 118.12, 614.16. A transfer can apply placement replacements while removing only the selected counters. The draw follows a completed positive transfer once, independent of the number placed.
- The Forge forms are restricted to permanent activations with a single other permanent the activator controls. The conditional draw must test the remembered transfer. Unknown comparisons, undefined endpoints and other uses of the remembered counters stay blocked.
