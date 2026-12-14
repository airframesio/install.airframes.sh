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

  button.addEventListener('click', async () => {
    if (copying) return;
    copying = true;
    clearTimeout(resetTimer);
    reset();
    try {
      await navigator.clipboard.writeText(code.textContent);
      label.textContent = 'Copied';
      icon.setAttribute('href', 'images/icons.svg#check');
      message.classList.add('sr-only');
      message.textContent = 'Command copied.';
      resetTimer = setTimeout(reset, 4000);
    } catch {
      if (!row.closest('[hidden]')) {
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
