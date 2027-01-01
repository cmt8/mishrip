# D-1550 Read ahead on entry and during the same turn

Effective 2026-11-06. See [CR 702.155, 715 and 704.5s](715-sagas.md).

* CR 702.155b–c, 715.2d, 715.3b, 614.1c. The incoming Saga's
  controller chooses from one through its highest chapter number.
  Multiple instances yield a single choice. This replaces the usual
  single entry counter. It applies equally to a token copy entering.
* CR 122.6, 614, 616. Modify the entering counter event as usual.
  Compare chapters against the counters actually put on the Saga,
  which can differ from the number chosen.
* CR 702.155a, 715.2b–c. The count must cross a threshold from
  below. During the entire entry turn only a chapter at the new
  exact total may trigger. Later turns can cross several thresholds
  and trigger each. An entry beyond the final chapter skips them all.
* CR 704.5s, 715.4. Once the final number is reached or passed,
  sacrifice the Saga at the next state-based check if none of its
  chapter abilities is still pending or on the stack.
