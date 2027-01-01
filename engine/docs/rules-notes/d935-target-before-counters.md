# D-935 A shared target for conditional counter changes

See [CR 115.1d, 603.3d, 608.2b–c and 701.10e](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
and [D-105](d105-resolved-this-turn.md).

- Forge can use Pump solely to collect a target for a PutCounter
  subability. The target is chosen once. A later instruction using
  Defined$ Targeted refers to that same object.
- A triggered ability with an illegal sole target never resolves.
  A countered ability also leaves the count unchanged. Include
  the current legal resolution when comparing the count.
- Doubling a kind of counter adds as many of that kind as are
  already there. Apply replacements to that addition. If there
  are none, doubling does nothing and the ability still resolved.
