// Buduje mod whispy-start. Osobny skrypt, bo Gradle uruchamia się inaczej na Windowsie.
import { spawnSync } from 'node:child_process';

const windows = process.platform === 'win32';
// `sh`, bo pliki wrzucone na GitHuba przez przeglądarkę tracą prawo do uruchamiania.
const [program, ...args] = windows ? ['gradlew.bat', 'build'] : ['sh', 'gradlew', 'build'];
const { status, error } = spawnSync(program, args, {
  cwd: new URL('../mod', import.meta.url),
  stdio: 'inherit',
  shell: windows,
});
if (error) console.error(error.message);
process.exit(status ?? 1);
