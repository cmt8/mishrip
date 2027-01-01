# D-1175 Continuous effects on an Equipment’s own creature

CR 301.5a–f, 611.3, 613.1f, 613.4c, 702.6 and 704.5n (2026-11-06). A static effect on the equipped creature follows the current attachment. Equipping another creature moves the benefit immediately. Control of the Equipment and of its host are independent. If the host leaves, the Equipment remains and can equip another legal creature.

Forge’s `Affected$ Creature.EquippedBy` names the source Equipment’s host. Accept it only for a battlefield static effect on an Equipment. Keep unresolved additional predicates, alternative selectors, and unrelated sources blocked. See `forge_equipment_host`.
