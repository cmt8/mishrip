# D-168 — One move instruction with two occurrences of “target”

Rules effective 2026-11-06. See the extracts for
[115.3, 608.2b–c](d113-several-targets.md) and
[603.10a](603-triggered-abilities.md).

- A spell can have two separate uses of “target” within **one** return,
  destruction or exile instruction. The same permanent can fill both
  slots if it matches both restrictions. A creature land can be both
  the target creature and the target land, for example.
- Check the slots independently on resolution. Move each affected object
  once. If one target is illegal the other is still affected.
- A leaves-the-battlefield ability on one of the departing objects sees
  the other leave at the same time. Separate instructions, including
  “then”, occur in order and can give a different result.

Forge represents some of these pairs as a targeted ability followed by
a targeted subability. Use the single coordinated instruction in the
script description to distinguish those pairs from successive actions.
