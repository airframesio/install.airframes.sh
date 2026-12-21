// Run from the repository root with Node 24 and jsdom 29 available.
// Exercises the page with local data only. Never executes an installer command.
const {readFileSync} = require('node:fs');
const {JSDOM} = require('jsdom');
const assert = require('node:assert/strict');
const html = readFileSync('index.html', 'utf8');
const script = readFileSync('site.js', 'utf8');
const catalog = JSON.parse(readFileSync('catalog.json', 'utf8'));

async function recordings() {
  const dom = new JSDOM(html, {runScripts: 'outside-only', url: 'https://install.airframes.sh/'});
  const {window} = dom;
  const get = s => window.document.querySelector(s);
  const startup = get('#startup video');
  const tour = get('#walkthrough video');
  const playback = [];
  let shared = '';
  window.navigator.clipboard = {writeText: async text => { shared = text; }};
  window.history.replaceState({}, '', '/?private=excluded');
  window.fetch = async () => ({ok: true, json: async () => catalog});
  for (const video of [startup, tour]) {
    const clip = video.parentElement.id;
    assert.equal(video.preload, 'none');
    assert.ok(video.controls && !video.autoplay && video.hidden);
    assert.ok(get('#' + video.getAttribute('aria-describedby')).textContent.length > 50);
    assert.ok(get('#' + clip + ' a[download]').href.endsWith('.mp4'));
    let playing = false;
    Object.defineProperty(video, 'paused', {get: () => !playing});
    video.load = () => {};
    video.play = async () => { playback.push('play ' + clip); playing = true; };
    video.pause = () => { playback.push('pause ' + clip); playing = false; };
  }
  const navigate = async hash => {
    const changed = new Promise(resolve => window.addEventListener('hashchange', resolve, {once: true}));
    get('.recordings a[href="' + hash + '"]').click();
    await changed;
  };
  try {
    window.eval(script);
    // A cached pre-video stylesheet does not hide unselected figures.
    assert.equal(get('.recordings figure:not([hidden]), .clip-cover img'), null);
    assert.equal(get('.recordings video[src], .recordings video[poster]'), null);
    assert.equal(get('#startup .clip-cover').style.backgroundImage, '');
    await navigate('#startup');
    assert.ok(!get('#startup').hidden && get('#walkthrough').hidden);
    assert.equal(get('.clips [aria-current]').hash, '#startup');
    assert.ok(!startup.hidden && startup.src.endsWith('media/installer-startup.mp4'));
    assert.ok(startup.poster.endsWith('media/installer-startup.webp'));
    assert.equal(tour.src, '');
    await navigate('#walkthrough');
    assert.ok(get('#startup').hidden && !get('#walkthrough').hidden);
    assert.equal(get('.clips [aria-current]').hash, '#walkthrough');
    assert.ok(!tour.hidden && tour.src.endsWith('media/station-walkthrough.mp4'));
    get('#walkthrough .clip-link').click();
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(shared, 'https://install.airframes.sh/#walkthrough');
    assert.equal(get('#walkthrough .clip-link').textContent, 'Copied');
    await navigate('#recordings');
    assert.equal(get('.recordings figure:not([hidden]), .clips [aria-current]'), null);
    assert.equal(get('.recordings video[src], .recordings video[poster]'), null);
    assert.deepEqual(playback, ['play startup', 'pause startup', 'play walkthrough', 'pause walkthrough']);
  } finally {
    window.close();
  }
}

// Simulate a server without HTTP range support, including a response that
// finishes after its viewer has been closed or replaced.
async function seekableRecordings() {
  const dom = new JSDOM(html, {runScripts: 'outside-only', url: 'https://install.airframes.sh/#startup'});
  const {window} = dom;
  const get = s => window.document.querySelector(s);
  const flush = () => new Promise(resolve => setImmediate(resolve));
  const requests = [], revoked = [], played = [];
  window.URL.createObjectURL = blob => 'blob:' + blob.name;
  window.URL.revokeObjectURL = url => revoked.push(url);
  window.fetch = (url, options) => {
    if (url === 'catalog.json') return Promise.resolve({ok: true, json: async () => catalog});
    return new Promise((resolve, reject) => requests.push({
      signal: options.signal,
      finish: name => resolve({ok: true, blob: async () => ({size: 123, name})}),
      reject
    }));
  };
  for (const video of window.document.querySelectorAll('video')) {
    video.play = async () => { played.push(video.src); };
    video.load = () => {};
  }
  try {
    window.eval(script);
    const play = hash => window.showRecording(hash, true);
    const cover = get('#startup .clip-cover');
    const startup = get('#startup video');
    assert.equal(requests.length, 0);
    cover.click();
    cover.click();
    assert.equal(requests.length, 1);
    assert.equal(cover.getAttribute('aria-busy'), 'true');
    assert.match(cover.textContent, /Loading/);
    play('#walkthrough');
    assert.ok(requests[0].signal.aborted);
    window.showRecording('#recordings');
    assert.ok(requests[1].signal.aborted);
    cover.click();
    requests[0].finish('stale');
    requests[1].reject(new Error('closed'));
    await flush();
    assert.deepEqual(played, []);
    assert.equal(cover.getAttribute('aria-busy'), 'true');
    requests[2].finish('current');
    await flush();
    assert.deepEqual(played, ['blob:current']);
    assert.ok(!startup.hidden && !cover.hasAttribute('aria-busy'));
    assert.ok(get('#startup a[download]').href.endsWith('media/installer-startup.mp4'));
    play('#walkthrough');
    assert.deepEqual(revoked, ['blob:current']);
    assert.ok(startup.hidden && !startup.src && !cover.hidden);
    requests[3].reject(new Error('fetch unavailable'));
    await flush();
    assert.ok(played[1].endsWith('media/station-walkthrough.mp4'));
  } finally {
    window.close();
  }
}

async function run(offline, source = catalog) {
  const dom = new JSDOM(html, { runScripts: 'outside-only', url: 'https://install.airframes.sh/#walkthrough' });
  const {window} = dom;
  const get = s => window.document.querySelector(s);
  const all = s => [...window.document.querySelectorAll(s)];
  let clipboard = '';
  window.navigator.clipboard = { writeText: async value => { clipboard = value; } };
  window.fetch = async url => {
    assert.equal(url, 'catalog.json');
    if (offline) throw new Error('offline');
    return {ok: true, json: async () => source};
  };
  try {
    window.eval(script);
    await new Promise(resolve => setImmediate(resolve));
    const tour = get('#walkthrough video');
    const cover = get('#walkthrough .clip-cover');
    assert.ok(tour.hidden && !tour.src && cover.style.backgroundImage.includes('media/station-walkthrough.webp'));
    assert.equal(get('#startup .clip-cover').style.backgroundImage, '');
    let plays = 0;
    tour.play = async () => { plays++; };
    cover.click();
    assert.ok(!tour.hidden && cover.hidden && tour.src.endsWith('media/station-walkthrough.mp4'));
    assert.equal(plays, 1);
    assert.equal(get('#startup video').src, '');
    const fallback = offline || source !== catalog;
    assert.equal(get('.filters').hidden, fallback);
    assert.ok(get('#automatic code').textContent.endsWith('detect --json'));
    assert.ok(get('#interactive-tab').getAttribute('aria-selected') === 'true');
    for (const entry of all('.recipe')) {
      const preview = entry.querySelector('code').textContent;
      assert.ok(preview.includes(' -- plan '));
      const toggle = entry.parentElement.querySelector('input[value="review"]');
      toggle.click();
      entry.querySelector('.copy').click();
      assert.equal(clipboard, preview.replace(' -- plan ', ' -- '));
      await new Promise(resolve => setImmediate(resolve));
      entry.parentElement.querySelector('input[value="preview"]').click();
      assert.equal(entry.querySelector('code').textContent, preview);
    }
    if (fallback) {
      assert.ok(get('#clients a'));
      assert.ok(get('#feed-list').textContent.includes('Airframes'));
      assert.equal(get('#plan-actions').hidden, false);
      assert.equal(all('#managed-client option').length, 1);
      get('[value="script"]').click();
      assert.ok(get('#download-config').href.startsWith('data:application/json'));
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
    change('#task', 'update', 'change');
    assert.equal(get('#managed-client').parentElement.hidden, false);
    assert.equal(all('#managed-client option').length, catalog.clients.length);
    change('#managed-client', 'acarshub', 'change');
    assert.ok(get('#status code').textContent.endsWith(' -- update acarshub'));
    change('#task', 'detect', 'change');
    assert.equal(get('#managed-client').parentElement.hidden, true);
    assert.ok(get('#status code').textContent.endsWith(' -- detect'));
    const command = () => get('#plan-command').textContent;
    const routes = () => Object.fromEntries(all('#routes dt').map(label => [label.textContent, label.nextElementSibling.textContent]));
    assert.deepEqual(routes(), {Airframes: 'ACARS'});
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
    assert.equal(get('#local-viewer').hidden, false);
    assert.equal(get('#observer').parentElement.hidden, true);
    assert.equal(get('#router').parentElement.hidden, true);
    get('#hub').click();
    get('#router').click();
    assert.ok(command().includes('plan xng acars-router acarshub --app-method docker --modes'));
    get('#hub').click();
    assert.equal(get('#router').checked, false);
    assert.ok(!command().includes('acars-router'));
    change('.profile', 'hfdl');
    assert.equal(get('#observer').parentElement.hidden, false);
    get('#observer').click();
    assert.ok(command().includes("plan xng hfdl-observer --app-method docker --modes '0=hfdl'"));
    get('#hub').click();
    get('#router').click();
    get('[value="script"]').click();
    assert.deepEqual(JSON.parse(command()), [
      'xng', 'acars-router', 'acarshub', 'hfdl-observer', '--app-method', 'docker',
      '--modes', '0=hfdl', '--transport', 'auto', '--feeds', 'airframes',
      '--keep-old-decoders', '--no-sign-in', '--no-report'
    ]);
    assert.equal(decodeURIComponent(get('#download-config').href.split(',')[1]), command());
    assert.equal(get('#script-command').textContent, 'bash installer plan --config station.json --non-interactive --json');
    get('#plan-command + .copy').click();
    assert.equal(clipboard, command());
    await new Promise(resolve => setImmediate(resolve));
    change('#script-step', 'apply', 'change');
    assert.equal(get('#script-command').textContent, 'bash installer --config station.json --non-interactive --json');
    change('.selector', '!');
    assert.equal(command(), '');
    assert.equal(get('#download-config').hasAttribute('href'), false);
    assert.equal(get('#script-command').textContent, '');
    change('.selector', '0');
    assert.equal(get('#script-step').value, 'plan');
    change('#script-step', 'status', 'change');
    assert.equal(get('#script-command').textContent, 'bash installer status --json');
    get('[value="plan"]').click();
    change('.profile', 'adsb');
    assert.equal(get('#local-viewer').hidden, true);
    assert.equal(get('#hub').checked || get('#router').checked || get('#observer').checked, false);
    assert.ok(!command().includes('--app-method'));
    assert.ok(!command().includes('airplanes-live'));
    assert.deepEqual(routes(), {'Local only': 'ADS-B'});
    assert.equal(get('#transport').disabled, true);
    get('#partner').click();
    assert.ok(command().includes('--feeds airframes,airplanes-live'));
    assert.deepEqual(routes(), {'Airplanes.Live': 'ADS-B'});
    for (const [profile, label] of [['uat', 'UAT'], ['vor@113.2', 'VOR'], ['ils@110.3', 'ILS'], ['time', 'Time signals']]) {
      change('.profile', profile);
      assert.deepEqual(routes(), {'Local only': label});
      assert.equal(get('#partner').parentElement.hidden, true);
      assert.ok(!command().includes('airplanes-live'));
      assert.ok(command().includes('--feeds airframes'));
    }
    change('.profile', 'rid-bt');
    assert.deepEqual(routes(), {'Local by default': 'Bluetooth Remote ID'});
    change('.profile', 'ais:vdes');
    assert.equal(get('#transport').disabled, false);
    assert.deepEqual(routes(), {Airframes: 'AIS', 'Gateway if supported': 'VDES'});
    change('#transport', 'ports');
    assert.deepEqual(routes(), {'Airframes · direct': 'AIS', 'Local only': 'VDES'});
    change('.profile', 'vdes');
    assert.deepEqual(routes(), {'Local only': 'VDES'});
    assert.equal(get('#transport').disabled, false);
    change('#transport', 'auto');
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
    get('[value="script"]').click();
    assert.deepEqual(JSON.parse(command()).slice(0, 11), [
      'xng', '--modes', '00000001=ais:vdes,1=vdl2', '--transport', 'quic',
      '--feeds', 'airframes', '--station-uuid', uuid, '--station-id', 'HILLS-01'
    ]);
    get('[value="install"]').click();
    get('#plan-actions .copy').click();
    assert.ok(!clipboard.includes(' -y ') && !clipboard.includes('plan xng') && clipboard.includes(' -- xng '));
    get('.remove').click();
    assert.equal(all('.assignment').length, 1);
    change('.profile', 'off');
    assert.equal(command(), '');
    get('#start-over').click();
    assert.ok(command().endsWith("plan xng --modes '0=acars@131.55+131.725' --transport auto --feeds airframes"));
    // Exercise exactly the same export used by the Linux installation test.
    change('.profile', 'hfdl');
    get('#hub').click();
    get('#router').click();
    get('#observer').click();
    get('#add-radio').click();
    change('.assignment:last-child .profile', 'adsb');
    get('#partner').click();
    change('#uuid', '9362aec0-fad4-4b3e-b14d-f8d56f93c45f');
    change('#ident', 'TEST-123');
    get('[value="script"]').click();
    const exported = decodeURIComponent(get('#download-config').href.split(',')[1]);
    assert.deepEqual(routes(), {Airframes: 'HFDL', 'Airplanes.Live': 'ADS-B'});
    assert.deepEqual(JSON.parse(exported), JSON.parse(readFileSync('tests/e2e/website-station.json', 'utf8')));
    get('#start-over').click();
    assert.equal(all('#clients .entry').length,catalog.clients.length);
    get('#more').click();
    assert.equal(all('#clients .entry:not([hidden])').length,catalog.clients.length);
    change('#search', 'ais-catcher');
    assert.ok(get('#clients .entry:not([hidden])').textContent.includes('AIS-Catcher'));
    change('#search', 'Acars-Hub');
    assert.ok(get('#clients .entry:not([hidden]) a[href="#hub-guide"]'));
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
const malformed = {...catalog, clients: [...catalog.clients, {id: 'xng;unexpected'}]};
recordings()
  .then(seekableRecordings)
  .then(() => run(false))
  .then(() => run(true))
  .then(() => run(false, malformed))
  .then(() => console.log('Station planner, JSON export, app workflows, client updates and offline catalog tests passed.'));
