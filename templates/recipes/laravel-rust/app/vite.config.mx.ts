// Vite settings for the mx dev container. Used only by the container's dev
// entrypoint (`vp dev --config vite.config.mx.ts`); `laravel dev`, `npm run dev`
// and `npm run build` keep using vite.config.ts untouched.
//
// Inside the container Vite has to listen on every interface, and the browser
// reaches it through the mx router on its own hostname (MX_VITE_ORIGIN, set in
// docker/compose) rather than on localhost:5173. The Laravel Vite plugin writes
// that address to public/hot, which is where the page's script tags come from.
import base from './vite.config';

const origin = new URL(process.env.MX_VITE_ORIGIN ?? 'http://localhost:5173');
const secure = origin.protocol === 'https:';

export default {
    ...base,
    server: {
        ...base.server,
        host: '0.0.0.0',
        port: 5173,
        strictPort: true,
        allowedHosts: [origin.hostname],
        hmr: {
            protocol: secure ? 'wss' : 'ws',
            host: origin.hostname,
            clientPort: Number(origin.port) || (secure ? 443 : 80),
        },
    },
};
