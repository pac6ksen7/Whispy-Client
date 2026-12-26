import { app } from './app.svelte';

const DAMPING = 0.7;
const DAMPED = Math.sqrt(1 - DAMPING * DAMPING);
const SETTLE = Math.log(1000) / DAMPING;

/** Sprężyna o tej samej charakterystyce co `--spring` w CSS. */
export function spring(progress: number): number {
  if (progress <= 0) return 0;
  if (progress >= 1) return 1;
  const time = progress * SETTLE;
  const wave = Math.cos(DAMPED * time) + (DAMPING / DAMPED) * Math.sin(DAMPED * time);
  return 1 - Math.exp(-DAMPING * time) * wave;
}

const easeOut = (progress: number) => 1 - (1 - progress) ** 3;

interface MoveOptions {
  x?: number;
  y?: number;
  scale?: number;
  duration?: number;
  delay?: number;
}

/** Bez ruchu, a więc i bez odrysowywania dużych fragmentów okna. */
const fade = (duration: number) => ({
  duration,
  css: (progress: number) => `opacity: ${progress}`,
});

/** Wejście: element wjeżdża sprężyście i się pojawia. Tylko `transform` i `opacity`. */
export function enter(_node: Element, options: MoveOptions = {}) {
  const { x = 0, y = 0, scale = 1, duration = 340, delay = 0 } = options;
  if (!app.motion) return { duration: 0 };
  if (app.simpleEffects) return fade(160);
  return {
    duration,
    delay,
    css: (progress: number) => {
      const position = spring(progress);
      const left = 1 - position;
      const size = scale + (1 - scale) * position;
      return `transform: translate3d(${x * left}px, ${y * left}px, 0) scale(${size}); opacity: ${easeOut(Math.min(1, progress * 1.6))}`;
    },
  };
}

/** Wyjście: krótsze i bez odbicia, żeby nie opóźniać nowej treści. */
export function leave(_node: Element, options: MoveOptions = {}) {
  const { x = 0, y = 0, scale = 1, duration = 160 } = options;
  if (!app.motion) return { duration: 0 };
  if (app.simpleEffects) return fade(150);
  return {
    duration,
    css: (progress: number) => {
      const left = 1 - easeOut(progress);
      const size = scale + (1 - scale) * (1 - left);
      return `transform: translate3d(${x * left}px, ${y * left}px, 0) scale(${size}); opacity: ${progress}`;
    },
  };
}
