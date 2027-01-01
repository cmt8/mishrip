# D-1487. Attacking and blocking creatures miss their next untap

- CR 506.4, 508.1, 509.1. Attacking and blocking status are independent of whether a creature is tapped. A vigilant attacker can be covered. A blocker stays a blocker after it becomes tapped.
- CR 608.2c, 611.2a–c. Fix the relevant creatures when the instruction resolves. The untap restriction grants no tap instruction of its own. When a life check covers a tap and its follow-up, apply both only to that conditional group.
- CR 502.3, 400.7. Track each affected object through its controller's next actual untap step under [D-134](d134-untap.md). Untapping it earlier does not remove the restriction or bar other untaps.
- CR 615.1. Prevent combat damage for the turn independently of the untap restrictions, including damage by creatures that enter later.
