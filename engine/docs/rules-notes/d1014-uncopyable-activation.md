# D-1014 — An activated ability can prevent copies of itself

See [copying stack objects](707-copies.md) and
[paying to copy an activation](d599-copy-activation.md).

* CR 101.2, 115.1, 608.2b, 609.3. A prohibition on copying
  does not prevent targeting the ability. A resolving instruction
  to copy that ability makes no copies. There are no new choices
  of targets or copy events. The original stays on the stack.
* CR 113.7a, 608.2h. The prohibition belongs to one ability on
  the stack. Use its definition even if its source has left or
  the copying instruction is using last known information.
  Other abilities from the same source can still be copied.
* CR 707.10, 707.10c. An instruction that copies a different
  ability X times creates ordinary copies of that ability, with
  its decisions, including its own X. The controller gets a
  separate choice of new targets for each copy when allowed.
