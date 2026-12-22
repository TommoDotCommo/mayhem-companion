// Passes sealed messages between the members of a League party. It keeps nothing and can't read them.
import { DurableObject } from "cloudflare:workers";

const MEMBERS = 10; // five players, and room for reconnects
const BYTES = 4096;
const BURST = 30; // messages in ten seconds

export default {
  async fetch(request, env) {
    const room = new URL(request.url).pathname.match(/^\/room\/([0-9a-f]{32})$/)?.[1];
    if (!room) return new Response("Mayhem Companion party relay", { status: 404 });
    if (request.headers.get("Upgrade")?.toLowerCase() !== "websocket") return new Response("Expected a websocket", { status: 426 });
    return env.ROOMS.get(env.ROOMS.idFromName(room)).fetch(request);
  },
};

export class Room extends DurableObject {
  recent = new Map();

  constructor(ctx, env) {
    super(ctx, env);
    // answered without waking the room
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  async fetch() {
    if (this.ctx.getWebSockets().length >= MEMBERS) return new Response("Room is full", { status: 429 });
    const { 0: client, 1: server } = new WebSocketPair();
    this.ctx.acceptWebSocket(server);
    this.others(server, "join");
    return new Response(null, { status: 101, webSocket: client });
  }

  others(from, data) {
    for (const ws of this.ctx.getWebSockets()) {
      if (ws === from) continue;
      try {
        ws.send(data);
      } catch {} // closing
    }
  }

  webSocketMessage(ws, data) {
    if (typeof data === "string" || data.byteLength > BYTES) return ws.close(1009, "Not allowed");
    const now = Date.now();
    const times = (this.recent.get(ws) ?? []).filter((t) => now - t < 10_000);
    times.push(now);
    this.recent.set(ws, times);
    if (times.length > BURST) return ws.close(1008, "Too many messages");
    this.others(ws, data);
  }

  webSocketClose(ws) {
    this.recent.delete(ws);
  }

  webSocketError(ws) {
    this.recent.delete(ws);
  }
}
