const { chromium } = require('playwright');
(async () => {
  const d = process.argv[2];
  const b = await chromium.launch();
  let p = await b.newPage({ viewport: { width: 1280, height: 640 }, deviceScaleFactor: 1 });
  await p.goto('file://' + d + '/social.html'); await p.waitForTimeout(300);
  await p.screenshot({ path: d + '/out/social-preview.png' });
  p = await b.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
  await p.goto('file://' + d + '/terminal.html');
  await p.locator('body').screenshot({ path: d + '/out/demo-terminal.png', omitBackground: true });
  await b.close();
})();
