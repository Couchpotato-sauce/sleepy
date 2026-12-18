// Open the Phoenix access gate in the current Android target's libapp.so.
//
// The target carries the app-access and desktop-rollout experiments and
// inlines the grant branch: an ADRP+ADD loads the experiment string, a B.EQ
// jumps to it, then `mov w8,#2` and a nearby `strb w8,[xN]` grant access. The
// branch at the target RVA is replaced with NOP. When the prologue or
// experiment check changes, the same shape finder matches exactly one branch
// or fails closed. Older evaluator-based patches are not supported.
import fs from 'node:fs';
import { randomBytes } from 'node:crypto';
import { pathToFileURL } from 'node:url';

const manifest = JSON.parse(
  fs.readFileSync(new URL('./manifest.json', import.meta.url), 'utf8'),
);
const gate = manifest.target.access_gate;
// The inline gate branch in stock libapp.so and the NOP written over it.
const INLINE_GATE_RVA = Number(gate.rva);
const INLINE_GATE_STOCK = Number(gate.stock);
const NOP = 0xd503201f;
const EXPERIMENT = gate.experiment;
const ROLLOUT = gate.rollout;
const EXPECTED_BUILD_ID = manifest.target.libapp_build_id;
// The inline grant: `mov w8,#2` followed by `strb w8,[xN,#imm]`.
const GRANT_MOVE = 0x52800048;
const GRANT_STORE_MASK = 0xffc0001f;
const GRANT_STORE = 0x39000008;

/** The page and register an ADRP names, or null. */
function adrpTarget(word, address) {
  if ((word & 0x9f000000) >>> 0 !== 0x90000000) return null;
  const immlo = (word >>> 29) & 3;
  const immhi = (word >>> 5) & 0x7ffff;
  let raw = (immhi << 2) | immlo;
  if (raw & 0x100000) raw -= 0x200000;
  const page = Math.floor(address / 4096) * 4096 + raw * 4096;
  return [word & 0x1f, page];
}

/** The address an ADD-immediate forms from `base` in `reg`, or null. */
function addImmediate(word, reg, base) {
  if ((word & 0xffc00000) >>> 0 !== 0x91000000) return null;
  if ((word & 0x1f) !== reg || ((word >>> 5) & 0x1f) !== reg) return null;
  return base + ((word >>> 10) & 0xfff);
}

/** The target of a B.EQ, or null. */
function branchEqTarget(word, address) {
  if ((word & 0xff000010) >>> 0 !== 0x54000000 || (word & 0xf) !== 0) return null;
  let raw = (word >>> 5) & 0x7ffff;
  if (raw & 0x40000) raw -= 0x80000;
  return address + raw * 4;
}

/** Inline grant branches in `code` at `addr` whose target is `targets`. */
function findInlineGrant(code, addr, targets) {
  const words = code.length >> 2;
  const word = (i) => {
    const o = i * 4;
    return (code[o] | (code[o + 1] << 8) | (code[o + 2] << 16) | (code[o + 3] << 24)) >>> 0;
  };
  const va = (i) => addr + i * 4;
  const wanted = new Set(targets);
  const refs = new Set();
  for (let i = 0; i + 1 < words; i++) {
    const adrp = adrpTarget(word(i), va(i));
    if (!adrp) continue;
    const full = addImmediate(word(i + 1), adrp[0], adrp[1]);
    if (full !== null && wanted.has(full)) refs.add(va(i));
  }
  if (refs.size === 0) return [];
  const branches = new Set();
  for (let i = 0; i + 1 < words; i++) {
    const dest = branchEqTarget(word(i), va(i));
    if (dest === null || !refs.has(dest)) continue;
    if (word(i + 1) !== GRANT_MOVE) continue;
    let stored = false;
    for (let ahead = 2; ahead <= 5 && i + ahead < words; ahead++) {
      if ((word(i + ahead) & GRANT_STORE_MASK) >>> 0 === GRANT_STORE) stored = true;
    }
    if (stored) branches.add(va(i));
  }
  return [...branches].sort((a, b) => a - b);
}

function selfTest() {
  const check = (actual, expected, what) => {
    if (actual !== expected) throw new Error(`${what}: ${actual} != ${expected}`);
  };
  const adrp = adrpTarget(0x90ff05a1, 0x2194f40);
  check(adrp && adrp[0], 1, 'adrp register');
  check(adrp && adrp[1], 0x248000, 'adrp page');
  check(addImmediate(0x9104b021, 1, 0x248000), 0x24812c, 'add immediate');
  check(addImmediate(0x9104b021, 2, 0x248000), null, 'add wrong register');
  check(branchEqTarget(0x54000140, 0x2194f18), 0x2194f40, 'b.eq target');
  check(branchEqTarget(0x54000141, 0x2194f18), null, 'b.ne rejected');
  const addr = 0x2194f18;
  const words = new Array(12).fill(0xd503201f);
  words[0] = 0x54000140;
  words[1] = GRANT_MOVE;
  words[2] = 0xf900067f;
  words[3] = 0x39000268;
  words[10] = 0x90ff05a1;
  words[11] = 0x9104b021;
  const code = new Uint8Array(words.flatMap((w) => [w & 0xff, (w >>> 8) & 0xff, (w >>> 16) & 0xff, w >>> 24]));
  const found = findInlineGrant(code, addr, [0x24812c]);
  check(found.length, 1, 'inline grant count');
  check(found[0], addr, 'inline grant site');
  check(findInlineGrant(code, addr, [0x999000]).length, 0, 'no false grant');
  console.log('[OK] inline gate self-test');
}

async function main() {
  if (process.argv[2] === '--self-test') {
    selfTest();
    return;
  }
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

  const accessAt = one(elf.findStr(EXPERIMENT), 'access experiment');
  const rolloutAt = one(elf.findStr(ROLLOUT), 'desktop access experiment');
  if (process.env.SLEEPY_GATE_SCAN === '1') {
    const text = elf.sec['.text'];
    if (!text) {
      console.error('[FAIL] libapp.so has no .text');
      process.exit(1);
    }
    const code = u8.subarray(text.off, text.off + text.size);
    const found = findInlineGrant(code, text.addr, [accessAt, rolloutAt]);
    console.log(`[SCAN] inline grant branches: ${found.length}`);
    for (const site of found) console.log(`[SCAN] branch @ 0x${site.toString(16)}`);
    return;
  }
  const note = elf.sec['.note.gnu.build-id'];
  if (!note || note.size < 12) {
    console.error('[FAIL] libapp.so has no GNU build ID note');
    process.exit(1);
  }
  const noteView = new DataView(u8.buffer, u8.byteOffset + note.off, note.size);
  const namesz = noteView.getUint32(0, true);
  const descsz = noteView.getUint32(4, true);
  const noteType = noteView.getUint32(8, true);
  const descOff = 12 + Math.ceil(namesz / 4) * 4;
  if (noteType !== 3 || descOff + descsz > note.size ||
      Buffer.from(u8.subarray(note.off + 12, note.off + 12 + namesz)).toString('binary') !== 'GNU\0') {
    console.error('[FAIL] libapp.so build ID note is malformed');
    process.exit(1);
  }
  const buildId = Buffer.from(u8.subarray(note.off + descOff, note.off + descOff + descsz)).toString('hex');
  if (buildId !== EXPECTED_BUILD_ID) {
    console.error(`[FAIL] libapp.so build ID ${buildId || 'missing'} does not match the current target`);
    process.exit(1);
  }
  const text = elf.sec['.text'];
  if (!text) {
    console.error('[FAIL] libapp.so has no .text');
    process.exit(1);
  }
  if (elf.u32(INLINE_GATE_RVA) === NOP) {
    if (elf.u32(INLINE_GATE_RVA + 4) !== GRANT_MOVE) {
      console.error('[FAIL] libapp.so has an unexpected instruction after the NOP gate');
      process.exit(1);
    }
    console.log(`[OK] inline access grant already skipped @ 0x${INLINE_GATE_RVA.toString(16)}`);
    return;
  }
  const code = u8.subarray(text.off, text.off + text.size);
  const branches = findInlineGrant(code, text.addr, [accessAt, rolloutAt]);
  if (branches.length !== 1) {
    if (branches.length === 0) {
      console.error('[FAIL] inline access grant branch not found');
    } else {
      console.error(`[FAIL] inline access gate matched ${branches.length} branches`);
    }
    process.exit(1);
  }
  if (branches[0] !== INLINE_GATE_RVA || elf.u32(INLINE_GATE_RVA) !== INLINE_GATE_STOCK) {
    console.error(
      `[FAIL] inline access grant moved to 0x${branches[0].toString(16)}; expected 0x${INLINE_GATE_RVA.toString(16)}`,
    );
    process.exit(1);
  }
  elf.write(INLINE_GATE_RVA, [NOP]);
  console.log(`[OK] inline access grant skipped @ 0x${INLINE_GATE_RVA.toString(16)}`);
  const tmp = `${libPath}.tmp-${process.pid}-${randomBytes(6).toString('hex')}`;
  let created = false;
  try {
    const mode = fs.statSync(libPath).mode;
    fs.writeFileSync(tmp, u8, { mode, flag: 'wx' });
    created = true;
    fs.renameSync(tmp, libPath);
    created = false;
  } catch (err) {
    if (created) fs.rmSync(tmp, { force: true });
    throw err;
  }
}

try {
  await main();
} catch (err) {
  console.error(`[FAIL] ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
}
