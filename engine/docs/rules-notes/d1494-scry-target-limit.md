# D-1494. Choose up to the number of cards actually seen

[CR 701.22](701-search-scry-surveil-library.md) and [D-1167](d1167-scry-surveil-triggers.md). A scry of zero produces no event. For a positive instruction, count the cards actually looked at, including those left on top. A short library can reduce the count. The controller’s private ordering and choices of cards remain hidden.

CR 603.2c, 603.3d, 601.2c, 608.2b. Capture the count on the event and use it as an upper bound for one group of distinct targets as the trigger goes on the stack. A changing library after that event does not resize the group. Affect each remaining legal target.
