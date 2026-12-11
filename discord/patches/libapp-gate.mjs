// Open the Phoenix access gate in 359209's libapp.so.
//
// 359209 carries both 2026-11-phoenix-app-access and the desktop rollout
// experiment. The boolean evaluator every experiment pointer reaches starts at
// 0xcdc344, so it is patched to `mov w0,#1; ret`; the older Option-returning
// evaluator at 0x217b834 is kept as a second path. The staff check is left
// stock.
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';

// `mov w9, #1; strb w9, [x8]; str xzr, [x8, #8]; str xzr, [x8, #16]; ret`
const OPEN = [0x52800029, 0x39000109, 0xf900051f, 0xf900091f, 0xd65f03c0];
// `mov w0, #1; ret` for the boolean access evaluator.
const RETURN_TRUE = [0x52800020, 0xd65f03c0];
const ACCESS_RVA = 0xcdc344;
const ACCESS_HEAD = [0xa9bf7bfd, 0x910003fd];
const GATE_RVA = 0x217b834;
const PROLOGUE = [0xd10203ff, 0xa9047bfd];
const EXPERIMENT = '2026-11-phoenix-app-access';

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

  const string = one(elf.findStr(EXPERIMENT), 'access experiment');
  let changed = false;
  // The boolean gate is the function every access experiment pointer reaches;
  // the older fixed Option-returning evaluator alone does not open 359209.
  if (elf.u32(ACCESS_RVA) !== RETURN_TRUE[0]) {
    if (elf.u32(ACCESS_RVA) !== ACCESS_HEAD[0] || elf.u32(ACCESS_RVA + 4) !== ACCESS_HEAD[1]) {
      console.error('[FAIL] boolean access evaluator prologue changed');
      process.exit(1);
    }
    elf.write(ACCESS_RVA, RETURN_TRUE);
    changed = true;
    console.log(`[OK] access bool gate open @ 0x${ACCESS_RVA.toString(16)}`);
  } else {
    console.log('[OK] access bool gate already open');
  }
  if (OPEN.every((word, index) => elf.u32(GATE_RVA + index * 4) === word)) {
    console.log(`[OK] gate already open @ 0x${GATE_RVA.toString(16)}`);
  } else {
    if (elf.u32(GATE_RVA) !== PROLOGUE[0] || elf.u32(GATE_RVA + 4) !== PROLOGUE[1]) {
      console.error('[FAIL] access evaluator prologue changed');
      process.exit(1);
    }
    const inside = elf.refs(string).some((r) => r >= GATE_RVA && r < GATE_RVA + 0x200);
    if (!inside) {
      console.error('[FAIL] access evaluator no longer references the experiment');
      process.exit(1);
    }
    elf.write(GATE_RVA, OPEN);
    changed = true;
    console.log(`[OK] gate open @ 0x${GATE_RVA.toString(16)}`);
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
