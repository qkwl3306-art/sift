// Disposable Vite alias for the rendering benchmark. Never imported by the release entry point.
import { withPaths } from '../src/wire'
export const api = {
  native: true,
  disks: async () => [
    {
      id: 'synthetic',
      mount: 'Q:\\',
      name: '基准卷',
      total: 2 ** 40,
      available: 2 ** 38,
      filesystem: 'NTFS',
      removable: false,
      elevated: false,
      fastCapable: false,
    },
  ],
  pick: async () => null,
  progress: async () => () => {},
  scan: () => {
    const native = new Promise((resolve) => {
      window.__finishFixture = resolve
    })
    return __OPTIMIZED_SURFACE__ ? native.then(withPaths) : native
  },
  close: async () => {},
  cancel: async () => {},
}
