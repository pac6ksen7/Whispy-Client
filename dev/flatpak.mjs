// Pakuje zbudowany program do pliku .flatpak. Najpierw potrzebne jest `cargo tauri build`.
import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const ID = 'io.github.pac6ksen7.Whispy-Client';
const FLATHUB = 'https://dl.flathub.org/repo/flathub.flatpakrepo';

const root = fileURLToPath(new URL('..', import.meta.url));
const { version } = JSON.parse(readFileSync(`${root}/package.json`, 'utf8'));
const work = 'src-tauri/target/flatpak';
const target = 'src-tauri/target/release/bundle/flatpak';

function run(program, ...args) {
  const { status, error } = spawnSync(program, args, { cwd: root, stdio: 'inherit' });
  if (error) console.error(error.message);
  if (status !== 0) process.exit(status ?? 1);
}

mkdirSync(`${root}/${work}`, { recursive: true });
mkdirSync(`${root}/${target}`, { recursive: true });
run('flatpak', 'remote-add', '--user', '--if-not-exists', 'flathub', FLATHUB);
run(
  'flatpak-builder',
  '--user',
  '--install-deps-from=flathub',
  '--force-clean',
  '--disable-rofiles-fuse',
  `--state-dir=${work}/state`,
  `--repo=${work}/repo`,
  `${work}/build`,
  `flatpak/${ID}.yml`,
);
// Adres Flathuba w paczce pozwala pobrać z niego środowisko GNOME także wtedy, gdy nikt go
// wcześniej w systemie nie dodał.
const file = `${target}/Whispy-Client-${version}-x86_64.flatpak`;
run('flatpak', 'build-bundle', `--runtime-repo=${FLATHUB}`, `${work}/repo`, file, ID, 'stable');
console.log(file);
