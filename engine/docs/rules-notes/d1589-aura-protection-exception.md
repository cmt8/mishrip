# D-1589 A protection grant that keeps its own Aura attached

[CR 303.4, 607.2d, 613.1f, 702.16b–f, m–n, 704.5m](d108-protection.md)
(2026-11-06).

- Choose the linked color as the Aura enters. A missing choice provides no
  protection. A fixed-quality ability requires no choice.
- The creature has the protection keyword. Other matching Auras go to their
  owners' graveyards and Equipment detaches. A matching Aura spell still
  cannot target this creature.
- Ignore the grant only when checking whether that particular Aura remains
  attached. Another protection ability, even one naming the same quality,
  still applies to it. Recompute the exception during the layer walk so
  losing abilities and regaining protection respects layer 6 ordering.
- The exception for already attached objects (CR 702.16p) and exceptions
  covering a group of Auras require different tracking and remain blocked.
