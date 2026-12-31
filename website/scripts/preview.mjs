// Serves dist/ in the foreground: Astro's own command may detach where an agent runs it.
import { preview } from 'astro';
const server = await preview({ server: { host: '127.0.0.1', port: 4331 } });
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, async () => { await server.stop(); process.exit(0); });
