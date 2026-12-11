// Open the Phoenix access gate in 359209's libapp.so.
//
// 359209 carries both 2026-11-phoenix-app-access and the desktop rollout
// experiment. Vendicated's patcher resolves the function every experiment
// pointer reaches: 0xcdc364. Patching its entry to `mov w0,#1; ret` opens the
// gate; the older fixed Option-returning site at 0x217b834 is left stock.
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';

// `mov w0, #1; ret` for the boolean access evaluator.
const RETURN_TRUE = [0x52800020, 0xd65f03c0];
const ACCESS_RVA = 0xcdc364;
const ACCESS_HEAD = [0xd10303ff, 0xa9087bfd];
// Undo the two experimental patches from the failed 359209 attempt.
const OLD_OPEN_RVA = 0x217b834;
const OLD_OPEN = [0x52800029, 0x39000109, 0xf900051f, 0xf900091f, 0xd65f03c0];
const OLD_OPEN_STOCK = [0xd10203ff, 0xa9047bfd, 0xf9002bf7, 0xa90657f6, 0xa9074ff4];
const OLD_BOOL_RVA = 0xcdc344;
const OLD_BOOL = [0x52800020, 0xd65f03c0];
const OLD_BOOL_STOCK = [0xa9bf7bfd, 0x910003fd];
const EXPERIMENT = '2026-11-phoenix-app-access';
const ROLLOUT = '2026-12-phoenix-app-access-desktop';

async function main() {
  const [libPath, modulePath] = process.argv.slice(2);
  if (!libPath || !modulePath) {
    console.error('[FAIL] usage: libapp-gate.mjs <libapp.so> <arm64.js>');
    process.exit(2);
  }

  const { Elf, one } = await import(pathToFileURL(modulePath).href);
  const u8 = new Uint8Array(fs.readFileSync(libPath));
  const elf = new Elf(u8);
  if (elf.rtype !== 1027) {
    console.error('[FAIL] libapp.so is not arm64');
    process.exit(1);
  }

  one(elf.findStr(EXPERIMENT), 'access experiment');
  one(elf.findStr(ROLLOUT), 'desktop access experiment');
  let changed = false;
  if (OLD_OPEN.every((word, index) => elf.u32(OLD_OPEN_RVA + index * 4) === word)) {
    elf.write(OLD_OPEN_RVA, OLD_OPEN_STOCK);
    changed = true;
    console.log('[OK] restored the old Option evaluator');
  }
  if (OLD_BOOL.every((word, index) => elf.u32(OLD_BOOL_RVA + index * 4) === word)) {
    elf.write(OLD_BOOL_RVA, OLD_BOOL_STOCK);
    changed = true;
    console.log('[OK] restored the old wrapper');
  }
  if (elf.u32(ACCESS_RVA) !== RETURN_TRUE[0]) {
    if (elf.u32(ACCESS_RVA) !== ACCESS_HEAD[0] || elf.u32(ACCESS_RVA + 4) !== ACCESS_HEAD[1]) {
      console.error('[FAIL] boolean access evaluator prologue changed');
      process.exit(1);
    }
    elf.write(ACCESS_RVA, RETURN_TRUE);
    changed = true;
    console.log(`[OK] access gate open @ 0x${ACCESS_RVA.toString(16)}`);
  } else {
    console.log('[OK] access gate already open');
  }
  if (!changed) {
    return;
  }
  const tmp = `${libPath}.tmp-${process.pid}-${Date.now()}-${Math.random().toString(16).slice(2)}`;
  try {
    const mode = fs.statSync(libPath).mode;
    fs.writeFileSync(tmp, u8, { mode, flag: 'wx' });
    fs.renameSync(tmp, libPath);
  } catch (err) {
    fs.rmSync(tmp, { force: true });
    throw err;
  }
}

try {
  await main();
} catch (err) {
  console.error(`[FAIL] ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}
