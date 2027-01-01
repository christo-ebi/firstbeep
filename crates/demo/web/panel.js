// What visitors see of the demo: a button that says that the data is simulated,
// the scenarios behind it, and a line about the one that is played. Uses the
// looks of the app.
(() => {
  const demo = window.firstbeepDemo;
  const SEEN = 'demo.seen';
  const STANDARDS = [['pus', 'PUS'], ['cfs', 'cFS'], ['fprime', 'F´']];
  const ICONS = {
    down: '<path d="m7 10 5 5 5-5"/>',
    play: '<path d="M8 5.5v13l10.5-6.5z"/>',
    stop: '<rect x="7" y="7" width="10" height="10" rx="1.5"/>',
    close: '<path d="m6 6 12 12M18 6 6 18"/>',
  };
  const icon = (name) => make('span', { className: 'demo-icon', innerHTML: `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name]}</svg>` });

  function make(tag, props = {}, ...children) {
    const element = Object.assign(document.createElement(tag), props);
    element.append(...children);
    return element;
  }

  let scenarios = new Map();
  /** The one that is played, or was last. */
  let shown;
  let left = 0;
  /** Counts down in the line. */
  const clock = make('span', { className: 'chip sim' });

  const chip = make('button', {
    type: 'button',
    className: 'chip sim',
    title: 'The spacecraft is simulated. Click to play a scenario',
    onclick: () => panel.togglePopover(),
  }, 'Simulated', make('span', { className: 'desk', textContent: ' data' }), icon('down'));
  const panel = make('div', { className: 'pop menu sim-pop' });
  panel.popover = 'auto';
  const line = make('div', { className: 'demo-line' });
  line.hidden = true;
  line.setAttribute('role', 'status');

  // Next to its button, which has another place on each screen.
  panel.addEventListener('beforetoggle', () => {
    const { right, bottom } = chip.getBoundingClientRect();
    const room = document.documentElement.clientWidth - right;
    panel.style.cssText = `right:${Math.max(room, 12)}px; left:auto; top:${bottom + 6}px`;
  });

  function play(id) {
    panel.hidePopover();
    demo.keep(SEEN, '1');
    demo.play(id);
    shown = scenarios.get(id);
    left = 1;
    drawLine();
  }

  function drawPanel(groups) {
    const row = ({ id, title, about, look }) => make('a', {
      // The first place to look at opens by itself.
      href: demo.link(look[0].page),
      className: 'menu-row',
      onclick: () => play(id),
    }, make('span', {}, make('b', { textContent: title }), make('small', { textContent: about })));
    const group = ({ title, scenarios: all }, number) => {
      const details = make('details', { open: number === 0 }, make('summary', { textContent: `${title} (${all.length})` }), ...all.map(row));
      details.name = 'demo-groups';
      return details;
    };
    const standard = ([key, label]) => make('button', {
      type: 'button',
      className: key === demo.standard ? 'on' : '',
      textContent: label,
      title: 'Starts the demo again in this packet standard',
      onclick: () => demo.useStandard(key),
    });
    panel.replaceChildren(
      make('p', { textContent: 'No real spacecraft is connected, so nothing can break. Play a scenario to see what FirstBeep does.' }),
      ...groups.map(group),
      make('div', { className: 'demo-standard' }, make('span', { textContent: 'Packet standard' }), make('div', { className: 'seg' }, ...STANDARDS.map(standard))),
      make('a', { className: 'demo-licence', href: demo.link('/licenses.txt'), target: '_blank', textContent: 'FirstBeep is free software under the GNU AGPL' }),
    );
  }

  function tick() {
    clock.textContent = left > 0 ? `Scenario, ${left} s` : 'Scenario is over';
  }

  function drawLine() {
    line.hidden = !shown;
    if (!shown) return;
    const isOver = left <= 0;
    tick();
    const places = shown.look.map(({ page, text }) => make('li', {}, make('a', { href: demo.link(page), textContent: text })));
    line.replaceChildren(
      make('div', { className: 'demo-head' },
        clock,
        make('b', { textContent: shown.title }),
        make('span', { className: 'demo-about', textContent: shown.about }),
        isOver
          ? make('button', { type: 'button', className: 'btn', onclick: () => play(shown.id) }, icon('play'), 'Play again')
          : make('button', { type: 'button', className: 'btn', onclick: () => demo.stop() }, icon('stop'), 'Stop'),
        make('button', { type: 'button', className: 'icon-btn small', ariaLabel: 'Close', onclick: () => { demo.stop(); shown = undefined; drawLine(); } }, icon('close'))),
      make('ul', {}, ...places),
    );
  }

  function drawWelcome() {
    const close = () => { demo.keep(SEEN, '1'); line.hidden = true; };
    line.hidden = false;
    line.replaceChildren(make('div', { className: 'demo-head' },
      make('b', { textContent: 'Welcome to FirstBeep' }),
      make('span', { className: 'demo-about', textContent: 'Meet Pip-1, a small simulated satellite. Look around, send commands, or play a scenario.' }),
      make('button', { type: 'button', className: 'btn solid', onclick: () => { close(); panel.showPopover(); } }, icon('play'), 'Play a scenario'),
      make('button', { type: 'button', className: 'icon-btn small', ariaLabel: 'Close', onclick: close }, icon('close'))));
  }

  /** Puts everything into the app, as soon as that is there. */
  function place() {
    const top = document.querySelector('.top');
    const clock = top?.querySelector('.top-right > time');
    if (!clock || chip.isConnected) return;
    clock.before(chip);
    top.after(line);
    document.body.append(panel);
    const wanted = new URLSearchParams(location.search).get('play');
    if (scenarios.has(wanted)) play(wanted);
    else if (!demo.read(SEEN)) drawWelcome();
  }

  demo.listen((message) => {
    if (message.what === 'scenarios') {
      scenarios = new Map(message.groups.flatMap((group) => group.scenarios).map((one) => [one.id, one]));
      drawPanel(message.groups);
    } else if (message.what === 'playing') {
      const now = message.id ? scenarios.get(message.id) : shown;
      // Only drawn anew if something else is there, or a click could miss its button.
      const isSame = now === shown && (message.left > 0) === (left > 0);
      [left, shown] = [message.left, now];
      if (isSame) tick(); else drawLine();
    }
  });
  addEventListener('DOMContentLoaded', () => {
    new MutationObserver(place).observe(document.body, { childList: true, subtree: true });
  });
})();
