<img src="assets/app.png" width="80" alt="">

# Mayhem Companion

An unofficial helper for League of Legends **ARAM: Mayhem**. It's a native Windows app written in Rust: a single ~10 MB `.exe` with no installer and no runtime to install.

> Mayhem Companion isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

## What it does

- **Home and Live.** Between games, Home shows your last match, recent form, the strongest champions, what moved this patch and your closest challenges. It becomes Live during champion select and play. The gear in the upper right opens Settings.
- **Search from anywhere.** Press **Ctrl+K** or **/** to find a champion, augment or page. **Alt+Left** or the mouse's back button returns to where you were, and so does **Esc** on a champion page.

- **Augment badges in game.** When augment cards come up, each card gets a badge just above it:
  - **What to do**, first and largest: **TAKE**, **BEST SO FAR**, **REROLL**, **CLOSE CALL** or **SKIP**, with the reason underneath. Each card has one reroll and a card you've seen never comes back, so rerolling anything but the best card is free. The best card is only worth rerolling if the average result improves. The app tracks which rerolls you've spent and which cards are gone.
  - **Three confidence bars** show how clearly the samples separate the best card from the next one. One bar means it's close to a coin flip.
  - **Tier and win rate** (**S+ S A B C D F**) for your champion, at the pick round you're on (R1–R4).
  - **Rank** among every augment of that rarity for your champion and round, e.g. **3rd / 58**. The top 10% are green and the bottom 10% red. The single best augment gets a green frame and the single worst a red one.
  - **What it gives**, e.g. **AP / Cooldown**. This only describes the augment. Whether it matches your items doesn't predict winning, so the badge doesn't judge it.
  - The bonus screen after a pentakill is recognised and doesn't use up a round. It has no win-rate data, so it gets no verdict.
  - Notes flag item requirements, possible crit and on-hit interactions, shared tags with your inferred picks, and champion samples under 100 games. In **Augments**, select an augment to give it 1–5 stars. Select the same rating again to clear it. Stars appear on the badges, and **★ Rated** shows only the cards you've rated.
- **Augment pairs and personal sets.** Select a card in **Augments** to explore possible pairs and pin up to four cards to **My set**. Badges preview progress if you take that card. Live and F8 show inferred pairs, missing pieces and personal progress. The compact panel shows up to two possible pairs. Pair ideas come from descriptions and shared mechanics. They do not change win rates or guarantee an interaction. My set is a personal goal with no in-game bonus.
- **Stat anvils.** Shard cards show estimated build fit (A–C) and a rank within the visible offer, allowing ties. Armour and magic resistance take the opposing champions' typical damage mix into account. Rarity appears when two or more recognized card values agree. Unknown values are skipped. Anvils do not advance the augment round.
- **Live F8 panel.** It leads with your next buy, or the dearest component you can afford towards it. The panel opens when you die and closes when you respawn, stays out of the way of augment cards, and never overrides F8 (turn this off in **Settings**). Compare builds and shop options, spot items that are popular but below average on your champion, see inferred picks and linked items, and check situational alternatives for enemy armour, magic resistance or sustain. Builds are ordered by the core items you already own, then item alternatives and augments that need one of their items. Gold shortfalls use Data Dragon recipes and your current inventory. In-game prices and special items may differ. The damage mix uses historical champion averages and excludes true damage. The panel leaves the imported shop pages unchanged.
  - **Settings → In game** lets you drag the panel on a preview of the game window and resize it. Badge size and detail are under **Card badges**.
  - **F7 → Live → Save someone's build** stores a snapshot of a champion's current items. Find or remove it on the champion page.
- **Offer review.** While an offer is visible in League, the scanner looks for a left click inside a card shortly before the offer disappears. If it misses the click, the pick stays unknown. Reopening the same offer rolls back the pick. If a pick is wrong or unknown, click the card you took under **Your picks** in Live. In **History → Reports**, select a match to see each round's cards, the ones you rerolled, what you took and how much of the suggested core you bought. If the scanner and League disagree on a pick, the report says so. This requires the client to supply a game ID and account during play. Previous matches have no offer log.
- **Draft score and habits.** Each reviewed match gets a draft score, where 100 means you always took the strongest card shown. **History → Insights** follows it over time, with how often you took the strongest card and used your free rerolls. It judges win rate only, so a card that completed your build or a pair can score lower and still be right. **Does the advice work for you?** compares your win rate in matches where you took the strongest card at least three times in four with the rest. It gives no answer below 20 matches of each kind, and says when the difference could be luck.
- **Practice.** **History → Practice** replays offers from your own games, then makes up new ones from this patch's numbers. Pick the card with the highest win rate and see the ranks.
- **Heal relic timers on the minimap.** A countdown sits on each relic that's down; relics that are up keep the game's own "+" icon.
  - First spawns come from the game clock (1:45 outer, 2:30 inner).
  - Pickups are detected from the minimap. The "+" disappears when the heal lands, which is when the 90 s respawn starts. When a champion icon hides the relic, the timer is worked out from when the icon reached it, and the delay is learned from your own games.
  - Holding **Tab** syncs all four timers from the game's own scoreboard.
  - A timer that could be a few seconds out shows **~**, and one too uncertain to count down shows **?**. Holding Tab makes it exact again.
  - Timers turn yellow for their last 10 seconds. **Alt+1–4** marks a relic taken by hand (press again within 3 s to undo).
- **Both teams.** While a match loads, a card on the loading screen and the companion show your chance to win going by the ten champions, the damage mix of each team and what to look out for. The chance comes from [ARAMMeta's](https://arammeta.com) model of champions, damage and roles. On matches it hadn't seen, its percentages were right to within half a point on average, but it only names the winner 58% of the time and knows nothing about the players. During play, Live compares everyone's items in gold, with levels, scores and respawn times.
- **Push or back off.** A strip at the top of the game appears when one side has at least two more players alive for six seconds or more, with the next structure in the way. It hides while you choose a card or hold the scoreboard. It also counts down until a destroyed inhibitor is back: five minutes at first, then whatever the first one of the match really took.
- **Voice callouts** (off by default). Says which card to take, when to push or back off, and when relics, inhibitors or your next item are ready, with the voices built into Windows. Choose topics, voice, volume and speed under **Settings → Voice**.
- **Page for OBS** (off by default). The overlay is hidden from screen capture, so **Settings → Streaming** offers a browser source with your champion, picks, draft score and the current offer. It's served to your own PC only and has no player names.
- **Cards in other languages.** Card titles are read in the language League is set to: Czech, German, Greek, Spanish, French, Hungarian, Italian, Japanese, Korean, Polish, Portuguese, Romanian, Russian, Turkish, Vietnamese and Chinese. Windows needs that language added to read it well. Without it, languages with Latin letters are read as English: on drawn titles that found about 98–99% of the German, French, Spanish, Italian, Portuguese and Romanian cards, 85–93% of the Czech, Hungarian, Polish and Turkish ones and about half of the Vietnamese ones. The others need the language in Windows and haven't been tried yet. Everything the app shows stays in English.
- **Champ select.** The companion window opens with your pick, bench and team, each with a tier and win rate. The bench shows the win-rate gap against your pick; you swap with one click, and you can reroll from there. When a teammate offers a swap, the window compares both champions on your own record and mastery, with **Accept** and **Decline**. You can also ask for a swap.
  - Your builds are imported as `[Mayhem]` item sets and placed first. Each page opens with a Start row (what your starting gold buys towards the first item, plus a Refillable Potion if 150g is spare) and then walks through the build as numbered buy steps: an item's components (dearest first), then the item, with boots second. Choose one page per build style or all builds on one page in **Settings**. Recognised tool builds for your current champion (Blitz, Porofessor, Mobalytics, U.GG, OP.GG and others) can be replaced, including the loose build files some tools leave in the game's `Config` folder (those open ahead of every item set, for every champion); personal builds and builds for other champions or maps are kept.
  - Your summoner spells are set, keeping Flash on the key you already use.
- **Team-aware bench recommendations.** Bench picks are ordered by champion strength, teammate pairings and team make-up, using the weights ARAMMeta trained on Mayhem games. Your own results and mastery are added on top. Hover a pick to see the score and reasons. Points are in champion win-rate terms, not a predicted chance of winning the game. Champion win rates remain visible separately.
- **Bench modes.** Balanced lets you weight champion strength, team fit and your own history and mastery. Meta, Team and Personal focus on those signals individually. Challenges prefers unfinished champion goals. Fun favours starred champions and saved presets. Use the minimum games filter in Champions or Augments to hide small samples.
- **Post-game reports.** Select **Last match** on Home, or any game in **History**, after it syncs. Reports compare your damage per minute with up to ten earlier matches on the same champion, show final items and augments, and highlight pairs. **Item timeline** shows observed inventory changes. Like the offers and personal goal, it requires the service to be running in game and the League client to supply the match ID. Older games still show the statistics available in history.
- **Fight review.** While the app runs in game, it keeps a small log of every kill, turret and inhibitor. The match report then draws the fights on a timeline and lists your costliest deaths, ranked by what your team lost before you were back, less what it gained. Each death shows what stood out: dying first, being outnumbered, going from healthy to dead within three seconds, unspent gold, or a gap in items or levels. **History → Insights** adds them up across matches. It describes what happened and can't say what caused it. Kills within 12 seconds of each other count as one fight. Matches played without the app have no fight log.
- **Personal match history.** The **History** tab imports your recent Mayhem matches from the running League client and keeps them locally, with results, KDA, champion damage, final items and augments. Filter by patch or outcome and search for a champion, item or augment. Select a match or a W/L tile in Recent form to open its report. **Insights** compares your champion, item and augment results for the same filters. Accounts are stored separately using an opaque account key; no other players' names or accounts are saved. The fight log keeps the others only as a champion and a side. The app checks the latest 40 matches on connection and about once a minute while outside a game or champion select, and retries incomplete results. Saved history accumulates across sessions and remains available offline. **Highlights** pick out what tends to go well for you: how you do against everyone's win rate on the same champions, your strongest and weakest champion classes, build styles and augment types, standout augments, game length, deaths and streaks. A highlight appears only once a pattern has enough games behind it, and small records are pulled toward your average. Small personal samples describe your results and do not establish an item's or augment's independent effect.
- **Challenge tracker.** **Closest** ranks goals by progress within their current tier. Select an ARAM category to see what contributes to ARAM God, or browse **All ARAM**, **By champion**, **Any mode** and **Titles**. Search for a challenge and open its champion checklist to find outstanding picks.
- **Champion goals in Live.** Your pick and the bench show open goals. Hover a bench champion to preview their progress without swapping. Select a goal card or use the dropdown to compare that goal across champions. The Challenges ranking prioritises eligible champions with that goal open. Choose **All champion goals** to clear the focus. Turn this off in **Settings**. Mayhem games count toward the ARAM challenges. Progress is read from the League client after each game and about every 10 minutes, and saved locally so it stays visible offline.
- **Patch-change summaries.** The **Patch** tab compares champions, augments and items with the previous patch, showing rising and falling win rates, percentage-point changes, and sample sizes. These are observed statistical trends, rather than a list of balance edits.
- **Champion pages.**
  - **Balance changes:** ARAM and Mayhem balance changes appear as green (buff) and red (nerf) chips, combined the way the game applies them, with Mayhem's ability changes on hover.
  - **Builds:** switch between build styles. Each win rate is coloured against the champion's average, with tags for the highest win rate and the most played.
  - **Augments:** the best and worst of each rarity side by side, for any round, and every augment is one click away.
- **Augment tier list** on shelves from S+ to F, with cards framed in their rarity as they are in game. Select one to see which champions it's best and worst on.
- **Remembers its place.** The companion reopens on the same monitor, position and size as last time.

## Build lab

- **Odds** shows your chance of being offered the target augments selected in Planner. It follows the game's rules: three cards of one rarity per round, one reroll per card, and no card shown twice. Rarity odds come from ARAMKit and depend on the round before; mid-game, set the rarities you've already had. Choose one to four rounds, how many rerolls you'd spend in each, and edit the pool to exclude cards. The table compares your chances with and without rerolls. Every card of a rarity is assumed equally likely, and champion pools may be incomplete.
- **Proven builds to compare** in Planner shows champion cores ordered by your items, then by augments that need one of them. Costs credit owned components once across the core. Listed stat changes compare a replacement core against the whole draft. **Use these items** leaves saved presets untouched until saved. Live shows up to two alternatives, F8 one.
- **Interaction notes** in Planner and badges connect catalogue pairs and possible description-based triggers into chains. A chain includes indirect links, with no guaranteed proc or bonus. Trigger hints cover selected champions. Compact badges still hide notes.
- In **Lab → Planner**, choose a champion or role, up to six items and four augments. Compare item costs, listed stats and individual augment samples. Estimates exclude item passives, purchase restrictions and ability scaling. Individual win rates cannot predict the win rate of a combination.
- Save a named preset, edit a build saved from Live, or track a set across champions. **Copy code** creates a portable `MAY1-` code. **Presets → Open code** checks it against the current patch and opens a draft. Saving with an existing name replaces that preset.
- **Collection** tracks cards, pairs and milestones in your local history. A jackpot means you completed at least two catalogued pairs in one game. It is a personal milestone with no in-game bonus. One-time discoveries count appearances in your own matches.
- **Records** shows champion bests and summaries for all matches, the last 7 or 30 days, or a session. A gap of more than 90 minutes ends a session. **Save image** in the lab or a match report writes an SVG card to `%LOCALAPPDATA%\AramOverlay\cards`. Nothing is uploaded.
- Reports can show changes between challenge snapshots when a single newly imported match is the latest game and the snapshots are recent. These differences can include delayed updates from the client.

## Install

1. Download `mayhem-companion.exe` from the [latest release](https://github.com/TommoDotCommo/mayhem-companion/releases/latest).
2. Put it in a folder of its own and run it. It starts a small background service (tray icon) and opens the companion window.
3. Set League to **Borderless** or **Windowed**. Nothing can draw over exclusive Fullscreen.

**Windows Defender / SmartScreen.** The exe isn't code-signed yet. Defender's machine-learning scanner has flagged earlier builds as `Trojan:Win32/Bearfoos.A!ml`. That's a false positive that unsigned apps capturing the screen and registering hotkeys often get. Each release lists the file's SHA-256 so you can check your download. You can also build it yourself from this source (see below). If Defender quarantines it, you decide whether to allow it; reports go to [Microsoft's false-positive form](https://www.microsoft.com/en-us/wdsi/filesubmission).

## Playing on another monitor

The overlay follows the League game window independently of the companion. Card detection, click matching, the F8 panel and minimap timers use coordinates relative to the game. Moving, resizing or restoring the window updates the capture area. DXGI selects the display containing the game. A window spanning displays uses GDI. The layout preview uses the primary display size when no game window is available.

Turn on **Use it as a live dashboard** in Settings to follow the game and switch from Live to History after play. Leave the companion open on your preferred monitor. You can also pin the panel to a display while badges and timers follow League.

Choose Compact, Standard or Detailed badges and preview the visible lines in Settings. **Troubleshooting** walks through card reading when badges don't appear. If cards look wrong, rescan while they are visible. Correct picks in Live after the cards close. Diagnostic screenshots may include names and chat. Review them before sharing.

## Dormant mode

Close the companion window to leave just the tray service running. Hover over the tray icon or right-click it to see the current state.

| Tray icon | Status | What happens |
| --- | --- | --- |
| Blue moon | Dormant · Waiting for League | Windows notifies the service when League creates its lockfile. If folder notifications are unavailable, the service retries periodically. |
| Blue moon | Dormant · Waiting for Mayhem | The client is connected. Match history and challenges can still sync. |
| Pink M | Active · ARAM Mayhem | Champion select or a Mayhem game is active. Game hotkeys and overlay rendering are enabled. |

Between games the service releases its screen capture, OCR engine, overlay windows and graphics resources. It stops the overlay timers and unloads cached game data from memory. **F7**, the quit shortcut and scheduled app update checks still work. Opening the companion uses additional memory until you close it.

Right-click the tray icon for service memory and average CPU usage since launch. **Pause until next game** resumes when a new game starts. **Sleep until I resume** waits for **Resume now**. In Settings, adjust the scan interval with Eco, Balanced or Responsive, enable Eco on battery, release unused memory after games or disable dormant update checks.

## Default hotkeys

| | |
| --- | --- |
| **F7** | show or hide the companion (starts it if it's closed) |
| **F8** | in-game panel |
| **Ctrl+Shift+F8** | quit everything |
| **F9** | in game: save a diagnostic screenshot of this moment (see Settings) |
| **F10** | rescan visible augment cards |
| **Tab** (held) | syncs the relic timers from the scoreboard |
| **Alt+1–4** | relic taken: blue inner, blue outer, red outer, red inner |
| Tray icon | left-click opens the companion; right-click offers *Start with Windows* and *Quit* |

Open **Settings** to customise hotkeys, keep the companion open while playing, choose how item builds are grouped, and control automatic updates. Changes save immediately and apply to the running service; changing build settings in champion select reimports your builds.

App updates are checked on startup and every six hours by default. The app downloads the latest stable GitHub release and verifies its SHA-256 digest. A downloaded update installs by itself while League and the companion window are closed, when Windows starts the app, or when you press **Update** in the top bar. The previous executable is kept as `.previous`; installation errors are recorded in `%LOCALAPPDATA%\AramOverlay\updates\install-error.txt`. Updates require a writable app folder. Use **Check for app updates** for a manual check.

ARAM data refreshes automatically every 12 hours while the companion window stays open, including new data published during the same patch. **Refresh statistics now** forces a refresh. Both update options can be disabled independently, and cached data stays available when offline.

Settings live in `%LOCALAPPDATA%\AramOverlay\config.json` (created on first run). The log is `overlay.log` in the same folder. Personal match history lives in the `history` subfolder.

## Privacy and fair play

- Everything runs on your PC. It reads the League client's local API (champ select, item sets, your match history and challenge progress), the game's local Live Client Data API (level, abilities, gold, visible champions and inventories, game clock), and small parts of your screen: card titles and shard values, the minimap's relic area, and the scoreboard's relic timers while Tab is held. Screen captures are processed in memory with Windows' built-in text recognition and never sent anywhere. They are only saved if you press **F9** in a game or turn on **Save one whenever badges appear** under Troubleshooting in Settings (off by default): that keeps full-screen screenshots, chat and player names included, in the `diagnostics` folder on your PC so you can zip them up for a bug report yourself. **Record my matches** (also off by default) keeps the newest five matches in the `recordings` folder: the live game data with players renamed, and the parts of the screen the app reads, which can include names and chat.
- Personal results are stored locally and never uploaded. Account identifiers are hashed before storage, and names and other players' results are discarded. Offer history stores card IDs, ratings and inferred selections locally. Click coordinates are discarded. Stars and manually saved builds are preferences shared across accounts on this PC. Saved builds contain champion and item IDs only.
- Network requests download public statistics from arammeta.com, ARAMKit, Data Dragon and the League of Legends Wiki, card names in other languages from CommunityDragon, and app release metadata and updates from GitHub.
- It doesn't read game memory, automate input, or show anything about enemies that the game itself doesn't show you. Relic timers are neutral objectives the game already displays on the scoreboard.

## Data and credits

- Augment, champion and build statistics: [arammeta.com](https://arammeta.com) ([source, MIT](https://github.com/Lanternko/ARAM-Mayhem-Database)), built from about 800k Mayhem games per patch.
- [ARAMKit](https://aramkit.com/en-US) supplies optional skill priorities and a second all-round win rate for some augments. Enabled by default in **Settings**. The app requests your current champion's public page, caches it for at least 12 hours and uses only matching patches. The URL includes the champion. Coverage depends on which rows the page exposes. The next skill option uses the priority order and standard rank limits where supported. The second rate stays separate from the ARAMMeta tiers. It also supplies the published augment rarity odds: one page, cached for at least 12 hours, with a built-in copy when it's off or unreachable. Champion pages link to its high-bracket statistics, which it publishes only on its own site.
- Titles are set in [Chakra Petch](https://github.com/m4rc1e/Chakra-Petch) by Cadson Demak, under the [SIL Open Font License](assets/fonts/OFL.txt).
- Item data and images: Riot's [Data Dragon](https://developer.riotgames.com/docs/lol#data-dragon).
- ARAM and Mayhem balance changes: the [League of Legends Wiki](https://wiki.leagueoflegends.com/en-us/ARAM:_Mayhem) (`Module:ChampionData` and the ARAM: Mayhem page), licensed [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/).

## How the tiers work

Each augment's win rate on your champion is compared with that champion's average. A small sample says little, so each rating starts from what the augment does on every other champion, adjusted for how often it's taken on yours, and moves toward your champion's own result as its games add up (960 games count for half). Rounds mostly differ by luck, so one round needs about 6,000 games to move that far from the overall result. The site tops up thin rounds with older games; those are counted at their real size. The shown win rate is the adjusted number, and the rank orders augments by it.

On patch 16.24 samples held back from it, this cut the typical error from 1.3 to 0.9 points, and from 2.6 to 1.9 for augments with around 40 games a round. Without that data (first run offline) ratings are pulled toward the champion's average instead (`smoothing_games`, 300).

Cut-offs: S+ ≥ +3.5%, S ≥ +2%, A ≥ +0.8%, B ≥ −1%, C ≥ −2.5%, D ≥ −4%, and F below that. Champions use the same idea against 50%.

**Build fit** scores your items by their actual stats (Data Dragon). Before you've bought anything it uses your champion's most common build. It is used to grade stat shards. Those grades and the synergy notes are heuristics. They do not change the displayed augment win rates.

## Architecture

```
mayhem-companion.exe  (service, dormant between games)
├─ lcu       League client: lockfile auth + WAMP websocket events (no polling)
├─ engine    champ select → item sets + spells; in game: live API once a second
├─ scan      DXGI desktop duplication → Windows.Media.Ocr → fuzzy name match
│            (newest frame stays on the GPU; only the needed strip is copied back;
│             unchanged desktop or unchanged strip = no copy / no OCR; GDI fallback)
├─ relics    minimap watch (10 Hz, ~250 px square) + scoreboard sync while Tab is held
├─ board     item gold, deaths, inhibitors and push calls from each live reading
├─ overlay   layered Win32 windows drawn with Direct2D/DirectWrite;
│            click-through, never focused, hidden from capture, no render loop
├─ voice     Windows speech on a thread of its own
├─ stream    optional page for OBS on 127.0.0.1
└─ ipc       127.0.0.1 JSON lines → companion

mayhem-companion.exe --companion  (egui, GPU-rendered; repaints only on change)
   Opens for champ select; optionally stays open during games (Settings).
```

**Measured** (2560×1440):

| | |
| --- | --- |
| First sweep to find the cards | 145 ms, once per resolution |
| Strip scan with OCR | 8 ms |
| Strip copy + fingerprint (screen changed, no OCR) | 0.16 ms (GDI: 7 ms) |
| Desktop unchanged | 0.004 ms |
| Service RAM | ~65 MB in game |
| Companion RAM | ~100 MB while open; it closes when the game starts |

## Build from source

To regenerate the Windows icon and companion PNG, run `cargo run --locked --example make_icon` from the repository root. The generated assets are checked in.

On Windows, with [Rust](https://rustup.rs):

    cargo build --release
    # target\release\mayhem-companion.exe

From WSL or Linux, with `rustup target add x86_64-pc-windows-gnu` and mingw-w64 installed:

    cargo build --release --target x86_64-pc-windows-gnu

Tests: `cargo test` on Windows, or `cargo test --lib` for the portable parts on Linux. GitHub runs them all on every push to `main` and on pull requests.

`tests/matches` plays whole made-up matches through the real app: champion select, cards, the minimap and the scoreboard are drawn or written by the test, the statistics are invented, and every decision is compared with a saved list in `tests/matches/expected`. After an intended change, read the differences the test prints and copy the new lists over from `target/<target>/<profile>/matches`.

Releases are built and published locally, never by GitHub. On Windows, run `cargo test --locked` and `cargo build --release --locked`. From WSL, compile the Windows test executables with `cargo test --target x86_64-pc-windows-gnu --no-run --locked`, run the three test executables it lists on Windows, then build with `cargo build --release --target x86_64-pc-windows-gnu --locked`. Bump the version in Cargo.toml, Cargo.lock and the Windows resources, prepare notes under `docs/releases/`, commit, push, and tag the release. Create the GitHub release as a draft, upload the local executable and its SHA-256 file, verify the downloads, then publish the draft. Debug tools: `--demo <Champion> [round]` (fake champ select), `--scan <Champion>` (one screen sweep, logged), `--render <in.png> <out.png> <Champion>` (draws the overlay onto a screenshot), `--replay <file.rec>` (runs the real engine and scanner over a recorded match in a folder of its own, faster than real time, then lists every decision that differs from the match in a `.txt` next to it), and `--balance` (logs balance data). Set the `ARAM_DEBUG` environment variable for debug logging, plus pictures of what the relic watch saw.

## Licence

[MIT](LICENSE).
