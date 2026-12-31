import type { APIRoute } from 'astro';
import cascadia from '@fontsource-variable/cascadia-mono/LICENSE?raw';
import selawik from '@fontsource/selawik/LICENSE?raw';
// The licenses of the fonts have to come with them.
export const GET: APIRoute = () => new Response(`Selawik\n\n${selawik}\n\nCascadia Mono\n\n${cascadia}`, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
