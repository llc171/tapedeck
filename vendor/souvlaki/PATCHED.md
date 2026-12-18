# souvlaki 0.9.3, patched

This is [souvlaki](https://github.com/Sinono3/souvlaki) 0.9.3 as published
on crates.io (`src/`, `build.rs`, the `README.md` its docs include, the
license, and `Cargo.toml` without its example targets), with one change in
`src/platform/mpris/zbus.rs`, in `run_service`.

## The change

Upstream's MPRIS thread loops on `recv_timeout(10 ms)`, waking 100 times a
second for the life of the app, and once the sending side is dropped
`recv_timeout` returns at once, so the loop spins without pause.

Now it blocks on `recv()` and ends when the channel closes or on `Kill`.
Nothing else ran in that loop: zbus serves D-Bus calls (play, pause,
seek, property reads) on its own executor thread, which the connection
builder enables by default.

## Updating

To move to a newer souvlaki, check whether the zbus backend still polls.
If it does, copy the new release's files the same way and apply the same
change. If it doesn't, drop this folder and its `[patch.crates-io]` line in
the top-level `Cargo.toml`.
