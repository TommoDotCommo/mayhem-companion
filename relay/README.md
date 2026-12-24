# Party relay

A small Cloudflare Worker that passes messages between friends who turned on **Share augments with my party**. Each League party gets its own room, named by a hash of the party's id. Messages are sealed on the players' PCs, so the relay can't read them, and it stores nothing.

It isn't running anywhere yet, so the setting is hidden in the app until `RELAY` is set in `src/squad.rs`, or `share_with_party` or `party_server` in `config.json`.

## Try it on your PC

    npx wrangler dev --port 8787

Then, in the main folder:

    RELAY_URL=ws://127.0.0.1:8787 cargo test --lib squad

## Put it online

    npx wrangler deploy

Put the `wss://` address in `RELAY` in `src/squad.rs`, or in **Settings → In game → Party server**.

Once it's live, add this to `docs/guide.md`. The privacy sections there and in the main README say your picks are never uploaded, so they need the exception too.

```md
**Party sharing.** Turn on **Share augments with my party** under **Settings → In game**. Friends in
your League party who turn it on too appear in Live and the F8 panel with their champion, current
offer and picks. It's off by default, and there's nothing to type: the room comes from the League
party itself, and solo players never connect. Offers and picks are encrypted on your PC with a key
made from the party's id, and no names are sent. The [relay](../relay/README.md) that passes them on
can't read or keep them, but like any server it sees your IP address. Anyone who knows the party's
id could work out the key.
```
