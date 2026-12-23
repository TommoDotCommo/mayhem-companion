# Building and testing

## Build

On Windows, with [Rust](https://rustup.rs):

    cargo build --release
    # target\release\mayhem-companion.exe

From WSL or Linux, with `rustup target add x86_64-pc-windows-gnu` and mingw-w64 installed:

    cargo build --release --target x86_64-pc-windows-gnu

`cargo run --locked --example make_icon` draws the app icon again. The results are checked in.

## Test

Everything is tested, built and published locally. There is no CI.

On Windows, run `cargo test --locked`. On Linux, `cargo test --lib` covers the parts that don't need Windows. From WSL, `cargo test --target x86_64-pc-windows-gnu --no-run --locked` builds the three Windows test programs and lists them, ready to run.

- **`tests/matches`** plays whole made-up matches through the real app. The test draws or writes champion select, the cards, the minimap and the scoreboard, the statistics are invented, and every decision is compared with a saved list in `tests/matches/expected`. After an intended change, read the differences it prints and copy the new lists over from `target/<target>/<profile>/matches`.
- **`src/ui/tests`** draws every page of the window in memory, at sizes from the smallest to a big screen, with ordinary, empty and very odd data. It fails on text that's cut off, overlapping or outside its box, and then clicks and types all over the window looking for anything that breaks. No window opens. Useful settings, as environment variables:
  - `MAYHEM_PICTURES=<folder>` saves every page as a picture.
  - `MAYHEM_ONLY=<text>` keeps to pages with that in their name, and `MAYHEM_SIZE=<0 to 6>` to one size.
  - `MAYHEM_STEPS=<number>` makes the clicker go on for longer.

## The README's pictures

They use this PC's downloaded statistics and icons with made-up matches, so open the page of each champion listed at the top of `src/ui/tests/shots.rs` in the app once first. Then run the ignored test `pictures_for_the_readme`, with `MAYHEM_REAL` set to `%LOCALAPPDATA%\AramOverlay` (it's only read) and `MAYHEM_PICTURES` to a folder. The badges are drawn by the app itself:

    mayhem-companion --render offer.png badges.png "Miss Fortune" 3

Save them as WebP in `docs/pictures`.

## Debug tools

| | |
| --- | --- |
| `--demo <Champion> [round]` | a pretend champion select |
| `--scan <Champion>` | one look at the screen, logged |
| `--render <in.png> <out.png> <Champion> [round] [build=crit]` | draws the badges onto a screenshot |
| `--replay <file.rec>` | runs the real app over a recorded match, in a folder of its own and faster than real time, then lists every decision that differs in a `.txt` beside it |
| `--balance` | logs the balance changes |

Set `ARAM_DEBUG` for a more detailed log, plus pictures of what the relic watch saw.

## Release

1. Set the version in `Cargo.toml`, `Cargo.lock` and `assets/app.rc`, and write the notes in `docs/releases/`.
2. Run every test, commit, push and tag.
3. Create the GitHub release as a draft with the exe and its SHA-256 file. Download both, check them, then publish.
