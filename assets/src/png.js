const { chromium } = require('playwright');
const fs = require('fs');
(async () => {
  const d = process.argv[2] + '/out/';
  const b = await chromium.launch();
  const p = await b.newPage({ deviceScaleFactor: 1 });
  const jobs = [['logo-mark.svg', 512, 512, 'logo-mark-512.png'], ['logo-mark.svg', 180, 180, 'apple-touch-icon.png'],
                ['logo-mark.svg', 32, 32, 'favicon-32.png'], ['logo.svg', 1200, null, 'logo-1200.png'], ['logo-dark.svg', 1200, null, 'logo-dark-1200.png']];
  for (const [src, w, h, out] of jobs) {
    const svg = fs.readFileSync(d + src, 'utf8');
    const m = svg.match(/viewBox="0 0 ([\d.]+) ([\d.]+)"/); const H = h || Math.round(w * m[2] / m[1]);
    await p.setViewportSize({ width: w, height: H });
    await p.setContent(`<html><body style="margin:0;background:transparent">${svg.replace(/width="[\d.]+" height="[\d.]+"/, `width="${w}" height="${H}"`)}</body></html>`);
    await p.locator('svg').screenshot({ path: d + out, omitBackground: true });
  }
  await b.close();
})();
