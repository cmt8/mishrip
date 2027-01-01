# D-1372 — A targeted ability’s controller after a counter

[CR 101.2, 113.7a, 113.8, 608.2b–c, 608.2h, 609.3, 701.6a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).
See also [D-107](d107-counter-ability.md) and [D-278](d278-zero-modes.md).

- A spell, activated ability or triggered ability on the stack has
  a controller of its own, independent of the current controller
  or location of its source.
- If legal as resolution begins, retain that specific target.
  Once the target leaves the stack, use its last known controller
  for “its controller”. An ability needs no card object.
- If a spell or ability cannot be countered, it remains a legal
  target and the independent follow-up still occurs. If the sole
  target is illegal, neither instruction occurs.
- Choosing zero modes on a triggered ability removes the trigger.
  A destruction mode likewise uses the targeted permanent's last
  controller, even when the permanent survives destruction.
