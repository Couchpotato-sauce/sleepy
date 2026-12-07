// Open the Phoenix access gate in 358207's libapp.so.
//
// The access evaluator is the only function that references the
// {"2026-11-phoenix-app-access", 26} table entry. It returns Option<bool>;
// moving 1 into w0 and returning answers Some(true), the same shape the old
// host-library patch used.
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';

const OPEN = [0x52800020, 0xd65f03c0]; // mov w0, #1; ret

async function main() {
  const [libPath, modulePath] = process.argv.slice(2);
  if (!libPath || !modulePath) {
    console.error('[FAIL] usage: libapp-gate.mjs <libapp.so> <arm64.js>');
    process.exit(2);
  }

  const { Elf, one } = await import(pathToFileURL(modulePath).href);
  const EXPERIMENT = '2026-11-phoenix-app-access';
  const u8 = new Uint8Array(fs.readFileSync(libPath));
  const elf = new Elf(u8);
  if (elf.rtype !== 1027) {
    console.error('[FAIL] libapp.so is not arm64');
    process.exit(1);
  }

  const hits = new Set();
  for (const s of elf.findStr(EXPERIMENT)) {
    for (const slot of elf.slotsTo(s)) {
      if (elf.u64(slot + 8) === EXPERIMENT.length) {
        for (const r of elf.refs(slot)) {
          hits.add(elf.func(r)[0]);
        }
      }
    }
  }

  const access = one([...hits], 'access evaluator');
  const [start, end] = elf.func(access);
  if (start !== access || end - access < 8 || end - access > 0x1000) {
    console.error('[FAIL] access evaluator bounds look wrong');
    process.exit(1);
  }
  if (elf.u32(access) === OPEN[0] && elf.u32(access + 4) === OPEN[1]) {
    console.log(`[OK] gate already open @ 0x${access.toString(16)}`);
    return;
  }

  elf.write(access, OPEN);
  const tmp = `${libPath}.tmp-${process.pid}`;
  try {
    const mode = fs.statSync(libPath).mode;
    fs.writeFileSync(tmp, u8, { mode });
    fs.renameSync(tmp, libPath);
  } catch (err) {
    fs.rmSync(tmp, { force: true });
    throw err;
  }
  console.log(`[OK] gate open @ 0x${access.toString(16)}`);
}

try {
  await main();
} catch (err) {
  console.error(`[FAIL] ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}
