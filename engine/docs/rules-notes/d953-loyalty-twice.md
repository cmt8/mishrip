# D-953. Two loyalty activations per turn

[CR 400.7, 602.5b, 606.3–6, 611.3a, 613.11](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
(effective 2026-11-06) and the
[Dominaria release notes](https://magic.wizards.com/en/news/feature/dominaria-release-notes).

- Count each activation of any loyalty ability of a permanent,
  including abilities it has gained. Changing controllers does not
  reset the count. A permanent returning to the battlefield is a new
  object. Copying an activated ability on the stack is no activation.
- A static permission to activate twice changes the normal limit from
  one to two. Multiple such permissions still grant two. It is legal
  to activate the same ability twice or choose two different ones.
  Check the permission again before each activation.
- This permission leaves timing, counters and all other costs intact.
  A separate instant-timing permission can change when the player
  may act, without changing the activation count.
