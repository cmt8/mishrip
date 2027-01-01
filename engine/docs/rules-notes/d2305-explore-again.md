# D-2305 — Replacing an exploration with two explorations

See [CR 701.44](d156-explore.md), [CR 614.1a, 614.5 and 616.1](614-616-replacement-prevention.md)
and [Cranial Insertion on multiple Topography Trackers](https://www.cranial-insertion.com/article/4137).

* Check whether the explorer is a creature controlled by the replacement
  source's controller when the exploration starts. Use the explorer's
  current characteristics,
  or last known information where the original instruction calls for
  the permanent even after it leaves.
* A static replacement instructing it to explore and then explore
  again applies once within that event. Another such effect can apply
  to both resulting events. Two such replacements therefore result in
  four explorations. Their relative order has no effect here.
* Resolve each exploration in full before the next, including counter
  and zone replacements, choices concerning nonlands and the completed
  exploration event. Recalculate applicable replacements for the next
  original instruction. For a group, finish the current explorer's
  instructions before selecting the next one in APNAP order.
