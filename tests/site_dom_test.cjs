// Run from the repository root with Node 24 and jsdom 29 available.
// Exercises the page with local data only. Never executes an installer command.
const {readFileSync} = require('node:fs');
const {JSDOM} = require('jsdom');
const assert = require('node:assert/strict');
const html = readFileSync('index.html', 'utf8');
const script = readFileSync('site.js', 'utf8');
const catalog = JSON.parse(readFileSync('catalog.json', 'utf8'));

async function run(offline) {
  const dom = new JSDOM(html, { runScripts: 'outside-only', url: 'https://install.airframes.sh/' });
  const {window} = dom;
  const get = s => window.document.querySelector(s);
  const all = s => [...window.document.querySelectorAll(s)];
  let clipboard = '';
  window.navigator.clipboard = { writeText: async value => { clipboard = value; } };
  window.fetch = async url => {
    assert.equal(url, 'catalog.json');
    if (offline) throw new Error('offline');
    return {ok: true, json: async () => catalog};
  };
  try {
    window.eval(script);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(get('.filters').hidden, offline);
    if (offline) {
      assert.ok(get('#clients a'));
      assert.ok(get('#feed-list').textContent.includes('Airframes'));
      assert.equal(get('#plan-actions').hidden, false);
      return;
    }
    const change = (selector, value, type = 'input') => {
      const control = get(selector);
      control.value = value;
      control.dispatchEvent(new window.Event(type, {bubbles: true}));
    };
    get('#status-tab').click();
    assert.equal(get('#status').hidden, false);
    change('#task', 'catalog check', 'change');
    get('#status .copy').click();
    assert.ok(clipboard.endsWith(' -s -- catalog check'));
    change('#task', 'reconfigure', 'change');
    assert.ok(get('#status code').textContent.endsWith(' -s -- reconfigure'));
    const command = () => get('#plan-command').textContent;
    assert.ok(command().endsWith("plan xng --modes '0=acars@131.55+131.725' --transport auto --feeds airframes"));
    change('.channels input', '131.55:');
    assert.equal(command(), '');
    change('.channels input', '131.55,131.550');
    assert.equal(command(), '');
    change('.channels input', '131.55, 131.725, 131.85');
    assert.ok(command().includes('acars@131.55+131.725+131.85'));
    change('.profile', 'acars@131.55+131.725:vdl2@136.975');
    assert.equal(all('.channels input').length, 2);
    assert.ok(command().includes('acars@131.55+131.725:vdl2@136.975'));
    change('.profile', 'adsb');
    assert.ok(!command().includes('airplanes-live'));
    get('#partner').click();
    assert.ok(command().includes('--feeds airframes,airplanes-live'));
    change('.profile', 'acars');
    assert.ok(!command().includes('airplanes-live'));
    change('.selector', 'R2.01');
    assert.ok(command().includes('R2.01=acars'));
    change('.selector', '0');
    get('#add-radio').click();
    assert.ok(command().includes(',1=vdl2'));
    change('.selector', '1');
    assert.ok(get('#plan-actions').hidden);
    assert.equal(command(), '');
    change('.selector', 'device$(exit 0)');
    assert.equal(command(), '');
    change('.selector', '00000001');
    change('.profile', 'ais:vdes');
    change('#uuid', 'not-a-uuid');
    assert.equal(command(), '');
    const uuid = '12345678-1234-4567-9abc-123456789012';
    change('#uuid', uuid);
    change('#ident', '$(exit 0)');
    assert.equal(command(), '');
    change('#ident', 'HILLS-01');
    change('#transport', 'quic');
    assert.ok(command().endsWith("plan xng --modes '00000001=ais:vdes,1=vdl2' --transport quic --feeds airframes --station-uuid " + uuid + ' --station-id HILLS-01'));
    get('[value="install"]').click();
    get('#plan-actions .copy').click();
    assert.ok(!clipboard.includes(' -y ') && !clipboard.includes('plan xng') && clipboard.includes(' -- xng '));
    get('.remove').click();
    assert.equal(all('.assignment').length, 1);
    change('.profile', 'off');
    assert.equal(command(), '');
    get('#start-over').click();
    assert.ok(command().endsWith("plan xng --modes '0=acars@131.55+131.725' --transport auto --feeds airframes"));
    assert.equal(all('#clients .entry').length,catalog.clients.length);
    get('#more').click();
    assert.equal(all('#clients .entry:not([hidden])').length,catalog.clients.length);
    change('#search', 'ais-catcher');
    assert.ok(get('#clients .entry:not([hidden])').textContent.includes('AIS-Catcher'));
    change('#filter', 'feed', 'change');
    change('#search', 'aishub');
    assert.equal(all('#feed-list .entry:not([hidden])').length, 1);
    change('#search', 'no-such-entry');
    assert.ok(get('#result-count').textContent.includes('No matches'));
    change('#search', '');
    change('#filter', 'docker', 'change');
    assert.equal(all('#clients .entry:not([hidden])').length, catalog.clients.filter(c => c.methods.includes('docker')).length);
  } finally {
    window.close();
  }
}
run(false).then(() => run(true)).then(() => console.log('Station planner, catalog, offline fallback and copy tests passed.'));
