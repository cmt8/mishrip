# D-260 — Having attacked or blocked

Effective 2026-11-06. See [declarations](d128-attackers.md),
[CR 509.1g–i, 509.3a, 509.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[combat relationships](d202-combat-relations.md) and
[resolution](608-resolution.md).

* 508.1k, 509.1g–i. A successful declaration makes the chosen
  creatures attackers or blockers. Record the declaration before
  checking the resulting triggers. Choices still being made have
  no such effect. Blocking and becoming blocked are distinct events.
* 508.4, 509.3a, 509.4. Entering the battlefield attacking or
  blocking does not count as having attacked or blocked. An effect
  making an existing creature into a blocker could count under
  509.3a. No such effect is translated here.
* 506.4, 608.2h–i, 400.7. A creature keeps its history through
  additional combats, removal from combat, changes of control
  and transformations. Remember history in its last known
  information. A card that changes zones is a new object. These
  facts belong to an individual object and are never copied (707.2).
* 500.7, 514.3. Use the entire current turn, including any extra
  combat or repeated cleanup. Start fresh in the next turn.

See [Forge property syntax](../forge/script-format.md). Test the
indicated object. For a union of tests, include a permanent only
once even when more than one alternative matches.
