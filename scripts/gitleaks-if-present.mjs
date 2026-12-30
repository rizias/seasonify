import { execFileSync } from 'node:child_process';

const staged = process.argv.includes('--staged');
const args = staged
  ? ['protect', '--staged', '--redact']
  : ['detect', '--no-git', '--redact'];

try {
  execFileSync('gitleaks', args, { stdio: 'inherit' });
} catch (err) {
  if (err && err.code === 'ENOENT') {
    console.log('gitleaks-if-present: gitleaks binary not installed - secret scan SKIPPED.');
    process.exit(0);
  }
  process.exit(err?.status ?? 1);
}
