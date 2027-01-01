# D-977. Separate entry exile and departure return abilities

[CR 113.7a, 400.7, 603.5, 603.10a, 607.2a, 607.3, 608.2b,
610.3](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and [D-579](d579-linked-owner.md).

- Choose required targets as the entry trigger goes on the stack.
  A choice whether to exile them is made on resolution. A mass
  instruction without targets uses the current battlefield.
- A separate departure trigger looks back at the departing permanent.
  Each trigger can resolve independently or be countered. If the
  return resolves first, the entry trigger can still exile its targets.
  This is different from a single exile with an "until" duration.
- Link only cards that reach exile through this specific entry ability
  of this specific source. Copies can add to the same group even when
  the text refers to a single card. A new source after a zone change
  has its own group.
- Return together all linked cards that are still in exile, under
  their owners' control. There is no new type check. Tokens have
  already ceased to exist. Apply the normal replacement and entry
  rules, including a tapped instruction when present.
