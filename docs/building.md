# Building and testing

## Build

On Windows, with [Rust](https://rustup.rs):

    cargo build --release
    # target\release\mayhem-companion.exe

From WSL or Linux, with `rustup target add x86_64-pc-windows-gnu` and mingw-w64 installed:

    cargo build --release --target x86_64-pc-windows-gnu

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

## The art

The furry m is a Blender model in `art/creature.py`. `art/make.py` renders it in every mood and makes the icons, the pictures in the app and the banner from that. The results are checked in, so you only need this to change how it looks.

With Python 3.13 and the variable font file of [Bricolage Grotesque](https://fonts.google.com/specimen/Bricolage+Grotesque), which the label on the banner is set in:

    pip install bpy==5.3.1 scipy pillow
    python art/make.py --font BricolageGrotesque.ttf

That takes about 10 minutes. To do only some of it, name the steps: `faces`, `letters`, `tiles` and `banner` render into `target/art`, then `app`, `icons` and `docs` put the results where they're used.

- **In the app:** `faces` and `letters` in `assets`. The eyes are blank there, and `src/face.rs` paints the pupils in, so they can follow the pointer. The numbers at its top go with the ones in the two scripts.
- **The exe and the tray:** `app.ico` and `dormant.ico` in `assets`.
- **Titles and numbers** are in the same font as the label. `python art/font.py BricolageGrotesque.ttf` cuts it down to the one weight and the letters the app uses. It needs `fonttools`.
- **On GitHub:** `mayhaps.webp` and `social.png` in `docs/pictures`. The second is what a link to the repository shows, once you upload it under the repository's **Settings → General → Social preview**.

The tagline is in `src/face.rs`, `art/make.py`, `assets/app.rc` and `assets/app.manifest`. The other lines the label goes through in the window are in `LINES` in `src/face.rs`.

## Debug tools

| | |
| --- | --- |
| `--demo <Champion> [round]` | a pretend champion select |
| `--scan <Champion>` | one look at the screen, logged |
| `--render <in.png> <out.png> <Champion> [round] [x y size] [build=crit] [strip] [loading] [panel]` | draws the badges onto a screenshot, plus whatever else you name: relic timers on a minimap at that place and size, the push strip, the loading card or the F8 panel |
| `--find-minimap <screenshot.png>` | logs where it finds the minimap |
| `--replay <file.rec>` | runs the real app over a recorded match, in a folder of its own and faster than real time, then lists every decision that differs in a `.txt` beside it |
| `--balance` | logs the balance changes |

Set `ARAM_DEBUG` for a more detailed log, plus pictures of what the relic watch saw.

## Release

1. Set the version in `Cargo.toml`, `Cargo.lock` and `assets/app.rc`, and write the notes in `docs/releases/`.
2. Run every test, commit, push and tag.
3. Create the GitHub release as a draft with the exe and its SHA-256 file. Download both, check them, then publish.
