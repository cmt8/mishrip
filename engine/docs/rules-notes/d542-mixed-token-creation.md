# D-542 — Creating several kinds of tokens

Rules effective November 6, 2026. See
[token creation and extra tokens](d224-token-instructions.md) and
[CR 614.16 and 616.1](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

* CR 111.3, 701.7. One instruction may create tokens of different
  kinds simultaneously. Each token has the specified characteristics
  of its own kind. Determine the quantity before any enter.
* CR 614.16, 616.1. A replacement for creating one or more tokens
  sees the whole creation event. Apply a chosen replacement once,
  then check again against all the kinds in the updated event.
  An effect concerning only a particular kind leaves the other
  kinds in the event.
* CR 603.6a. A single simultaneous entry can create triggers on
  each of the entering permanents for the others.

Forge TokenEffect.java and TokenEffectBase.java populate the same
creation table with the TokenAmount for each listed TokenScript.
