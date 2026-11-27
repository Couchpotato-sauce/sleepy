#!/usr/bin/env node
// Prints the gateway registry anchor and GNU build ID of an Android Phoenix
// host library as JSON, for native-sink.py to write into libplg's config block.

import { readFileSync } from 'node:fs';
import { Elf, findRegistrySlots } from './phoenix-unlock/web/lib/arm64.js';

const path = process.argv[2];
if (!path) {
  console.error('usage: registry-anchor.mjs <liblibdiscord_wasm_host.so>');
  process.exit(2);
}
const bytes = readFileSync(path);
const u8 = new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength);
const elf = new Elf(u8);
const note = elf.sec['.note.gnu.build-id'];
if (!note) {
  console.error('host library has no GNU build ID');
  process.exit(1);
}
const view = new DataView(u8.buffer, u8.byteOffset + note.off);
const [nameSize, descSize] = [view.getUint32(0, true), view.getUint32(4, true)];
const at = note.off + 12 + ((nameSize + 3) & ~3);
const build = u8.slice(at, at + descSize);
const anchor = findRegistrySlots(u8, ['MESSAGE_CREATE']).MESSAGE_CREATE;
console.log(
  JSON.stringify({
    buildId: Buffer.from(build).toString('hex'),
    anchor,
  }),
);
