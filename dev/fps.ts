/**
 * Pomiar płynności w prawdziwym oknie launchera. Uruchomienie:
 * cargo tauri dev --config '{"build":{"devUrl":"http://127.0.0.1:1420/dev/fps.html"}}'
 */
import '../src/main';

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function record(ms: number): Promise<number[]> {
  const times: number[] = [];
  const end = performance.now() + ms;
  await new Promise<void>((resolve) => {
    const tick = (now: number) => {
      times.push(now);
      if (now < end) requestAnimationFrame(tick);
      else resolve();
    };
    requestAnimationFrame(tick);
  });
  return times.slice(1).map((time, index) => time - times[index]!);
}

function summary(name: string, frames: number[]): string {
  const sorted = [...frames].sort((a, b) => a - b);
  const at = (part: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * part))]!;
  const total = frames.reduce((sum, frame) => sum + frame, 0);
  const slow = frames.filter((frame) => frame > 12.5).length;
  return `${name}: ${(frames.length / (total / 1000)).toFixed(0)} kl./s, mediana ${at(0.5).toFixed(1)} ms, p95 ${at(0.95).toFixed(1)} ms, najdłuższa ${at(1).toFixed(1)} ms, klatki > 12,5 ms: ${slow}/${frames.length}`;
}

await pause(3000);
const lines = [summary('spoczynek', await record(3000))];

const tabs = () => [...document.querySelectorAll<HTMLElement>('[role=tab]')];
for (const round of [1, 2]) {
  const frames: number[] = [];
  for (const index of [1, 2, 3, 2, 1, 0]) {
    tabs()[index]?.click();
    frames.push(...(await record(400)));
  }
  lines.push(summary(`zakładki, runda ${round}`, frames));
}

const box = document.createElement('pre');
box.textContent = lines.join('\n');
Object.assign(box.style, {
  position: 'fixed', zIndex: '99', left: '20px', bottom: '20px', margin: '0', padding: '14px',
  background: '#000', color: '#fff', font: '13px monospace', borderRadius: '12px',
});
document.body.append(box);
