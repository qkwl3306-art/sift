import { describe, it, expect } from 'vitest'
import { squarify, visibleTiles, formatBytes, percent } from '../src/layout'
describe('Space map', () => {
  it('uses proportional area and does not overlap', () => {
    const row = [160, 90, 40, 11, 2, 1, 0].map((bytes, id) => ({ bytes, id }))
    for (const [w, h] of [
      [740, 431],
      [15, 280],
      [640, 740],
    ]) {
      const tiles = squarify(row, w, h)
      expect(tiles).toHaveLength(6)
      for (const r of tiles) {
        expect(r.width * r.height).toBeCloseTo((w * h * r.item.bytes) / 304, 4)
        expect(r.x + r.width).toBeLessThanOrEqual(w + 1e-6)
        expect(r.y + r.height).toBeLessThanOrEqual(h + 1e-6)
        for (const other of tiles.filter((t) => t !== r)) {
          const dw = Math.min(r.x + r.width, other.x + other.width) - Math.max(r.x, other.x)
          const dh = Math.min(r.y + r.height, other.y + other.height) - Math.max(r.y, other.y)
          expect(Math.min(dw, dh)).toBeLessThan(1e-6)
        }
      }
    }
  })
  it('bounds tiny rectangles while conserving bytes and count', () => {
    const input = [
      { bytes: 9000, id: 1 },
      ...Array.from({ length: 200 }, (_, i) => ({ bytes: 1, id: i + 2 })),
    ]
    const tiles = visibleTiles(input, 9500, 501, 600, 300)
    expect(tiles.reduce((s, t) => s + t.bytes, 0)).toBe(9500)
    expect(tiles.length).toBeLessThan(100)
    expect(tiles.at(-1)?.rest).toBe(500)
  })
  it('preserves a paged multi-million-entry total and finite geometry at very different aspect ratios', () => {
    const entries = Array.from({ length: 100 }, (_, id) => ({
      id,
      bytes: Math.max(1, Math.round(9e11 / (id + 1) ** 2)),
    }))
    const total = entries.reduce((n, e) => n + e.bytes, 0) + 3_999_900 * 4096
    for (const [w, h] of [
      [368, 400],
      [1920, 882],
      [4096, 100],
      [50, 2048],
    ]) {
      const filtered = visibleTiles(entries, total, 4_000_000, w, h)
      expect(filtered.length).toBeLessThanOrEqual(151)
      expect(filtered.reduce((n, t) => n + (t.row ? 1 : t.rest), 0)).toBe(4_000_000)
      const rects = squarify(filtered, w, h)
      expect(rects.length).toBe(filtered.length)
      expect(rects.reduce((n, t) => n + t.width * t.height, 0)).toBeCloseTo(w * h, 3)
      for (const r of rects) expect(r.width > 0 && r.height > 0 && Number.isFinite(r.x + r.y)).toBe(true)
    }
  })
  it('handles empty, zero-sized, and invalid dimensions', () => {
    expect(squarify([{ bytes: 0 }], 400, 200)).toEqual([])
    expect(squarify([{ bytes: 4 }], 0, 200)).toEqual([])
    expect(visibleTiles([], 0, 0, 10, 100)).toEqual([])
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(1536)).toBe('1.5 KiB')
    expect(percent(1, 0)).toBe(0)
    expect(percent(120, 100)).toBe(100)
  })
})

import { withPaths, type WireDirectory } from '../src/wire'
it('reconstructs long display paths without sending names back to Rust', () => {
  const row = { id: 2, name: '中文, 目录', dir: true, bytes: 3, files: 1, skipped: 0, protected: null }
  for (const [base, expected] of [
    ['C:\\', 'C:\\中文, 目录'],
    ['E:\\repo', 'E:\\repo\\中文, 目录'],
    ['/home/user', '/home/user/中文, 目录'],
    ['/', '/中文, 目录'],
  ]) {
    const native = { path: base, rows: [row], tiles: [row] } as WireDirectory
    const shown = withPaths(native)
    expect(shown.rows[0].path).toBe(expected)
    expect(shown.tiles[0].path).toBe(expected)
    expect('path' in row).toBe(false)
  }
})
it('limits the map to its largest 150 entries and one aggregate', () => {
  const many = Array.from({ length: 240 }, (_, i) => ({ id: i, bytes: 1 }))
  const tiles = visibleTiles(many, 240, many.length, 900, 680)
  expect(tiles).toHaveLength(151)
  expect(tiles.at(-1)?.rest).toBe(90)
  expect(tiles.reduce((n, t) => n + t.bytes, 0)).toBe(240)
})
