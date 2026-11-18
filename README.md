# Glitch

A `raster.filter@1.0` effect for EffectCraft and PhotoCraft, for the Craft plug-in platform. It
stacks four glitch steps, each switched on and off on its own:

1. **Shift slices**: horizontal bands slide sideways by a random amount.
   - Slice height (2–200 px, default 24)
   - Slices shifted (0–100 %, default 30)
   - Largest shift (0–400 px, default 40)
2. **Split channels**: red comes from one side and blue from the other.
   - Distance (0–100 px, default 6)
   - Direction (angle, default 0°: red from the right, blue from the left)
3. **Sort pixels** (off by default): runs of pixels whose brightness is between two limits are
   sorted by brightness.
   - Direction (horizontal or vertical)
   - Darkest sorted and Brightest sorted (0–100 %, defaults 25 and 80)
   - Longest run (4–2000 px, default 200)
   - Bright first
4. **Scanlines**: darker lines at a fixed spacing.
   - Spacing (2–40 px, default 4)
   - Darkness (0–100 %, default 35)

**Pattern** (0–9999) picks another arrangement of slices. **Change over time** picks a new
arrangement several times a second (1–30, default 12), which only shows in EffectCraft, where effects
are animated.

Sizes are in layer pixels, so a preview at a lower resolution looks like the final render.
Brightness for sorting is measured the same way in `srgb` and `linear-srgb` documents. The effect
asks for no permissions: it only sees the pixels and the context the app gives it.

## Limits

- **Tiles.** Scanlines and the slice pattern are placed in full-frame coordinates and agree
  across tiles. Shifting, splitting and sorting move pixels, and they only read inside the buffer
  the app gives them. If an app renders a frame in tiles, a shifted or split pixel that should come
  from the next tile is taken from the nearest edge instead, and a sorted run stops at the tile edge.
  The platform does not give a filter pixels beyond its buffer yet.
- **No datamoshing.** That needs the previous frames, and `raster.filter@1.0` gives one frame.
- PhotoCraft applies it destructively to the active RGB layer, as one history step.

## Build

```sh
cargo build --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/glitch.wasm .
craft-ext check .
craft-ext test . --size 256x256
craft-ext pack . --out glitch-0.1.0.craftplugin
```

`cargo test` runs the unit tests natively.

## Licence

MIT OR Apache-2.0.
