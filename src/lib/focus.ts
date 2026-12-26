import { tick } from 'svelte';

/** Wyłączony przycisk nie przyjmuje fokusu, więc najpierw musi się odświeżyć. */
export async function focus(element: Element | null): Promise<void> {
  await tick();
  if (element instanceof HTMLElement) element.focus();
}
