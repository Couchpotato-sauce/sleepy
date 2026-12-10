// Open the Phoenix access gate in 359207's libapp.so.
//
// The access evaluator returns an indirect Option<bool> through x8. It first
// resolves the `2026-11-phoenix-app-access` experiment, then writes the tag
// (0 = Some(false), 1 = Some(true), 2 = None) and a payload. The evaluator
// starts at 0x219a8d8 and directly references the experiment string at +0x60.
// Writing Some(true) with a zero payload opens the gate; the staff check is
// left stock.
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';

// `mov w9, #1; strb w9, [x8]; str xzr, [x8, #8]; str xzr, [x8, #16]; ret`
const OPEN = [0x52800029, 0x39000109, 0xf900051f, 0xf900091f, 0xd65f03c0];
const GATE_RVA = 0x219a8d8;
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
  if (OPEN.every((word, index) => elf.u32(GATE_RVA + index * 4) === word)) {
    console.log(`[OK] gate already open @ 0x${GATE_RVA.toString(16)}`);
    return;
  }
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
  const tmp = `${libPath}.tmp-${process.pid}-${Date.now()}-${Math.random().toString(16).slice(2)}`;
  try {
    const mode = fs.statSync(libPath).mode;
    fs.writeFileSync(tmp, u8, { mode, flag: 'wx' });
    fs.renameSync(tmp, libPath);
  } catch (err) {
    fs.rmSync(tmp, { force: true });
    throw err;
  }
  console.log(`[OK] gate open @ 0x${GATE_RVA.toString(16)}`);
}

try {
  await main();
} catch (err) {
  console.error(`[FAIL] ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}
