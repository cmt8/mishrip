# D-1827 Attack as though a creature had haste

[CR 302.6, 508.1a–d, 609.4, 702.10](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-396](d396-activation-haste.md).

- A creature can be declared as an attacker under an applicable permission
  even if its controller has not controlled it continuously since the
  beginning of their turn. This does not grant haste or permit an
  activated ability with a tap or untap cost.
- The Aura's permission applies only to the enchanted creature, including
  one controlled by a different player. Removing the Aura removes it.
  Other restrictions such as defender still apply.
- A grant limited to the source controller’s opponents and their
  planeswalkers offers only those destinations. A battle protected by
  such an opponent is neither. Check legal destinations before maximizing
  attack requirements. Natural haste and continuous control remain
  sufficient, and separate permissions can cover different destinations.
- `forge_attack_haste` covers these cases, save/resume and rejected
  partial or mixed selectors.
