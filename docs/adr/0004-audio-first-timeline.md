# The timeline is driven by audio, not by visuals

Voices are generated right after the **Story** is approved and before any visual. Each **Scene**'s duration is taken from the length of its spoken **Lines**, and the visuals are then generated or trimmed to fit. The **Story** is written to a word budget for the target **Format** duration; if the voiced total misses the target by more than ±10%, the **Story** is trimmed or extended and re-voiced. This is why voice generation comes before the **Storyboard** **Review Gate**: the **Operator** reviews stills alongside the real audio, and the expensive **Motion Clips** are generated only once the timing is fixed.

## Considered Options

- **Visual-first** (generate clips, then fit speech to them): speech would need to be sped up, slowed down, or padded with silence to match fixed 5s/10s clip lengths, which sounds unnatural. Visuals are also far more expensive to redo than voices.

## Amendment: Recorded Lines are not fitted (spec #41)

A **Recorded Line** is spoken by the **Operator**, so its length is whatever the take is. When a **Production** has any **Recorded Line**, the ±10% check is shown at the **Recording Gate** as guidance only, and the automatic trim-or-extend loop is skipped after voicing: re-writing the **Story** would throw away takes the **Operator** already recorded. The visuals still follow the audio as above.
