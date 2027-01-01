# D-557 — Restore control by ownership

See [duration](611.2-lasting-effects-615-prevention.md),
[the layer order](613-layers.md), and
[control and attachments](303-auras-613-control.md),
CR effective November 6, 2026.

* CR 611.2a, 611.2c, 613.1b, 613.7. Apply one indefinite
  control effect to the objects that qualify on resolution, including
  those already controlled by their owners. Use a single timestamp.
  A later control effect may supersede it. Do not erase earlier ones.
* CR 302.6, 303.4e. Control history changes only if the effective
  controller changes. The new controller does not acquire an Aura
  merely because it enchants the permanent.
* CR 400.7, 800.4a. No control change follows a new object. Leaving
  players lose their own objects. The controller of the resolving
  ability need not own or retain control of any affected object.

Forge ControlGainVariantEffect selects the AllValid permanents first
and for CardOwner groups them by owner at one timestamp.
