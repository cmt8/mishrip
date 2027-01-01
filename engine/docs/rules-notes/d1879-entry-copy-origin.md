# D-1879 An entry copy can trigger on its choice of model

See [CR 603.12](d106-reflexive-and-lasting-triggers.md),
[CR 707.5, 707.9](707-copies.md), [CR 611.2b](d712-source-control.md)
and the [Commander 2019 release notes](https://magic.wizards.com/en/news/feature/commander-2019-edition-release-notes-2019-08-09).

- The entry choice uses permanents already on the battlefield. Copy
  exceptions modify the copiable values. The subsequent trigger is a
  consequence of making the choice and is separate from those values.
- Each accepted choice binds a specific permanent without targeting.
  Queue the trigger with the new source after entry. Declining does nothing
  and other permanents copying the result do not inherit the trigger.
- Players can respond before the tap. If the remembered permanent has
  changed zones, a new object is outside the trigger. Whether the remembered
  object remains a creature and whether it is already tapped are irrelevant.
- Tap first. The lasting rule can start only if the same player still
  controls the source. It affects untap steps only and ends on loss of
  control, even if the original controller later regains the source.
- Require the complete immediate trigger, cleanup, restrictions and
  duration. A different event, subject or duration stays unsupported.
- Forge's `CloneAi` consults the preference for an opponent's creature only
  after `CloneEffect` builds the legal choices. The controller's own creatures
  remain eligible.
