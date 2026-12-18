import type { Directory, Item } from './api'
type WireItem = Omit<Item, 'path'>
export type WireDirectory = Omit<Directory, 'rows' | 'tiles'> & { rows: WireItem[]; tiles: WireItem[] }

// The native boundary sends the directory path once. Child paths below are
// for labels and tooltips only: no command accepts a browser-supplied path.
export function withPaths(data: WireDirectory): Directory {
  const separator = /^[a-z]:|^\\\\/i.test(data.path) ? '\\' : '/'
  const prefix = data.path.endsWith(separator) ? data.path : data.path + separator
  const decorate = (item: WireItem): Item => ({ ...item, path: prefix + item.name })
  return { ...data, rows: data.rows.map(decorate), tiles: data.tiles.map(decorate) }
}
