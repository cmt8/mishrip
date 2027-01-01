# D-461 — Hand activations and self-entry

[CR 113.7a, 400.7, 602.2a, 701.20a–c, 707.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- Announcing an activation from hand reveals the card. The same
  hand object stays public until the activation leaves the stack, even
  when that takes several decisions. Each actual activation maintains
  its own reveal. A copy is not a new activation.
- When the last activation leaves, the stack may still contain a copy.
  Its ability remains public but it cannot identify a hidden source
  by its private hand ID. A source that has changed zones is a new
  object, even when it has returned to hand.
- A self-entry instruction moves only the original hand card. This
  is neither a land play nor a spell cast. Normal entry replacements
  and triggers apply. Costs, timing and the existence of the ability
  on the stack do not depend on the card still being in hand later.
