import type { APIRoute } from 'astro';
import archivo from '@fontsource-variable/archivo/LICENSE?raw';
import martian from '@fontsource-variable/martian-mono/LICENSE?raw';
// The licenses of the fonts have to come with them.
export const GET: APIRoute = () => new Response(`Archivo\n\n${archivo}\n\nMartian Mono\n\n${martian}`, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
