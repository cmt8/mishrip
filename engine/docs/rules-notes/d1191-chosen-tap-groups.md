# D-1191 Tap or untap a chosen group

See CR 115.1a, 122.1d, 205.2, 601.2c, 608.2b–d and 701.26 and [D-1128](d1128-tap-controlled.md).

- Select the target player when casting. Recheck legality at resolution. With no legal targets the spell makes neither choice.
- On resolution the spell's controller chooses a listed type, then chooses whether to tap all matching untapped permanents or untap all matching tapped permanents. Both instructions remain available when a group is empty.
- No individual permanent is targeted. Use each permanent's current types, controller and tapped state. Every eligible member changes together in the chosen direction, subject to normal restrictions and replacements such as stun.
- Forge's `ValidMessage` supplies only the chooser's prompt. Bind the permanent filter to the selected card type and use that same type for the generated options.
