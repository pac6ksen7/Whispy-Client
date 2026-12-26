import { mount } from 'svelte';

import App from './App.svelte';
import { app } from './lib/app.svelte';
import { drop } from './lib/drop.svelte';
import { game } from './lib/game.svelte';
import { ipc } from './lib/ipc';
import './styles/tokens.css';
import './styles/base.css';

async function start(): Promise<void> {
  try {
    const boot = await ipc.bootstrap();
    app.init(boot);
    game.init(boot);
  } catch (error) {
    app.fail(error);
  }

  const target = document.getElementById('app');
  if (!target) return;
  mount(App, { target });

  // Ukryte okno nie rysuje klatek, więc najpierw je pokazujemy, a potem mierzymy.
  await ipc.showWindow();
  requestAnimationFrame(() => requestAnimationFrame(() => void ipc.firstFrame()));
  await app.watchWindow();
  await drop.watch();
}

void start().catch((error: unknown) => app.fail(error));
