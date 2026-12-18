# macroquad 0.4.16, patched

This is the library part of [macroquad](https://github.com/not-fl3/macroquad)
0.4.16 as published on crates.io (`src/`, the licenses and `Cargo.toml`
without its example and test targets), with one change in `src/quad_gl.rs`,
in `QuadGl::draw`.

## The change

Upstream begins and ends a render pass around every draw call. Ending a
pass on a multisampled target resolves the whole target (miniquad's
`end_render_pass` blits it to its texture), so a frame of N draw calls into
the app's 4x multisampled canvas resolved the full canvas N times.

Now consecutive draw calls into the same target share one pass. A pass is
ended when the next draw call goes to another target, before a pipeline
that reads the screen texture, before telemetry captures a draw call (it
draws into a pass of its own), and at the end of `draw`. Before ending it,
the scissor is reset to the whole target, because the blit that resolves it
is clipped by the scissor test.

Measured in Tapedeck: GPU time per frame on the shelf went from about
2.5 ms to 0.56 ms, and in focus mode from about 1.1 ms to 0.53 ms.
Screenshots match the unpatched build.

## Updating

To move to a newer macroquad, check whether upstream still ends a pass per
draw call. If it does, copy the new release's `src/`, licenses and
`Cargo.toml` (dropping `[[example]]`, `[[test]]` and `[[bench]]`), and
apply the same change again. If it doesn't, drop this folder and the
`[patch.crates-io]` entry in the top-level `Cargo.toml`.
