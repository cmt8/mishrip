# D-1058 Additional end steps and independent follow-ups after a return

See [CR 500.8–12](d194-extra-phases.md),
[CR 400.7, 608.2b–c and 111.8](d589-exile-return.md), and
[CR 513–514](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

- The exiled object returns under its owner's control as a new object.
  A token cannot return. The later instruction still happens if the
  spell or ability resolves and the target could not be returned.
- The cleanup of Forge's remembered cards is a scope boundary. The
  trailing draw or conditional insertion reads none of those cards.
- End-step triggers occur each time an end step starts. Several effects
  resolving during the first can each add an end step. Each inserted
  step displaces cleanup, so none is itself the first end step. Effects
  lasting until end of turn persist through all of them.
