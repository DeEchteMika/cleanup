// Maakt alle iconen uit icon.svg, met icon-small.svg voor de kleine formaten.
// Gebruik: node scripts/icons.mjs

import { execSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";

const out = "src-tauri/icons";
const temp = fs.mkdtempSync(path.join(os.tmpdir(), "cleanup-icons-"));
const png = (svg, sizes) => {
  const folder = path.join(temp, path.basename(svg, ".svg"));
  execSync(`npx tauri icon ${svg} -o "${folder}" ${sizes.map((n) => `-p ${n}`).join(" ")}`, { stdio: "ignore" });
  return sizes.map((size) => ({ size, data: fs.readFileSync(path.join(folder, `${size}x${size}.png`)) }));
};

execSync(`npx tauri icon icon.svg -o ${out}`, { stdio: "ignore" });
for (const extra of ["android", "ios"]) fs.rmSync(path.join(out, extra), { recursive: true, force: true });

/** De pixels uit een PNG met 8 bits RGBA, zoals Tauri die maakt. */
function pixels(data, size) {
  if (data[24] !== 8 || data[25] !== 6 || data[28] !== 0) throw new Error("Onverwachte PNG");
  const parts = [];
  for (let at = 8; at < data.length; at += 12 + data.readUInt32BE(at)) {
    if (data.toString("latin1", at + 4, at + 8) === "IDAT") parts.push(data.subarray(at + 8, at + 8 + data.readUInt32BE(at)));
  }
  const raw = zlib.inflateSync(Buffer.concat(parts));
  const line = size * 4;
  const rows = Buffer.alloc(line * size);
  for (let y = 0; y < size; y++) {
    const filter = raw[y * (line + 1)];
    for (let x = 0; x < line; x++) {
      const a = x >= 4 ? rows[y * line + x - 4] : 0;
      const b = y ? rows[(y - 1) * line + x] : 0;
      const c = x >= 4 && y ? rows[(y - 1) * line + x - 4] : 0;
      const [pa, pb, pc] = [Math.abs(b - c), Math.abs(a - c), Math.abs(a + b - 2 * c)];
      const paeth = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      rows[y * line + x] = raw[y * (line + 1) + 1 + x] + [0, a, b, (a + b) >> 1, paeth][filter];
    }
  }
  return rows;
}

/** De klassieke vorm in een .ico: BGRA van onder naar boven, met een masker erachter. */
function bitmap({ size, data }) {
  const rgba = pixels(data, size);
  const mask = Math.ceil(size / 32) * 4;
  const out = Buffer.alloc(40 + size * size * 4 + mask * size);
  out.writeUInt32LE(40, 0);
  out.writeInt32LE(size, 4);
  out.writeInt32LE(size * 2, 8);
  out.writeUInt16LE(1, 12);
  out.writeUInt16LE(32, 14);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const from = (y * size + x) * 4;
      const to = 40 + ((size - 1 - y) * size + x) * 4;
      [out[to], out[to + 1], out[to + 2], out[to + 3]] = [rgba[from + 2], rgba[from + 1], rgba[from], rgba[from + 3]];
      if (!rgba[from + 3]) out[40 + size * size * 4 + (size - 1 - y) * mask + (x >> 3)] |= 0x80 >> (x & 7);
    }
  }
  return out;
}

// Tauri gebruikt de eerste voor het venster, daarom staat 32 vooraan.
const images = [...png("icon-small.svg", [32, 16, 20, 24]), ...png("icon.svg", [40, 48, 64, 128, 256])];
fs.writeFileSync(path.join(out, "32x32.png"), images[0].data);
// Oude programma's kunnen geen PNG in een icoon lezen; alleen het grootste blijft zo.
for (const image of images) if (image.size < 256) image.data = bitmap(image);
const head = Buffer.alloc(6 + 16 * images.length);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(images.length, 4);
let offset = head.length;
images.forEach(({ size, data }, i) => {
  const at = 6 + 16 * i;
  head[at] = head[at + 1] = size % 256; // 0 betekent 256
  head.writeUInt16LE(1, at + 4);
  head.writeUInt16LE(32, at + 6);
  head.writeUInt32LE(data.length, at + 8);
  head.writeUInt32LE(offset, at + 12);
  offset += data.length;
});
fs.writeFileSync(path.join(out, "icon.ico"), Buffer.concat([head, ...images.map((i) => i.data)]));
fs.rmSync(temp, { recursive: true });
// Cargo merkt een nieuw icoon niet op. Zo bouwt hij het toch opnieuw in het programma.
fs.utimesSync("src-tauri/build.rs", new Date(), new Date());
console.log(`icon.ico met ${images.map((i) => i.size).join(", ")}`);
