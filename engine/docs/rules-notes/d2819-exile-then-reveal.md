# D-2819. Sequential reveals after exiling a group of creatures

See the [Comprehensive Rules, 2026-11-06](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt),
[Divergent Transformations in the Commander Masters release notes](https://magic.wizards.com/en/news/feature/commander-masters-release-notes),
[D-470](d470-moved-target-tokens.md) and [D-649](d649-land-search-after-exile.md).

- CR 115.3, 601.2c,f, 608.2b and 702.125a. Announce both distinct
  creatures. Undaunted affects cost only. On resolution skip each
  illegal target. If neither is legal, the spell does not resolve.
- CR 608.2c,h–i and 614.6. Exile the remaining creatures together
  and count the actual exiles for their last controllers. CR 704.4
  and 903.9a defer token cleanup and the commander option.
- CR 713.8c and 731.3c. Several physical cards may go to exile for
  one creature. Count each original permanent once for a reward
  per creature, including the token and land-search rewards of
  D-470 and D-649. A subsequent instruction moving the component
  cards themselves still finds every component.
- CR 101.4, 603.3, 608.2c, 701.20a and 701.24c–d. The release
  notes specify active player first, then others in turn order.
  For each creature repeat a complete reveal, put the first creature
  card found onto the battlefield, then shuffle the remainder into
  its library. Shuffle even if there are no matching cards or no
  remainder. The next reveal sees the resulting library. Triggers
  wait to be stacked until the spell finishes, but the first new
  permanent can observe the second one's entry.
- The script's order flag is limited to this exact controller loop.
  The ruling determines player order. Two iterations for the same
  controller are identical and give no additional choice.
