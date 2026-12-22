# Party relay

A small Cloudflare Worker that passes messages between friends who turned on **Share augments with my party**. Each League party gets its own room, named by a hash of the party's id. Messages are sealed on the players' PCs, so the relay can't read them, and it stores nothing.

- Run it locally: `npx wrangler dev --port 8787`, then `RELAY_URL=ws://127.0.0.1:8787 cargo test --lib squad`.
- Host it: `npx wrangler deploy`, then put the `wss://` address in `RELAY` in `src/squad.rs`, or in **Settings > In game > Party server**.
