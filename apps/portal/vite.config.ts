import { appConfig } from '@thorn/vite-config'
import { defineConfig } from 'vite'

export default defineConfig(({ command }) =>
    appConfig(command, {
        port: 5173,
        // 后台是另一个应用，开发时也从这个端口打开
        proxy: {
            '^/admin(/|$)': {
                target: 'http://127.0.0.1:5174',
                ws: true,
                rewrite: (path) => (path === '/admin' ? '/admin/' : path),
            },
        },
        firstText: [
            { file: 'src/i18n/home.ts' },
            // 首页的套餐卡片
            { file: '../../packages/i18n/src/common.ts', lines: /^\s*'portal\.(plan|term|reset)\./ },
        ],
    }),
)
