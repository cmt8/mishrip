# D-849 Track the attacked opponent and attacking player separately

See [declared attackers (CR 508.1, 508.3–4)](d616-attack-each-player.md),
[intervening conditions (CR 603.4)](603-triggered-abilities.md),
[resolution (CR 608.2a,c,h)](608-resolution.md) and
[last known player information (CR 800.4i)](800.4-leaving-the-game.md).

* An attack against one of your opponents can be made by you or
  by a different opponent. Only direct attacks count. Group by the
  attacked opponent so two attackers against one opponent trigger
  once and attacking two opponents can trigger twice.
* A strict life comparison needs at least one other opponent with
  less life. That can be the attacker. Exclude the ability's
  controller and the defender. Recheck as resolution begins,
  using the original defender even if the attacker has since left
  combat. Do not check again between instructions.
* The attacking player draws, then the ability's controller chooses
  a recipient for the counters without targeting it (D-787).

Forge uses AttackedTarget with a strict life test on declaration
and repeats that same test on the instructions. The repeated tests
encode the one intervening condition.
