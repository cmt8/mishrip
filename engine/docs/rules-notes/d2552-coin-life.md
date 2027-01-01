# D-2552. The winner chooses whether to double the stakes

[Comprehensive Rules](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
CR 119.3, 119.7–8, 608.2b–d, 614, 704.4 and 705.1–2.
The Oracle wording of Game of Chaos fixes the order of the two
life changes in each branch and who chooses another round.

* Check the targeted opponent at resolution. The spell controller
  calls every flip, including a flip requested by the opponent.
  Each round is a fresh event for replacements. Record one result
  after all replacement choices and detect win or loss triggers.
* The controller's life change is first. On a loss, Oracle places
  the controller's loss before the opponent's gain, even though the
  imported instruction graph lists both gains before losses. Apply
  the two instructions separately. The retained flip determines who
  decides, even if a life change is prevented or replaced.
* Only the winner can decide to continue. Never consume the next
  random result before that decision. Both changes and the next
  decision belong to the same resolution, so reaching zero life
  here does not itself stop play.
* Start at one for every resolution and double after each flip.
  Use the engine's existing saturating amounts and life totals for
  very long sequences (D-073). There is no forced stop at the
  opponent's life total or at a fixed round count.
