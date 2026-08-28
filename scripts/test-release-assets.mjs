import assert from "node:assert/strict";
import fs from "node:fs";

const mainSource = fs.readFileSync(new URL("../src-tauri/src/main.rs", import.meta.url), "utf8");
const buildSource = fs.readFileSync(new URL("../src-tauri/build.rs", import.meta.url), "utf8");
assert.match(
  mainSource,
  /#!\[cfg_attr\(not\(debug_assertions\), windows_subsystem = "windows"\)\]/,
  "release entry point must use the Windows GUI subsystem",
);
assert.match(
  buildSource,
  /cargo:rerun-if-changed=icons[\\/]icon\.ico/,
  "Cargo must rebuild Windows icon resources when icon.ico changes",
);

const icon = fs.readFileSync(new URL("../src-tauri/icons/icon.ico", import.meta.url));
assert.equal(icon.readUInt16LE(0), 0, "ICO reserved field must be zero");
assert.equal(icon.readUInt16LE(2), 1, "ICO type must be icon");

const imageCount = icon.readUInt16LE(4);
const entries = Array.from({ length: imageCount }, (_, index) => {
  const offset = 6 + index * 16;
  const width = icon[offset] || 256;
  const height = icon[offset + 1] || 256;
  const size = icon.readUInt32LE(offset + 8);
  const imageOffset = icon.readUInt32LE(offset + 12);

  return {
    width,
    height,
    data: icon.subarray(imageOffset, imageOffset + size),
  };
});

for (const size of [16, 32, 48, 256]) {
  assert.ok(
    entries.some((entry) => entry.width === size && entry.height === size),
    "ICO must include a " + size + "x" + size + " image",
  );
}

const largest = entries.find((entry) => entry.width === 256 && entry.height === 256);
assert.ok(largest, "ICO must include a 256x256 image");
assert.equal(
  largest.data.readUInt32LE(0),
  40,
  "icon frames must use uncompressed DIB payloads for Windows resource compatibility",
);
const headerSize = largest.data.readUInt32LE(0);
const width = largest.data.readInt32LE(4);
const dibHeight = largest.data.readInt32LE(8);
const bitCount = largest.data.readUInt16LE(14);
assert.equal(headerSize, 40, "largest icon must use a BITMAPINFOHEADER");
assert.equal(width, 256, "largest DIB must be 256 pixels wide");
assert.equal(dibHeight, width * 2, "largest DIB must include pixel and mask heights");
assert.equal(bitCount, 32, "largest DIB must use 32-bit BGRA pixels");

const height = dibHeight / 2;
const bytesPerPixel = 4;
const rowLength = width * bytesPerPixel;
const pixelData = largest.data.subarray(headerSize, headerSize + height * rowLength);

const visibleColors = new Set();
let hasTransparentPixel = false;
for (let offset = 0; offset < pixelData.length; offset += bytesPerPixel) {
  if (pixelData[offset + 3] > 0) {
    visibleColors.add(pixelData.subarray(offset, offset + 3).toString("hex"));
  } else {
    hasTransparentPixel = true;
  }
}
assert.ok(visibleColors.size >= 3, "largest icon must contain visible colored pixels");
assert.ok(hasTransparentPixel, "largest icon must preserve transparent corners");
