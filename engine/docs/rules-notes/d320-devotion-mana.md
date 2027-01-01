# D-320 — Choose a color and add mana equal to devotion

[CR 700.5–5a](402-305-401.5-rules-about-players.md),
[CR 106.7, 106.12a and 605](605-mana-abilities-costs-and-yields.md),
[CR 601.2f–h](601-casting-602-activating-605-mana.md).

- A nontargeted activated ability capable of producing mana, with no
  loyalty cost, is a mana ability. A color choice in the instruction
  does not put it on the stack (605.1a, 605.3b). Its choice is local to
  this one resolution. It doesn't set a linked color on the source.
- The amount is devotion to the one chosen color, evaluated as this
  mana ability resolves. Count symbols in the mana costs of permanents
  its controller controls, applying copy and control effects (700.5a).
  [Hybrid](d124-hybrid-mana.md) and [Phyrexian](d139-phyrexian-mana.md)
  symbols contribute their colors even if no mana of those colors was
  spent to cast the permanents.
- A player can still activate at zero devotion (605.2). A tap producing
  zero mana doesn't trigger extra mana (106.12a). A reflecting land
  considers only colors with positive devotion, ignoring whether the
  cost could be paid (106.7).
- For payment feasibility, each color is a separate possible yield of
  the same ability. The source can only tap once. Its activation cost
  must be paid independently before any of its production can be used.

See [invented games](../../crates/harness/tests/forge_devotion_mana.rs).
