![The name Mayhaps in shaggy purple fur on yellow. Its m has googly eyes, one half closed and one wide open. A label stuck on it says: Your ARAM: Mayhem sidekick](docs/pictures/mayhaps.webp)

# Mayhaps

A companion app for **ARAM: Mayhem** in League of Legends. When your augment cards come up, each one gets its tier, win rate and rank for your champion and the build you're playing, and a plain answer: take it, reroll it or skip it.

![Three augment cards with a badge above each. The middle one is yellow and says Take, 10.5 points ahead: S+ tier, 60.5% win rate for round 3 with an AP build, 1st of 72, and the furry m on it has its hair on fire. The other two say Skip, and the m on the worse one is half asleep.](docs/pictures/badges.webp)

## Get it

**[Download the latest version](https://github.com/TommoDotCommo/mayhem-companion/releases/latest)** for Windows. It's one 13 MB file with nothing to install. Mayhaps used to be called Mayhem Companion, and the file still is.

1. Put `mayhem-companion.exe` in a folder of its own and run it.
2. The first start checks that everything works. League has to be in **Borderless** or **Windowed** mode, because nothing can draw over Fullscreen.
3. Play. The app wakes up for champion select and goes back to sleep after the match.

Windows may warn you about it, because the app isn't code-signed yet. [What to do about that](docs/guide.md#if-windows-warns-you).

## Every card and champion gets a letter

It goes by win rate, and the better it is, the more goes on. Cards are compared with your champion's average on that build, and champions with 50%. [Where the numbers come from](docs/how-it-works.md#tiers-and-win-rates).

![Seven steps from F up to S+, with a furry m on each. It's grey and half asleep on F and opens one eye in the middle. Its hair stands up on A, there's lightning around it on S, and on S+ its hair is on fire. Under the letters it says Int, Grief, Mid, Fine, Solid, Cracked and Broken.](docs/pictures/tiers.webp)

## In champion select

Your pick, the bench and your team, each with a tier and win rate. A green number means a champion on the bench is a better fit than your pick, and one click swaps. Your builds go into the in-game shop and your summoner spells are set for you.

![Champion select: the bench on the left, the picked champion's builds on the right](docs/pictures/select.webp)

## In the match

Besides the card badges, the game shows:

- **Heal relic timers** on the minimap, read from the game itself.
- **Push or back off**, when one side is well ahead on players alive, and when a destroyed inhibitor is back.
- **Your next buy**, on a small card when you die. **F8** opens the whole panel.
- **Voice callouts**, if you turn them on.

Got a second monitor? Keep the window open there to see the offer, both teams and your picks.

![The Live page: the three cards on offer, a place for each round's pick, the next item to buy, and both teams compared by item gold](docs/pictures/live.webp)

## After the match

A report with every fight on a timeline, the deaths that cost your team the most, the cards you were offered and what you took. **Share** makes a picture of it to paste into Discord. Over time, **Insights** shows what tends to work for you.

![A match report: the match list on the left, and one match with its result, damage, augments, items and the cards that were offered](docs/pictures/report.webp)

## Look anything up

Every champion and augment, with this patch's numbers. Press **Ctrl+K** to search, or **?** for every key.

| Champions | Augments |
| --- | --- |
| ![A champion page with its tier, win rate, builds, best items and skill order](docs/pictures/champion.webp) | ![The augment tier list, with one augment opened to show who it's best on](docs/pictures/augments.webp) |

There's also a challenge tracker, a build planner, card odds, offer practice, patch changes and a page for OBS. The [guide](docs/guide.md) covers all of it.

*The numbers in these pictures are from patch 16.24. The matches are made up.*

## Keys

| | |
| --- | --- |
| **F7** | open or close the window |
| **F8** | the panel in game |
| **F10** | read the cards again |
| **Tab** (held) | also sets the relic timers from the scoreboard |
| **Ctrl+Shift+F8** | quit |

Change them under **Settings → Shortcuts**. [All keys](docs/guide.md#keys)

## Privacy

- Everything runs on your PC. Your matches, picks and screen are never uploaded.
- It reads League's own local interfaces and small parts of the screen: the card titles, the minimap's relics and the scoreboard's relic timers.
- It doesn't read game memory or press anything in the match for you.
- It goes online for public statistics and app updates only. [The details](docs/guide.md#privacy)

## More

- [Guide](docs/guide.md): every feature, setting and key
- [How it works](docs/how-it-works.md): where the tiers come from, how cards are read, what it costs to run
- [Building and testing](docs/building.md)
- [Release notes](https://github.com/TommoDotCommo/mayhem-companion/releases)

## Credits

- Augment, champion and build statistics: [ARAMMeta](https://arammeta.com) ([source, MIT](https://github.com/Lanternko/ARAM-Mayhem-Database)), from several million Mayhem games a patch.
- Augment results for each build, pairs of cards, skill orders and rarity odds: [ARAMKit](https://aramkit.com/en-US).
- Items and images: Riot's [Data Dragon](https://developer.riotgames.com/docs/lol#data-dragon).
- Balance changes: the [League of Legends Wiki](https://wiki.leagueoflegends.com/en-us/ARAM:_Mayhem), [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/).
- Card names in other languages: [CommunityDragon](https://communitydragon.org).
- Text is set in [Bricolage Grotesque](https://github.com/ateliertriay/bricolage) by Mathieu Triay, [SIL Open Font License](assets/fonts/OFL.txt).

The code is under the [MIT licence](LICENSE).

Mayhaps isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
