// Generate a multi-resolution ICO directly from the project's geometric mark.
import { writeFileSync } from 'node:fs'
import { crc32, deflateSync } from 'node:zlib'
const sizes = [16, 32, 48, 64, 128, 256]
const header = Buffer.alloc(6 + 16 * sizes.length)
header.writeUInt16LE(1, 2)
header.writeUInt16LE(sizes.length, 4)
let offset = header.length
const images = sizes.map((s, i) => {
  const p = 6 + i * 16,
    out = Buffer.alloc(40 + s * s * 4 + Math.ceil(s / 32) * 4 * s)
  header[p] = header[p + 1] = s % 256
  header.writeUInt16LE(1, p + 4)
  header.writeUInt16LE(32, p + 6)
  header.writeUInt32LE(out.length, p + 8)
  header.writeUInt32LE(offset, p + 12)
  offset += out.length
  out.writeUInt32LE(40)
  out.writeUInt32LE(s, 4)
  out.writeUInt32LE(2 * s, 8)
  out.writeUInt16LE(1, 12)
  out.writeUInt16LE(32, 14)
  out.writeUInt32LE(s * s * 4, 20)
  function rect(x, y, l, t, r, b, k) {
    return Math.hypot(Math.max(l + k - x, 0, x - r + k), Math.max(t + k - y, 0, y - b + k)) <= k
  }
  for (let y = 0; y < s; y++)
    for (let x = 0; x < s; x++) {
      const u = (x + 0.5) / s,
        v = (y + 0.5) / s
      let c = rect(u, v, 0.015, 0.015, 0.985, 0.985, 0.225) ? 0xff21233d : 0
      if (rect(u, v, 0.168, 0.173, 0.498, 0.825, 0.047)) c = 0xffad9aff
      if (rect(u, v, 0.556, 0.173, 0.835, 0.481, 0.047)) c = 0xffa7ecd8
      if (rect(u, v, 0.556, 0.542, 0.835, 0.825, 0.047)) c = 0xffffc59a
      out.writeUInt32LE(c, 40 + ((s - y - 1) * s + x) * 4)
    }
  return out
})
writeFileSync('src-tauri/icons/icon.ico', Buffer.concat([header, ...images]))

// Reuse the same pixels for the non-Windows icon. No image services or remote assets.
const side = sizes.at(-1)
const bitmap = images.at(-1)
const stride = 1 + side * 4
const pixels = Buffer.alloc(stride * side)
for (let y = 0; y < side; y++) {
  for (let x = 0; x < side; x++) {
    const src = 40 + ((side - y - 1) * side + x) * 4
    const dst = y * stride + 1 + x * 4
    pixels[dst] = bitmap[src + 2]
    pixels[dst + 1] = bitmap[src + 1]
    pixels[dst + 2] = bitmap[src]
    pixels[dst + 3] = bitmap[src + 3]
  }
}
function chunk(kind, data) {
  const result = Buffer.alloc(data.length + 12)
  result.writeUInt32BE(data.length)
  result.write(kind, 4, 'ascii')
  data.copy(result, 8)
  result.writeUInt32BE(crc32(result.subarray(4, data.length + 8)), data.length + 8)
  return result
}
const info = Buffer.alloc(13)
info.writeUInt32BE(side, 0)
info.writeUInt32BE(side, 4)
info[8] = 8
info[9] = 6
writeFileSync(
  'src-tauri/icons/icon.png',
  Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', info),
    chunk('IDAT', deflateSync(pixels)),
    chunk('IEND', Buffer.alloc(0)),
  ]),
)
