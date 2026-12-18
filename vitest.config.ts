import { defineConfig, mergeConfig } from 'vitest/config'
import common from './vite.config'

// Do not accidentally run extracted benchmark baselines under qa-output.
export default mergeConfig(
  common,
  defineConfig({
    test: { include: ['tests/**/*.test.ts', 'tests/**/*.test.tsx'] },
  }),
)
