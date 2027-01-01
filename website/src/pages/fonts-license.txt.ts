import type { APIRoute } from 'astro';
import funnel from '@fontsource-variable/funnel-sans/LICENSE?raw';
import code from '@fontsource-variable/google-sans-code/LICENSE?raw';
// The licenses of the fonts have to come with them.
export const GET: APIRoute = () => new Response(`Funnel Display and Funnel Sans\n\n${funnel}\n\nGoogle Sans Code\n\n${code}`, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
