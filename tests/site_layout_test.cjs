// Run from the repo root with playwright-core and Chrome. All requests stay local.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {chromium} = require('playwright-core');

const base = 'https://install.airframes.sh/';
const sizes = [[320, 640], [390, 844], [844, 390], [1024, 768], [1638, 995], [2048, 1244]];

async function measure(page, active) {
  for (const [width, height] of sizes) {
    await page.setViewportSize({width, height});
    const layout = await page.evaluate(async () => {
      await document.fonts.ready;
      const root = document.documentElement;
      const shown = [...document.querySelectorAll('.recordings figure')]
        .filter(f => f.getClientRects().length);
      const players = shown.map(f => {
        const player = f.querySelector('video').hidden ? f.querySelector('.clip-cover') : f.querySelector('video');
        const box = player.getBoundingClientRect();
        return {id:f.id, fits:box.left >= -1 && box.right <= root.clientWidth + 1 &&
          box.width > 0 && Math.abs(box.height - box.width * 9 / 16) < 1};
      });
      return {overflow:root.scrollWidth - root.clientWidth, players};
    });
    assert.deepEqual(layout, {overflow:0, players:active ? [{id:active, fits:true}] : []},
      [width, height, active || 'closed', JSON.stringify(layout)].join(' '));
  }
}

(async () => {
  const browser = await chromium.launch({channel:'chrome'});
  try {
    const page = await browser.newPage({reducedMotion:'reduce'});
    const media = [];
    await page.route('**/*', route => {
      const url = new URL(route.request().url());
      const name = url.pathname.slice(1) || 'index.html';
      if (url.origin !== new URL(base).origin || !/^(?:[\w-]+\/)?[\w.-]+$/.test(name)) return route.abort();
      if (name.startsWith('media/')) media.push(name);
      return route.fulfill({path:name});
    });
    await page.goto(base);
    await measure(page);
    assert.deepEqual(media, []);
    for (const id of ['startup', 'walkthrough']) {
      await page.goto(base + '#' + id);
      const clip = page.locator('#' + id);
      await clip.locator('.clip-cover').waitFor();
      await measure(page, id);
      await clip.locator('.clip-cover').click();
      await clip.locator('video').waitFor();
      await measure(page, id);
      await clip.locator('a[href="#recordings"]').click();
      await measure(page);
    }
    // Simulate a cached stylesheet from before recording support. Even
    // without the figure positioning rules, a closed player takes no space.
    const css = readFileSync('style.css', 'utf8');
    const start = css.indexOf('.clips, .recordings');
    const end = css.indexOf(':is(.planner, .catalog, .tools)', start);
    assert.ok(start > 0 && end > start);
    await page.route('**/style.css*', route => route.fulfill({
      contentType:'text/css', body:css.slice(0, start) + css.slice(end)
    }));
    await page.goto(base + '?old-style');
    await measure(page);
    console.log('Closed, linked and playing recordings fit all six viewports. Stale CSS passed.');
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
