# D-1187 Gain control while the source remains on the battlefield

See [CR 611.2b](611.2-lasting-effects-615-prevention.md), [control effects](d712-source-control.md), [CR 702.26f](d108-phasing.md) and [Forge GainControl](../forge/effects.md#30-gaincontrol--308-cards-334-lines--controlgaineffect).

- When an ability resolves, the original source must still be on the battlefield. If it already left and returned it is a different object (CR 400.7). A duration that would already have ended cannot start.
- The resolving ability’s controller gains control of the targeted permanent in layer 2. That player remains the beneficiary even if somebody else took control of the source in response. A newer control effect can take precedence (CR 613.1b, 613.7).
- A change of control alone leaves this duration intact. When the source leaves or phases out, end the effect and compute control using whatever effects remain. No untap, haste, transfer of ownership or return of a departed object follows from a control change.
- The supported instruction targets a permanent. The Forge form is `LeavesPlay` with explicit battlefield-presence wording. `LeavesPlay,LoseControl` separately requires unbroken control, as in D-712. Other riders requiring independent durations remain unsupported.
