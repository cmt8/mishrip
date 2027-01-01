# D-1081 Damage from a spell after preventing damage from each source

[CR 104.4b, 120.4, 120.7, 608.2h, 615.5–7, 616.1 and 733.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* The prevention covers you and your planeswalkers for this turn.
  Check the controller of each damage source and count only actual
  prevention. A creature source receives the return damage if that
  object still exists. A departed creature doesn't transfer it to
  its controller. For any other source, use its current or last
  known controller.
* A single source can deal damage simultaneously to multiple protected
  recipients. Combine those amounts for that source. Each return hit
  comes from the resolved spell with its own characteristics, goes
  through ordinary damage replacements, and doesn't target.
* If an opposing spell's only applicable replacement returns that hit
  and the reciprocal hit has only the original replacement, neither
  player can break the loop and the game is a draw. Preserve real choices
  when an alternative prevention or replacement exists.
* Require both Forge branches and `ExecuteMode$ PerSource`. Tests are
  in `forge_prevent_return_damage`.
