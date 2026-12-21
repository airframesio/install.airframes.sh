// The static page presents every command and signal under its own heading.
function enableTabs(group) {
  const panels = Array.from(group.children);
  const list = document.createElement('div');
  list.setAttribute('role', 'tablist');
  list.setAttribute('aria-label', group.getAttribute('aria-label'));

  function select(index) {
    panels.forEach((panel, i) => {
      const tab = list.children[i];
      tab.setAttribute('aria-selected', i === index);
      tab.tabIndex = i === index ? 0 : -1;
      panel.hidden = i !== index;
    });
  }

  panels.forEach((panel, index) => {
    const heading = panel.firstElementChild;
    const tab = document.createElement('button');
    tab.id = panel.id + '-tab';
    tab.setAttribute('role', 'tab');
    tab.setAttribute('aria-controls', panel.id);
    tab.append(...heading.childNodes);
    heading.remove();
    tab.addEventListener('click', () => select(index));
    tab.addEventListener('keydown', event => {
      const count = panels.length;
      const target = {
        ArrowLeft: (index + count - 1) % count,
        ArrowRight: (index + 1) % count,
        // The signal catalog has two rows with matching columns.
        ArrowUp: group.classList.contains('signals') ? (index + count / 2) % count : undefined,
        ArrowDown: group.classList.contains('signals') ? (index + count / 2) % count : undefined,
        Home: 0,
        End: count - 1
      }[event.key];
      if (target === undefined) return;
      event.preventDefault();
      select(target);
      list.children[target].focus();
    });
    list.append(tab);
    panel.setAttribute('role', 'tabpanel');
    panel.setAttribute('aria-labelledby', tab.id);
    panel.tabIndex = 0;
  });
  group.prepend(list);
  select(0);
}

function enableCopy(row) {
  const code = row.querySelector('code');
  const button = document.createElement('button');
  button.className = 'copy';
  button.innerHTML = '<svg class="line" aria-hidden="true"><use href="images/icons.svg#copy"/></svg><span>Copy</span>';
  const label = button.querySelector('span');
  const icon = button.querySelector('use');
  const message = document.createElement('span');
  message.setAttribute('role', 'status');
  message.className = 'feedback';
  row.append(button);
  row.after(message);

  let resetTimer;
  let copying = false;
  function reset() {
    label.textContent = 'Copy';
    icon.setAttribute('href', 'images/icons.svg#copy');
    message.textContent = '';
  }

  code.addEventListener('commandchange', reset);
  button.addEventListener('click', async () => {
    if (copying) return;
    copying = true;
    clearTimeout(resetTimer);
    reset();
    const value = code.textContent;
    try {
      await navigator.clipboard.writeText(value);
      if (value !== code.textContent) return;
      label.textContent = 'Copied';
      icon.setAttribute('href', 'images/icons.svg#check');
      message.classList.add('sr-only');
      message.textContent = row.classList.contains('json') ? 'JSON copied.' : 'Command copied.';
      resetTimer = setTimeout(reset, 4000);
    } catch {
      if (value === code.textContent && !row.closest('[hidden]')) {
        window.getSelection()?.selectAllChildren(code);
        message.classList.remove('sr-only');
        message.textContent = 'Clipboard unavailable. Copy the selected text manually.';
      }
    } finally {
      copying = false;
    }
  });
}

document.querySelectorAll('[data-tabs]').forEach(enableTabs);
document.querySelectorAll('.command').forEach(enableCopy);

// A shared URL requests just the poster. The MP4 is attached in response
// to a play action, including on browsers that ignore preload="none".
const clipLoads = new Map();
for (const clip of document.querySelectorAll('.recordings figure')) {
  const video = clip.querySelector('video');
  const cover = document.createElement('button');
  cover.className = 'clip-cover';
  cover.setAttribute('aria-label', 'Play ' + video.getAttribute('aria-label'));
  cover.setAttribute('aria-describedby', video.getAttribute('aria-describedby'));
  cover.innerHTML = '<span>▶ Play video</span>';
  cover.addEventListener('click', () => showRecording('#' + clip.id, true));
  video.before(cover);

  if (!navigator.clipboard?.writeText || !/^https?:$/.test(location.protocol)) continue;
  const copy = document.createElement('button');
  copy.className = 'clip-link';
  copy.setAttribute('aria-live', 'polite');
  copy.textContent = 'Copy link';
  let reset;
  copy.addEventListener('click', async () => {
    const url = location.origin + location.pathname + '#' + clip.id;
    try {
      await navigator.clipboard.writeText(url);
      copy.textContent = 'Copied';
    } catch {
      copy.textContent = 'Copy the address bar URL';
    }
    clearTimeout(reset);
    reset = setTimeout(() => { copy.textContent = 'Copy link'; }, 2600);
  });
  clip.querySelector('a[download]').before(copy);
}

// Pages serves a whole MP4 even for range requests. A local blob lets the
// native player seek on these small, silent clips. Keep the MP4 link intact.
async function playRecording(clip, video, cover) {
  if (clipLoads.has(video)) return;
  if (video.hidden) {
    const url = clip.querySelector('a[download]').href;
    let source = url;
    if (window.fetch && window.AbortController && URL.createObjectURL) {
      const controller = new AbortController();
      clipLoads.set(video, controller);
      const label = cover.querySelector('span');
      label.textContent = 'Loading video…';
      cover.setAttribute('aria-busy', 'true');
      try {
        const response = await fetch(url, {signal: controller.signal});
        if (response.ok) {
          const data = await response.blob();
          if (!controller.signal.aborted && data.size) source = URL.createObjectURL(data);
        }
      } catch {
        // Use native playback when fetching the file as a blob is unavailable.
      }
      if (controller.signal.aborted) return;
      clipLoads.delete(video);
      label.textContent = '▶ Play video';
      cover.removeAttribute('aria-busy');
    }
    const focused = document.activeElement === cover;
    video.poster = video.dataset.poster;
    video.src = source;
    video.hidden = false;
    cover.hidden = true;
    if (focused) video.focus({preventScroll: true});
  }
  if (video.paused) video.play().catch(() => {
    // The native controls and direct download remain available.
  });
}

function showRecording(hash, play = false) {
  for (const link of document.querySelectorAll('.clips a')) {
    if (link.hash === hash) link.setAttribute('aria-current', 'location');
    else link.removeAttribute('aria-current');
  }
  for (const clip of document.querySelectorAll('.recordings figure')) {
    const video = clip.querySelector('video');
    const cover = clip.querySelector('.clip-cover');
    // Keep inactive players out of layout even with a missing or stale stylesheet.
    clip.hidden = hash !== '#' + clip.id;
    if (clip.hidden) {
      cover.style.removeProperty('background-image');
      if (clipLoads.has(video)) {
        clipLoads.get(video).abort();
        clipLoads.delete(video);
        cover.querySelector('span').textContent = '▶ Play video';
        cover.removeAttribute('aria-busy');
      }
      if (!video.paused) video.pause();
      if (!video.hidden) {
        if (video.src.startsWith('blob:')) URL.revokeObjectURL(video.src);
        video.removeAttribute('src');
        video.removeAttribute('poster');
        video.load();
        video.hidden = true;
        cover.hidden = false;
      }
      continue;
    }
    if (video.hidden) cover.style.backgroundImage = 'url("' + video.dataset.poster + '")';
    if (play) playRecording(clip, video, cover);
  }
}

function revealTarget(hash) {
  showRecording(hash);
  const target = document.getElementById(hash.slice(1));
  if (target instanceof HTMLDetailsElement) target.open = true;
  if (target?.getAttribute('role') === 'tabpanel') {
    document.getElementById(target.getAttribute('aria-labelledby')).click();
    target.parentElement.scrollIntoView({ block: 'center' });
  }
}
// Reopen a panel even when the URL already has its fragment.
document.addEventListener('click', event => {
  const link = event.target.closest('a[href^="#"]');
  if (!link || event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  if (link.hash === '#startup' || link.hash === '#walkthrough') showRecording(link.hash, true);
  if (link.dataset.task) {
    task.value = link.dataset.task;
    changeTask();
  }
  if (link.hash === location.hash) revealTarget(link.hash);
});
window.addEventListener('hashchange', () => revealTarget(location.hash));
revealTarget(location.hash);

const run = 'curl -fsSL https://install.airframes.sh/installer | bash -s -- ';
const task = document.getElementById('task');
const managed = document.getElementById('managed-client');
const taskHints = {
  status: 'Check what’s running and when Airframes last received data from each feed.',
  detect: 'List radios, serials, installed clients and the current station on this machine.',
  apps: 'Check which community apps are installed and running.',
  'catalog check': 'Compare the installed station with the remote catalog without updating.',
  update: 'Update xng and keep your station configuration.',
  'plan reconfigure': 'Review the saved radio assignments and current setup without changing anything.',
  reconfigure: 'Start from your saved xng settings and review changes.',
  'sign-in': 'Link your station to Airframes with the device code.',
  fix: 'Inspect common problems and choose which repairs to apply.'
};

function setCommand(code, value) {
  if (code.textContent === value) return;
  code.textContent = value;
  code.dispatchEvent(new Event('commandchange'));
}

function changeTask() {
  const chooseClient = task.value === 'update' && managed.options.length > 1;
  managed.parentElement.hidden = !chooseClient;
  const id = chooseClient && managed.value;
  setCommand(document.querySelector('#status code'), run + task.value + (id ? ' ' + id : ''));
  document.querySelector('#status p').textContent = id
    ? 'Update this client with its saved installer settings. Its service may restart.'
    : taskHints[task.value];
}
task.addEventListener('change', changeTask);
managed.addEventListener('change', changeTask);
task.parentElement.hidden = false;
changeTask();

// Each recipe starts as a read-only check. Switch only the individual
// example the operator is looking at to its interactive install command.
document.querySelectorAll('.recipe').forEach(row => {
  const code = row.querySelector('code');
  const preview = code.textContent;
  const choices = document.createElement('div');
  choices.className = 'action-choice';
  for (const [value, text] of [['preview', 'Preview only'], ['review', 'Install with review']]) {
    const label = document.createElement('label');
    const input = document.createElement('input');
    input.type = 'radio';
    input.name = row.parentElement.id;
    input.value = value;
    input.checked = value === 'preview';
    input.addEventListener('change', () => {
      setCommand(code, value === 'preview' ? preview : preview.replace(' -- plan ', ' -- '));
    });
    label.append(input, text);
    choices.append(label);
  }
  row.before(choices);
});

// A local example only. The installer on the receiver checks actual USB
// devices, signal compatibility, occupied radios and any migration settings.
function enablePlanner() {
  const panel = document.querySelector('.planner');
  const assignments = document.getElementById('assignments');
  const transport = document.getElementById('transport');
  const uuid = document.getElementById('uuid');
  const ident = document.getElementById('ident');
  const partner = document.getElementById('partner');
  const hub = document.getElementById('hub');
  const router = document.getElementById('router');
  const observer = document.getElementById('observer');
  const summary = document.getElementById('radio-summary');
  const routes = document.getElementById('routes');
  const error = document.getElementById('plan-error');
  const actions = document.getElementById('plan-actions');
  const command = document.getElementById('plan-command');
  const add = document.getElementById('add-radio');
  const scripts = document.getElementById('script-settings');
  const config = document.getElementById('download-config');
  const step = document.getElementById('script-step');
  const scriptCommand = document.getElementById('script-command');
  const scriptHint = document.getElementById('script-hint');

  // Generated by tools/publish-catalog.py for offline station previews.
  const ingest = {
    "acars": "gateway-or-direct",
    "vdl2": "gateway-or-direct",
    "hfdl": "gateway-or-direct",
    "airband": "atc",
    "ais": "gateway-or-direct",
    "adsb": "partner-only",
    "uat": "partner-only",
    "sonde": "gateway-or-direct",
    "iridium": "gateway-or-direct",
    "std-c": "gateway",
    "ads-l": "gateway",
    "vdes": "gateway",
    "dsc": "gateway",
    "navtex": "gateway",
    "sarsat": "gateway",
    "aprs": "gateway",
    "meshtastic": "gateway",
    "meshcore": "gateway",
    "fanet": "gateway",
    "pocsag": "gateway",
    "flex": "gateway",
    "eot": "gateway",
    "atcs": "gateway",
    "itc": "gateway",
    "time": "local",
    "rid-wifi": "opt-in",
    "dji-droneid": "opt-in",
    "drone-link": "opt-in",
    "fpv": "opt-in",
    "analog-video": "gateway",
    "ble": "gateway",
    "ble5": "gateway",
    "bt-classic": "gateway",
    "rid-bt": "opt-in",
    "drone-rf": "opt-in",
    "aero-l": "gateway-or-direct",
    "aero-c": "gateway-or-direct",
    "dme": "gateway",
    "vor": "local",
    "ils": "local",
    "ft8": "gateway",
    "ft4": "gateway",
    "wspr": "gateway"
  };
  // End generated ingest
  const labels = new Map([
    ['adsb', 'ADS-B'], ['sonde', 'Radiosondes'], ['time', 'Time signals'],
    ['rid-bt', 'Bluetooth Remote ID'], ['iridium', 'Iridium']
  ]);

  function showRoutes(signals, warnings) {
    const groups = new Map();
    let canUseGateway = false;
    for (const mode of signals) {
      if (mode === 'off') continue;
      let destination;
      if (mode === 'adsb') destination = partner.checked ? 'Airplanes.Live' : 'Local only';
      else if (ingest[mode] === 'partner-only' || ingest[mode] === 'local') destination = 'Local only';
      else if (ingest[mode] === 'opt-in') destination = 'Local by default';
      else if (ingest[mode] === 'atc') destination = 'ATC when signed in';
      else {
        canUseGateway = true;
        if (ingest[mode] === 'gateway-or-direct') destination = transport.value === 'ports' ? 'Airframes · direct' : 'Airframes';
        else if (ingest[mode] !== 'gateway' || transport.value === 'ports') destination = 'Local only';
        else destination = 'Gateway if supported';
      }
      if (!groups.has(destination)) groups.set(destination, []);
      groups.get(destination).push(labels.get(mode) || mode.toUpperCase());
    }
    if (groups.has('Gateway if supported')) warnings.add('The Airframes gateway must advertise support for these signals. Otherwise they stay local.');
    if (groups.has('Local by default')) warnings.add('Drone detections require a separate opt-in in xng for gateway sharing.');
    if (groups.has('Local only') || groups.has('Local by default') || groups.has('Airplanes.Live')) {
      warnings.add('The airframes flag applies only to supported signals.');
    }
    transport.disabled = !canUseGateway;
    routes.hidden = groups.size === 0;
    routes.replaceChildren();
    for (const [destination, names] of groups) {
      const key = document.createElement('dt');
      const value = document.createElement('dd');
      key.textContent = destination;
      value.textContent = names.join(', ');
      routes.append(key, value);
    }
  }

  function showStep() {
    const steps = {
      plan: ['plan --config station.json --non-interactive --json', 'Read the JSON result and check the exit status before installing.'],
      apply: ['--config station.json --non-interactive --json', 'This installs software and may restart services. Run with administrator permissions.'],
      status: ['status --json', 'Check station status after installation.']
    };
    const [args, hint] = steps[step.value];
    setCommand(scriptCommand, 'bash installer ' + args);
    scriptHint.textContent = hint;
  }

  function addRadio(key, preset, focus) {
    const row = document.getElementById('assignment').content.firstElementChild.cloneNode(true);
    const input = row.querySelector('.selector');
    input.value = key;
    const profile = row.querySelector('.profile');
    profile.value = preset;
    function channelFields() {
      const channels = row.querySelector('.channels');
      channels.replaceChildren();
      for (const part of profile.value.split(':')) {
        const [mode, frequencies] = part.split('@');
        if (!frequencies) continue;
        const label = document.createElement('label');
        label.textContent = mode.toUpperCase() + ' channels in MHz, separated by commas';
        const field = document.createElement('input');
        field.autocomplete = 'off';
        field.spellcheck = false;
        field.value = frequencies.split('+').join(', ');
        field.dataset.mode = mode;
        label.append(field);
        channels.append(label);
      }
    }
    channelFields();
    profile.addEventListener('input', channelFields);
    row.querySelector('.remove').addEventListener('click', () => {
      const next = row.nextElementSibling || row.previousElementSibling;
      row.remove();
      next.querySelector('.selector').focus();
      render();
    });
    assignments.append(row);
    if (focus) input.focus();
  }

  function render() {
    const modes = [];
    const selectors = new Set();
    const warnings = new Set();
    let errorText = '';
    let active = false;
    let adsb = false;
    const signals = new Set();
    summary.replaceChildren();
    for (const row of assignments.children) {
      const selector = row.querySelector('.selector');
      const key = selector.value.trim();
      const profile = row.querySelector('.profile');
      let mode = profile.value;
      const remove = row.querySelector('.remove');
      remove.disabled = assignments.childElementCount === 1;
      remove.setAttribute('aria-label', 'Remove radio ' + key);
      let issue = '';
      if (key === 'unknown' || !/^[A-Za-z0-9_][A-Za-z0-9._-]{0,63}$/.test(key)) {
        issue = 'Use an index or a unique serial with letters, digits, dots, underscores or hyphens.';
      } else if (selectors.has(key)) {
        issue = 'Use a different index or serial for each radio. Choose a shared preset to combine signals.';
      }
      selector.setAttribute('aria-invalid', Boolean(issue));
      errorText ||= issue;
      selectors.add(key);
      const fields = Array.from(row.querySelectorAll('.channels input'));
      if (fields.length) {
        mode = fields.map(field => {
          const mhz = field.value.split(',').map(value => value.trim());
          const invalid = mhz.some(v => !/^[0-9]{1,4}(?:[.][0-9]{1,6})?$/.test(v) || +v <= 0 || +v > 6000);
          const duplicate = new Set(mhz.map(Number)).size !== mhz.length;
          field.setAttribute('aria-invalid', invalid || duplicate);
          if (invalid) errorText ||= 'Enter a positive frequency in MHz for each channel, separated by commas.';
          if (duplicate) errorText ||= 'Enter each channel only once for a given mode.';
          return field.dataset.mode + '@' + mhz.join('+');
        }).join(':');
      }
      if (mode !== 'off') active = true;
      for (const part of mode.split(':')) signals.add(part.split('@')[0]);
      modes.push(key + '=' + mode);
      const detail = document.createElement('div');
      const name = document.createElement('code');
      name.textContent = 'SDR ' + (key || '…');
      const title = document.createElement('strong');
      title.textContent = profile.selectedOptions[0].textContent;
      detail.append(name, title);
      if (fields.length && !fields.some(field => field.getAttribute('aria-invalid') === 'true')) {
        const channels = document.createElement('span');
        channels.textContent = fields.map(field => field.value.trim() + ' MHz').join(' · ');
        detail.append(channels);
      }
      summary.append(detail);
      if (mode.includes(':vdl2')) warnings.add('For the example channels, use a wideband radio such as an Airspy R2.');
      if (mode === 'adsb') {
        if (adsb) errorText ||= 'Choose just one ADS-B source for this station.';
        adsb = true;
        if (!partner.checked) warnings.add('Choose Airplanes.Live to share 1090 MHz ADS-B.');
      }
      if (mode === 'uat') warnings.add('Sharing UAT requires a separate 978 MHz feeder.');
      if (mode === 'uat' || mode === 'adsb') warnings.add('ADS-B and UAT each need a dedicated receiver. Airframes does not ingest ADS-B or UAT.');
      if (mode.includes('vdes') && transport.value === 'ports') warnings.add('VDES needs the Airframes gateway. Direct ports leave VDES local.');
      if (mode === 'hfdl' || mode === 'time') warnings.add('Use an HF-capable receiver for HFDL or time signals.');
      if (mode === 'rid-bt') warnings.add('This preset uses a HackRF at 2402 MHz.');
    }
    partner.parentElement.hidden = !adsb;
    if (!adsb) partner.checked = false;
    showRoutes(signals, warnings);
    const datalink = ['acars', 'vdl2', 'hfdl'].some(id => signals.has(id));
    document.getElementById('local-viewer').hidden = !datalink;
    if (!datalink) hub.checked = false;
    router.parentElement.hidden = !hub.checked;
    if (!hub.checked) router.checked = false;
    observer.parentElement.hidden = !signals.has('hfdl');
    if (!signals.has('hfdl')) observer.checked = false;
    if (hub.checked) warnings.add('View messages in ACARS Hub on port 8900. Requires xng 0.36 or newer.');
    if (observer.checked) warnings.add('HFDL Observer needs xng 0.38 or newer and a 64-bit ARM or x86 host.');
    if (!active) errorText ||= 'Choose a signal on at least one radio.';
    const station = uuid.value.trim();
    const name = ident.value.trim();
    const badId = station !== '' && !/^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i.test(station);
    const badName = name !== '' && (!/^[A-Za-z0-9_-]{2,40}$/.test(name) || name.startsWith('--'));
    uuid.setAttribute('aria-invalid', badId);
    ident.setAttribute('aria-invalid', badName);
    if (badId) errorText ||= 'Check the station UUID. Paste all 36 characters, including hyphens.';
    if (badName) errorText ||= 'Use 2–40 letters, digits, hyphens or underscores in the station name.';
    document.getElementById('radio-note').textContent = [...warnings].join(' ');
    actions.hidden = Boolean(errorText);
    if (error.textContent !== errorText) error.textContent = errorText;
    // Never leave an outdated download or an apply step selected after editing the station.
    config.removeAttribute('href');
    step.value = 'plan';
    scripts.hidden = true;
    setCommand(scriptCommand, '');
    if (errorText) {
      setCommand(command, '');
      return;
    }

    // The JSON config contains actual argv entries. Quote only for shell display.
    const action = panel.querySelector('input[name="action"]:checked').value;
    const args = ['xng'];
    if (router.checked) args.push('acars-router');
    if (hub.checked) args.push('acarshub');
    if (observer.checked) args.push('hfdl-observer');
    if (hub.checked || observer.checked) args.push('--app-method', 'docker');
    args.push('--modes', modes.join(','), '--transport', transport.value);
    args.push('--feeds', partner.checked ? 'airframes,airplanes-live' : 'airframes');
    if (station) args.push('--station-uuid', station);
    if (name) args.push('--station-id', name);
    command.parentElement.classList.toggle('json', action === 'script');
    const hint = document.getElementById('action-hint');
    if (action === 'script') {
      args.push('--keep-old-decoders', '--no-sign-in', '--no-report');
      const json = JSON.stringify(args);
      setCommand(command, json);
      hint.textContent = 'JSON arguments for station.json. Keeps existing decoders, skips login and disables install reports.';
      config.href = 'data:application/json;charset=utf-8,' + encodeURIComponent(json);
      scripts.hidden = false;
      showStep();
    } else {
      if (action === 'plan') args.unshift('plan');
      const text = args.map((arg, i) => args[i - 1] === '--modes' ? "'" + arg + "'" : arg);
      setCommand(command, run + text.join(' '));
      hint.textContent = action === 'plan'
        ? 'Checks the plan on your receiver without installing anything.'
        : 'Review the plan in your terminal before confirming installation.';
    }
  }

  function reset() {
    assignments.replaceChildren();
    addRadio('0', 'acars@131.55+131.725', false);
    transport.value = 'auto';
    partner.checked = hub.checked = router.checked = observer.checked = false;
    ident.value = uuid.value = '';
    document.getElementById('identity').open = false;
    panel.querySelector('[value="plan"]').checked = true;
    render();
  }

  add.addEventListener('click', () => {
    const used = Array.from(assignments.querySelectorAll('.selector'), el => el.value.trim());
    let i = 0;
    while (used.includes(String(i))) i++;
    addRadio(String(i), 'vdl2', true);
    render();
  });
  document.getElementById('start-over').addEventListener('click', reset);
  panel.addEventListener('input', event => {
    if (event.target !== step) render();
  });
  step.addEventListener('change', showStep);
  reset();
  panel.hidden = false;
  document.getElementById('export-link').hidden = false;
  document.querySelector('a[href="#planner"]').hidden = false;
}

enablePlanner();

// Keep the reference usable if the page is saved offline, catalog.json is
// unavailable, or the site's catalog schema changes independently.
async function enableCatalog() {
  const response = await fetch('catalog.json');
  if (!response.ok) return;
  const catalog = await response.json();
  if (catalog.schema !== 1 || !Array.isArray(catalog.clients) || !catalog.clients.length) return;
  const clients = document.getElementById('clients');
  const rows = document.createDocumentFragment();
  const targets = document.createDocumentFragment();
  const guides = new Map([
    ['acarshub', '#hub-guide'], ['acars-router', '#router-guide'],
    ['hfdl-observer', '#observer-guide'], ['acars-bridge', '#bridge-guide']
  ]);
  for (const client of catalog.clients) {
    // These IDs can end up in a copied shell command. A malformed catalog
    // must leave both the static client list and default xng task intact.
    if (typeof client.id !== 'string' || !/^[a-z0-9][a-z0-9-]{0,63}$/.test(client.id)) return;
    if (client.id !== 'xng') {
      const option = document.createElement('option');
      option.value = client.id;
      option.textContent = client.name;
      targets.append(option);
    }
    const row = document.createElement('div');
    row.className = 'entry';
    row.dataset.role = 'client';
    row.dataset.methods = client.methods.join(' ');
    row.dataset.group = client.group;
    const label = document.createElement('strong');
    label.textContent = client.name;
    const slug = document.createElement('code');
    slug.textContent = client.id;
    if (client.id !== client.name) label.append(slug);
    const description = document.createElement('span');
    description.textContent = client.description;
    if (guides.has(client.id)) {
      const link = document.createElement('a');
      link.href = guides.get(client.id);
      link.textContent = 'Setup example';
      description.append(' ', link);
    }
    const availability = document.createElement('span');
    availability.textContent = client.methods.map(method => method === 'docker' ? 'Docker' : method).join(' / ');
    const version = document.createElement('code');
    version.textContent = client.version.replace(/([a-f0-9]{12})[a-f0-9]{28}/i, '$1…');
    version.title = client.version;
    availability.append(version);
    row.append(label, description, availability);
    rows.append(row);
  }
  clients.replaceChildren(clients.querySelector('h3'), rows);
  managed.append(targets);
  changeTask();
  const entries = Array.from(document.querySelectorAll('#results .entry'));
  const filter = document.getElementById('filter');
  const search = document.getElementById('search');
  const more = document.getElementById('more');
  function refresh() {
    // Match spellings such as ACARS Hub / acars-hub and HFDLObserver.
    const words = search.value.trim().toLowerCase().split(/[\s._-]+/);
    const collapsed = filter.value === 'all' && !search.value.trim();
    let clientCount = 0;
    let feedCount = 0;
    for (const row of entries) {
      const { role, methods = '', group = '' } = row.dataset;
      const text = [group, ...Array.from(row.children, child => child.textContent)].join(' ').toLowerCase();
      const type = ['all', role, ...methods.split(' ')].includes(filter.value);
      const compact = text.replace(/[\s._-]+/g, '');
      const match = type && words.every(word => text.includes(word) || compact.includes(word));
      if (match && role === 'client') clientCount++;
      if (match && role === 'feed') feedCount++;
      row.hidden = !match || (collapsed && role === 'client' && clientCount > 5);
    }
    more.hidden = !collapsed || clientCount <= 5;
    more.textContent = 'Show all ' + clientCount + ' clients';
    document.getElementById('feed-list').hidden = feedCount === 0;
    clients.hidden = clientCount === 0;
    const total = clientCount + feedCount;
    document.getElementById('result-count').textContent = total
      ? total + (total === 1 ? ' result' : ' results')
      : 'No matches. Try another name or clear the filter.';
  }
  search.addEventListener('input', refresh);
  filter.addEventListener('change', refresh);
  more.addEventListener('click', () => {
    filter.value = 'client';
    refresh();
    filter.focus();
  });
  refresh();
  document.querySelector('.filters').hidden = false;
}

enableCatalog().catch(() => {
  // The static client overview and feed instructions are already on the page.
});
