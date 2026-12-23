# How it works

## Tiers and win rates

Each augment's win rate on your champion is compared with that champion's average. A small sample says little, so each rating starts from what the augment does on every other champion, adjusted for how often it's taken on yours. It moves towards your champion's own result as its games add up: 960 games count for half. Rounds mostly differ by luck, so one round needs about 6,000 games to move that far from the overall result. ARAMMeta tops up thin rounds with older games, and those are counted at their real size. The win rate you see is the adjusted number, and the rank orders augments by it.

On patch 16.24 samples held back from it, this cut the typical error from 1.3 to 0.9 points, and from 2.6 to 1.9 for augments with around 40 games a round. Without that data, on a first run offline, ratings are pulled towards the champion's average instead (`smoothing_games`, 300).

| Tier | Points above or below the champion's average |
| --- | --- |
| S+ | +3.5 or more |
| S | +2 |
| A | +0.8 |
| B | −1 |
| C | −2.5 |
| D | −4 |
| F | below that |

Champions are rated the same way against 50%, with cut-offs of their own. Both sets are in `config.json`.

**Shard grades** score your items by their listed stats. Before you've bought anything, they use your champion's most common build. Shard grades and pair notes are rules of thumb and never change a win rate.

**ARAMKit** adds an optional skill order and a second win rate for some augments, kept apart from the tiers. The app asks for your current champion's public page, keeps it for at least 12 hours, and only uses it if it's for the same patch. The rarity odds come from one ARAMKit page, with a built-in copy for when that's off or unreachable.

## The parts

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

## What it costs to run

Measured at 2560×1440:

| | |
| --- | --- |
| First sweep to find the cards | 145 ms, once per resolution |
| Reading the card titles | 8 ms |
| Checking a changed screen without reading it | 0.16 ms (GDI: 7 ms) |
| Checking an unchanged screen | 0.004 ms |
| Memory, service | about 65 MB in a match |
| Memory, companion window | about 100 MB while open |

The tray menu shows the service's memory and average CPU use since it started.
