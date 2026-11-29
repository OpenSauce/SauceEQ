# Scene renders

SauceEQ's headless renders of its scene library (`sauceeq-ui/src/scenes/`), one directory per scene:

- `<id>/sauceeq.png` — the scene as `render-scenes` draws it (tiny-skia, deterministic).
- Other `*.png` — `light-*` / `dark-*` states written on request by product tests (each test's
  comment names the variable that sets the output directory) and crops of renders; not hashed.
- `HASHES` — the sha256 of every hashed `<id>/sauceeq.png`.

Regenerate: `cargo run -p sauceeq-ui --features render --bin render-scenes -- <id>…` (or `--all`),
then `cargo xtask hashes --update <id>…` in the commit that intends the change.

Check: `cargo xtask verify` (step `scenes`) and CI (`scripts/ci/scenes-check.sh`) render every
scene listed in `HASHES` again and compare both the fresh render and the committed png with it.
