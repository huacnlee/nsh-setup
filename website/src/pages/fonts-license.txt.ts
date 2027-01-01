import type { APIRoute } from 'astro';
import geist from '@fontsource-variable/geist/LICENSE?raw';
import geistMono from '@fontsource-variable/geist-mono/LICENSE?raw';
// The licenses of the fonts have to come with them.
export const GET: APIRoute = () => new Response(`Geist\n\n${geist}\n\nGeist Mono\n\n${geistMono}`, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
