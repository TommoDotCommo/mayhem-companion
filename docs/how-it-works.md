# How it works

## Tiers and win rates

Each augment's win rate on your champion is compared with the champion's average on the same build. Two sources go into it.

**ARAMMeta** covers every champion and works on a first run. A small sample says little, so each rating starts from what the augment does on every other champion, adjusted for how often it's taken on yours. It moves towards your champion's own result as its games add up: 960 games count for half. Rounds mostly differ by luck, so one round needs about 6,000 games to move that far from the overall result. ARAMMeta tops up thin rounds with older games, and those are counted at their real size. The win rate you see is the adjusted number, and the rank orders augments by it.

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

Champions are rated the same way against 50%, with cut-offs of their own. With fewer than 500 games on this patch, as in its first hours, a champion gets a question mark instead of a letter. Both sets are in `config.json`.

**ARAMKit** has far more matches (about 15 times as many on 16.24) and splits them by build, so its results count for most of the rating where they're available. ARAMMeta's rating is the starting point, and 1,000 games on ARAMKit count for as much as that. A build starts from the card's result on all builds, and again 1,000 games on that build count for half. The two sites count different players, so their averages are lined up first.

The app works out how likely each build is from your items and what it expected before them, then rates each card for that mix. Not knowing the build makes a rating less certain, which the bars on the badge show.

To test this, ratings from patch 16.23 had to find the best of three cards on 16.24, for 30 champions:

| | Best card missed |
| --- | --- |
| Without ARAMKit | 21% |
| Before the first item | 12% |
| With one or two core items | 10% |
| If the build were known for certain | 9% |

ARAMKit's own results were the judge, which favours it. Some players also choose a build because of a card they were given, so part of a card's gain on a build can be the reason they went for it.

**Pairs of cards** come from ARAMKit too, which lists ten for each champion. Two cards often win a lot together only because both suit the same strong build, so the app first works out what the two should win on the builds people make with them, and counts what's left. Pairs under 1,000 games are left out: of 26 of those on 16.23, none was still listed on 16.24. The rest are pulled towards nothing, with 1,000 games counting for half, and differences under a point are dropped. If you have several cards that go with the same one, only the strongest pair counts, since they may well do the same for it.

For 16 champions on 16.24 that leaves 80 of 160 pairs: 74 better together, typically by 2.5 points, and 6 worse. Of the 90 it would have used on 16.23, 60 were still listed on 16.24, and 59 of those went the same way. Their size was off by 0.7 points on average, against 4.8 if pairs were ignored. The other 30 can't be checked, and neither can any pair that ARAMKit doesn't list.

**Skill orders** are ARAMKit's as well. It lists the five orders with the best results, so the one most people play can be missing, as for Ashe, Malphite and Maokai on 16.24. Its share and win rate are then worked out from what the other five leave over. Another order is suggested if at least 5% play it and it wins at least a point more, by clearly more than chance.

That was the case for 19 of 48 champions on 16.24. Differences between orders barely change from patch to patch: all 58 that were a point or more on 16.23 went the same way on 16.24. ARAMKit doesn't split orders by build, though. For each champion the app works out how much of the difference builds could make at most, and says so if that's a point or more, as it was for 8 of the 19. Nor can it tell whether better players choose that order.

**Shard grades** score your items by their listed stats. Before you've bought anything, they use your champion's most common build. Shard grades, and pair notes without points, are rules of thumb and never change a win rate.

**Downloads from ARAMKit** are two public files for each champion you play or look up, about a megabyte in all. They're boiled down to about 25 KB and only fetched again when ARAMKit has new results. A new patch is used once it has three million matches, and the one before until then. Skill orders and pairs come from the same files. The rarity odds come from one ARAMKit page, with a built-in copy for when it's unreachable.

## The parts

```
mayhem-companion.exe  (service, dormant between games)
├─ lcu       League client: lockfile auth + WAMP websocket events (no polling)
├─ engine    champ select → item sets + spells; in game: live API once a second
├─ scan      DXGI desktop duplication → Windows.Media.Ocr → fuzzy name match
│            (newest frame stays on the GPU; only the needed strip is copied back;
│             unchanged desktop or unchanged strip = no copy / no OCR; GDI fallback)
├─ builds    ARAMKit's results per build, which build your items point to, and the ratings for it
├─ relics    minimap watch (10 Hz, ~250 px square) + scoreboard sync while Tab is held
├─ board     item gold, deaths, inhibitors and push calls from each live reading
├─ overlay   layered Win32 windows drawn with Direct2D/DirectWrite;
│            click-through, never focused, hidden from capture; redrawn on change,
│            or while something on a badge moves
├─ voice     Windows speech on a thread of its own
├─ stream    optional page for OBS on 127.0.0.1
└─ ipc       127.0.0.1 JSON lines → companion

mayhem-companion.exe --companion  (egui, GPU-rendered; repaints on change, or
   while something in view moves and the window is in front)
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
| Badges on screen, while something on them moves | up to 3% of one processor core |
| Memory, service | about 70 MB in a match |
| Memory, companion window | about 100 MB while open, plus up to 15 MB for champion artwork |

The tray menu shows the service's memory and average CPU use since it started.
