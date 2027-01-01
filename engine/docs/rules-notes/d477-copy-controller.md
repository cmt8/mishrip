# D-477. Another player may copy a spell

See [CR 707.10 and 707.10c](707-copies.md), [CR 608.2b,h](608-resolution.md)
and [CR 115.7](d082-top1000.md). A player instructed to copy a spell
owns and controls the copy. The original stays on the stack until its
resolution is finished. A copy retains the original targets, including
an illegal target, unless its controller elects to change them. If all
targets are illegal as a spell would resolve, none of its instructions
happen. Making a copy does not cast it.

- A permanent returned to hand or destroyed no longer has a
  controller. Use its last controller, even when its owner is another
  player. A player named by a discard instruction is the decision
  maker regardless of how many cards could actually be discarded.
- Keep payment, copying and new targets as three distinct choices.
  The new controller never changes the player resolving the original.
  A copy can itself be copied. Require a genuine optional offer for a
  recursive Parent instruction. Automated players can decline repeat
  offers to avoid a voluntary loop.
- Some scripts have a payment offer but omit the separate choice to
  copy. In the [reviewed importer](d250-reviewed-imports.md) add
  the missing optional flag to matching source and wording pairs.
  String of Disappearances also conditions its offer on what
  the returned creature is. Replace that condition with the optional
  flag. The sole target is already checked at the start of resolution.
  Unverified versions stay blocked.
- Creating a token copying a creature spell puts that token directly
  onto the battlefield. Copying the spell puts another spell on the
  stack. The importer rejects an observed discrepancy between these
  instructions.
