// R1–R3 + R9：依赖红线，机器强制（方案 §5）
// - mod-* 只准依赖 @ck/kernel 与 @ck/ui
// - kernel 不依赖 ui 与任何模块
// - apps/desktop 是唯一组合根，不受限
import tseslint from 'typescript-eslint'

export default tseslint.config(
  ...tseslint.configs.recommended,
  {
    ignores: ['**/node_modules/**', '**/dist/**', '**/target/**', '**/*.vue', '**/*.d.ts'],
  },
  {
    // R1：kernel 是最底层
    files: ['packages/kernel/src/**/*.ts'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            {
              group: ['@ck/ui', '@ck/mod-*'],
              message: 'kernel 是最底层，禁止依赖 ui 与任何模块（R1）',
            },
          ],
        },
      ],
    },
  },
  {
    // R2/R3：模块之间禁止互相依赖、禁止依赖组合根
    files: ['packages/mod-app/src/**/*.ts', 'packages/mod-skill/src/**/*.ts', 'packages/mod-command/src/**/*.ts'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            {
              group: ['@ck/mod-*', '!@ck/mod-app', '!@ck/mod-skill', '!@ck/mod-command'],
              message: '模块之间禁止互相依赖（R2），跨域只准走 @ck/kernel 的 EventBus',
            },
            {
              group: ['**/apps/desktop/**'],
              message: '模块禁止依赖组合根（R3）',
            },
          ],
        },
      ],
    },
  }
)
