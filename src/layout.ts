export function formatBytes(bytes: number): string {
  if (!(bytes > 0) || !Number.isFinite(bytes)) return '0 B'
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB', 'EiB']
  const level = Math.max(0, Math.min(Math.floor(Math.log2(bytes) / 10), units.length - 1))
  const value = bytes / 1024 ** level
  return Number(value.toFixed(value >= 100 ? 1 : 2)) + ' ' + units[level]
}

export function percent(n: number, total: number) {
  return total > 0 && Number.isFinite(n) ? Math.min(100, Math.max(0, (n / total) * 100)) : 0
}

export type Tile<T> = { row: T | null; bytes: number; rest: number }
export function visibleTiles<T extends { id: number; bytes: number }>(
  rows: T[],
  total: number,
  children: number,
  width: number,
  height: number,
): Tile<T>[] {
  if (total <= 0 || width <= 0 || height <= 0) return []
  const tiles: Tile<T>[] = []
  let sum = 0
  // Entries arrive in descending order. Keep the first item even in a very flat directory.
  for (const row of rows) {
    if (
      !row.bytes ||
      tiles.length >= 150 ||
      (tiles.length && (row.bytes / total) * width * height < 310)
    )
      break
    tiles.push({ row, bytes: row.bytes, rest: 0 })
    sum += row.bytes
  }
  if (total > sum) {
    tiles.push({ row: null, bytes: total - sum, rest: Math.max(0, children - tiles.length) })
  }
  return tiles
}

type Rect<T> = { item: T; x: number; y: number; width: number; height: number }
export function squarify<T extends { bytes: number }>(
  input: T[],
  width: number,
  height: number,
): Rect<T>[] {
  const out: Rect<T>[] = []
  if (!(width > 0 && height > 0 && Number.isFinite(width * height))) return out
  const rows = input
    .filter((item) => item.bytes > 0 && Number.isFinite(item.bytes))
    .sort((a, b) => b.bytes - a.bytes)
  let amount = rows.reduce((total, row) => total + row.bytes, 0)
  let x = 0,
    y = 0,
    i = 0
  while (i < rows.length && amount > 0 && width > 0 && height > 0) {
    const vertical = width > height
    const short = Math.min(width, height)
    const scale = (width * height) / amount
    // Minimize the worst long:short aspect ratio within each new strip.
    const worst = (sum: number, min: number) => {
      const side = short * short
      const area2 = sum * sum * scale
      return Math.max((side * rows[i].bytes) / area2, area2 / (side * min))
    }
    let end = i + 1,
      sum = rows[i].bytes
    while (
      end < rows.length &&
      worst(sum + rows[end].bytes, rows[end].bytes) <= worst(sum, rows[end - 1].bytes)
    ) {
      sum += rows[end].bytes
      end++
    }
    const strip = ((vertical ? width : height) * sum) / amount
    let offset = 0
    for (let j = i; j < end; j++) {
      const span = j === end - 1 ? short - offset : (short * rows[j].bytes) / sum
      out.push({
        item: rows[j],
        x: x + (vertical ? 0 : offset),
        y: y + (vertical ? offset : 0),
        width: vertical ? strip : span,
        height: vertical ? span : strip,
      })
      offset += span
    }
    if (vertical) {
      x += strip
      width -= strip
    } else {
      y += strip
      height -= strip
    }
    amount -= sum
    i = end
  }
  return out
}
