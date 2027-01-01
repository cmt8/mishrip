# D-2564. Move an Aura to a targeted player

CR 115.10a, 303.4j, 701.3a–c, 702.16c. An instruction that targets
a permanent or player can move controlled Auras to either. A player
cannot carry Equipment. Check the target on resolution, then check
enchant and protection for that player independently for each Aura.
Exclude Auras already attached to the same player and Auras controlled
by someone else. An empty choice has no effect.

CR 613.7e, 613.7m. Select the group using one snapshot. The controller
of the selected Auras chooses their relative timestamps when at least
two actually move. Retain the existing permanent-host decisions and
order. Append the new player-host choice and continuation.

CR 603.2b. An upkeep trigger on the stack still identifies the original
upkeep player. The new host matters for subsequent triggers.
