# D-2031 Restrict activation by the controller's turn

See [CR 102.1, 117.1b, 602.2, 602.5 and 800.4j](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- The ordinary controller may activate only while they are
  nonactive. This does not grant activation to the other players.
  Check the restriction when starting the activation.
- If the active player leaves the game, that turn continues without
  an active player. Each remaining controller is still nonactive.
  In contrast, a restriction requiring an opponent's turn no
  longer holds.
- Use the existing activation condition, independent of summoning
  sickness, paying zero mana, source tap status or later resolution.

Tests in `crates/harness/tests/forge_nonactive_activator.rs`.
