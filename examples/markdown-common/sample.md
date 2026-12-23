# A night on the ridge

A field guide to watching the sky from the volcanic highlands of Tenerife. Pack a warm layer, a red light and a little patience.

## Before sunset

Follow the trail above the pines while there is still daylight. Look for an open view to the south. The first stars will appear long before the last strip of gold leaves the horizon.

> Give your eyes twenty minutes in the dark. The Milky Way will come to you.

## In the field

- [x] Mark the route back to the trailhead.
- [x] Set the camera on a low tripod.
  - Turn off image stabilization.
  - Focus on a bright star.
- [ ] Record the first exposure.

## Reading the sky

Start at the **Summer Triangle**. Draw a line from Deneb through Altair and follow the river of stars toward Sagittarius.[^sky]

| Target | Direction | Instrument |
| --- | --- | --- |
| Vega | Overhead | Naked eye |
| Lagoon Nebula | South | Binoculars |
| Andromeda | Northeast | Wide lens |

## Exposure notes

Try a short sequence before committing to a long one. Inspect the stars at full size and shorten the exposure if they begin to trail.

```toml
lens = "24 mm"
aperture = 2.8
seconds = 10
iso = 1600
```

```mermaid
flowchart TD
    accTitle: Exposure check
    accDescr: Inspect a test frame. If the stars trail, shorten the exposure and retry.
    Test[Take a frame] --> Check{Stars trailing?}
    Check -->|Yes| Shorten[Shorten exposure]
    Shorten --> Test
    Check -->|No| Shoot[Start sequence]
```

## After midnight

The wind has dropped. A bank of cloud covers the towns below, and the horizon looks like the edge of the ocean.

1. Save a frame of the foreground.
2. Check the ground for small items.
3. Leave the ridge as you found it.

---

See the [observing log](#exposure-notes) for the camera settings. Next time bring ~~another lens~~ a spare battery.

[^sky]: These notes describe a late summer evening in the Canary Islands.
