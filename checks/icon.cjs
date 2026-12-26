const sharp = require('sharp');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');

(async () => {
  const ui = path.join(__dirname, '..', 'ui');
  const svg = fs.readFileSync(path.join(ui, 'logo.svg'), 'utf8');
  // Give the desktop icon a dark tile so the mark stays legible in light Explorer windows.
  const tile = `<defs><linearGradient id="tile" x2=".4" y2="1">
    <stop stop-color="#192849"/><stop offset=".67" stop-color="#090e20"/>
    <stop offset="1" stop-color="#0b1236"/></linearGradient></defs>
    <rect x=".5" y=".5" width="63" height="63" rx="15" fill="url(#tile)" stroke="#273259"/>`;
  const sizes = [16,20,24,32,40,48,64,96,128,256];
  const header = Buffer.alloc(6 + 16 * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  const parts = [header];
  let offset = header.length;
  for (const [index,size] of sizes.entries()) {
    const inset = size <= 24 ? 1 : 3;
    const drawing = svg.replace('</defs>', `</defs>${tile}<g transform="translate(${inset} ${inset}) scale(${1-inset/32})">`)
                       .replace('</svg>', '</g></svg>');
    const data = await sharp(Buffer.from(drawing), {density:576}).resize(size).png().toBuffer();
    const p = 6 + 16*index;
    header[p] = header[p+1] = size % 256;
    header.writeUInt16LE(1, p+4);
    header.writeUInt16LE(32, p+6);
    header.writeUInt32LE(data.length, p+8);
    header.writeUInt32LE(offset, p+12);
    parts.push(data);
    offset += data.length;
  }
  const ico = Buffer.concat(parts);
  assert.equal(ico.length, offset);
  fs.writeFileSync(path.join(ui, 'orbita.ico'), ico);
})().catch(err => {console.error(err); process.exitCode = 1});
