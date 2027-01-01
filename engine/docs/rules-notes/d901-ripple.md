# D-901 Resolve printed and granted ripple from the stack

See [CR 702.60a–b, 201.2a, 603.3, 608.2g–h and 709.4](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[the library casting procedure](d707-library-casts.md) and
[granted cast triggers](d767-cascade-grants.md). The pinned Forge
`CardFactoryUtil` expansion checks names on the revealed cards,
then offers free spells from that group.

- Each instance creates a trigger when its spell is cast. Copies
  put on the stack directly are not cast. Granting ripple to spells
  someone casts uses the caster at the end of casting.
- Decide whether to reveal before seeing hidden cards. Reveal the
  specified number, or the whole library if it contains fewer.
  A nameless spell has no matches. A split card in a library can
  match by either name.
- Any number of matching cards may be cast in the order chosen by
  the controller. Check legal targets, prohibitions and additional
  costs each time. Casting this way does not permit playing lands.
- Keep the group public while casting. Put the uncast cards still in
  the library on the bottom in an order chosen by their owner.
  Clear the reveal before stacking triggers that arose meanwhile.
