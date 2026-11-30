// Cloudflare Web Analytics, installed manually (the dashboard's "Enable with JS
// Snippet installation" mode). This module is the only place that knows the
// site token and the beacon's origins: every page template appends
// CF_BEACON_TAG, and every CSP allows exactly CF_BEACON_SCRIPT_ORIGIN (script)
// and CF_BEACON_REPORT_ORIGIN (the POST to /cdn-cgi/rum).
// https://developers.cloudflare.com/web-analytics/faq/ (CSP, manual setup)
//
// The token is a public site tag, not a secret: it is in every page's HTML.
// No SRI: Cloudflare does not version-pin beacon.min.js for manual installs.

export const CF_BEACON_TOKEN = '42a1bc0ae64842979b84790c7e0df386';
export const CF_BEACON_SCRIPT_ORIGIN = 'https://static.cloudflareinsights.com';
export const CF_BEACON_REPORT_ORIGIN = 'https://cloudflareinsights.com';
export const CF_BEACON_SRC = `${CF_BEACON_SCRIPT_ORIGIN}/beacon.min.js`;

/** The beacon <script>. type="module" keeps it out of legacy browsers and defers it. */
export const CF_BEACON_TAG = `<script type="module" src="${CF_BEACON_SRC}" data-cf-beacon='${JSON.stringify({ token: CF_BEACON_TOKEN })}'></script>`;

const BODY_CLOSE = /<\/body>(?![\s\S]*<\/body>)/i;

/** Insert the beacon right before the last </body>. Idempotent; throws on HTML without </body>. */
export function injectBeacon(html) {
  if (html.includes(CF_BEACON_SRC)) return html;
  if (!BODY_CLOSE.test(html)) throw new Error('injectBeacon: no </body> to insert the analytics beacon before');
  return html.replace(BODY_CLOSE, `${CF_BEACON_TAG}\n</body>`);
}
