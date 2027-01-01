# D-2036 Damage by creatures required to attack

See [CR 508.1d–k, 508.4, 510.2 and 701.15b–c](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [the June 10, 2022 ruling](https://mtg.wtf/card/clb/648/Firkraag-Cunning-Instigator).

- Use the requirements that applied to each declared creature
  when checking the declaration. Goad, a duty to attack if able,
  and a duty to attack a particular player all qualify. There can
  be several competing requirements. The individual requirement
  need not be the reason that attack was chosen.
- A restriction or a duty applying only to the player does not
  qualify. A creature entering attacking was never declared, and a
  requirement imposed after declarations cannot apply retroactively.
- The declaration is fixed before attackers tap or pay costs.
  Match actual combat damage to the same object and its combat's
  declaration, including a second damage step.

Tests in `crates/harness/tests/forge_required_attack_damage.rs`.
