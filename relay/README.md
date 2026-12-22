# Party relay

A small Cloudflare Worker that passes messages between friends who turned on **Share augments with my party**. Each League party gets its own room, named by a hash of the party's id. Messages are sealed on the players' PCs, so the relay can't read them, and it stores nothing.

- Run it locally: `npx wrangler dev --port 8787`, then `RELAY_URL=ws://127.0.0.1:8787 cargo test --lib squad`.
- Host it: `npx wrangler deploy`, then put the `wss://` address in `RELAY` in `src/squad.rs`, or in **Settings > In game > Party server**.

The setting stays hidden in the app until `RELAY` is set, or `share_with_party` or `party_server` is set in config.json. Text for the main README once it's live:

- **Party sharing.** Turn on **Share augments with my party** under **Settings → In game**. Friends in your League party who turn it on too appear in the Live tab and the in-game panel with their champion, current offer and picks. It's off by default, and there's nothing to type: the room comes from the League party itself, and solo players never connect. Offers and picks are encrypted on your PC with a key made from the party's id, and no names are sent. The relay that passes them on ([`relay/`](relay/README.md)) can't read or keep them, but like any server it sees your IP address. Anyone who knows the party's id could work out the key.
