# D-841 Optional further rolls

See [CR 706.1–4, 603.2c, 608.2b–d](d181-roll-dice.md),
[entering attacking (CR 508.4)](d107-enters-attacking.md) and
[copy exceptions (CR 707.9a)](d780-copy-trigger.md).

* One triggered ability has one target for all the rows of the table.
  Recheck it before rolling. If it is illegal there is no roll.
  The first roll is mandatory. After the matching row is complete,
  a row permitting another roll offers a choice. This uses the same
  die and table, with the target unchanged. Triggers wait until the
  effect has finished, including all further rolls.
* Each token enters tapped and attacking. Its controller chooses
  what to attack. No attack declaration occurs. The nonlegendary
  exception and the extra triggered ability are copiable. Each
  token exiles itself via its own end-of-combat trigger.
* Forge's RepeatEffect runs the body once before testing the
  RepeatCheckSVar and then RepeatOptional. Each result row here
  writes a literal to that same variable via StoreSVar. With all
  possible results covered this requires only a per-row flag.
