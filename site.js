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
      message.textContent = 'Command copied.';
      resetTimer = setTimeout(reset, 4000);
    } catch {
      if (value === code.textContent && !row.closest('[hidden]')) {
        window.getSelection()?.selectAllChildren(code);
        message.classList.remove('sr-only');
        message.textContent = 'Clipboard unavailable. Copy the selected command manually.';
      }
    } finally {
      copying = false;
    }
  });
}

document.querySelectorAll('[data-tabs]').forEach(enableTabs);
document.querySelectorAll('.command').forEach(enableCopy);

function revealTarget(hash) {
  const target = document.getElementById(hash.slice(1));
  if (target instanceof HTMLDetailsElement) target.open = true;
  if (target?.getAttribute('role') === 'tabpanel') {
    document.getElementById(target.getAttribute('aria-labelledby')).click();
    target.parentElement.scrollIntoView({ block: 'center' });
  }
}
// Reopen a panel even when the URL already has its fragment.
document.querySelectorAll('a[href^="#"]').forEach(link => {
  link.addEventListener('click', () => {
    if (link.hash === location.hash) revealTarget(link.hash);
  });
});
window.addEventListener('hashchange', () => revealTarget(location.hash));
revealTarget(location.hash);

const run = 'curl -fsSL https://install.airframes.sh/installer | bash -s -- ';
const task = document.getElementById('task');
const taskHints = {
  status: 'Check what’s running and when Airframes last received data from each feed.',
  detect: 'List radios, serials, installed clients and the current station on this machine.',
  'catalog check': 'Compare the installed station with the remote catalog without updating.',
  update: 'Update xng and keep your station configuration.',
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
  setCommand(document.querySelector('#status code'), run + task.value);
  document.querySelector('#status p').textContent = taskHints[task.value];
}
task.addEventListener('change', changeTask);
task.parentElement.hidden = false;
changeTask();

// A local example only. The installer on the receiver checks actual USB
// devices, signal compatibility, occupied radios and any migration settings.
function enablePlanner() {
  const panel = document.querySelector('.planner');
  const assignments = document.getElementById('assignments');
  const transport = document.getElementById('transport');
  const uuid = document.getElementById('uuid');
  const ident = document.getElementById('ident');
  const partner = document.getElementById('partner');
  const summary = document.getElementById('radio-summary');
  const error = document.getElementById('plan-error');
  const actions = document.getElementById('plan-actions');
  const command = document.getElementById('plan-command');
  const add = document.getElementById('add-radio');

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
        warnings.add('ADS-B uses a dedicated receiver. Airframes does not ingest ADS-B.');
      }
      if (mode === 'hfdl') warnings.add('HFDL requires an HF-capable receiver.');
    }
    partner.parentElement.hidden = !adsb;
    if (!adsb) partner.checked = false;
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
    if (errorText) {
      setCommand(command, '');
      return;
    }

    const preview = panel.querySelector('input[name="action"]:checked').value === 'plan';
    const args = [preview ? 'plan xng' : 'xng', "--modes '" + modes.join(',') + "'", '--transport ' + transport.value];
    args.push(partner.checked ? '--feeds airframes,airplanes-live' : '--feeds airframes');
    if (station) args.push('--station-uuid ' + station);
    if (name) args.push('--station-id ' + name);
    setCommand(command, run + args.join(' '));
    document.getElementById('action-hint').textContent = preview
      ? 'Checks the plan on your receiver without installing anything.'
      : 'Review the plan in your terminal before confirming installation.';
  }

  function reset() {
    assignments.replaceChildren();
    addRadio('0', 'acars@131.55+131.725', false);
    transport.value = 'auto';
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
  panel.addEventListener('input', render);
  reset();
  panel.hidden = false;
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
  for (const client of catalog.clients) {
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
  const entries = Array.from(document.querySelectorAll('#results .entry'));
  const filter = document.getElementById('filter');
  const search = document.getElementById('search');
  const more = document.getElementById('more');
  function refresh() {
    const words = search.value.trim().toLowerCase().split(/\s+/);
    const collapsed = filter.value === 'all' && !search.value.trim();
    let clientCount = 0;
    let feedCount = 0;
    for (const row of entries) {
      const { role, methods = '', group = '' } = row.dataset;
      const text = [group, ...Array.from(row.children, child => child.textContent)].join(' ').toLowerCase();
      const type = ['all', role, ...methods.split(' ')].includes(filter.value);
      const match = type && words.every(word => text.includes(word));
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
