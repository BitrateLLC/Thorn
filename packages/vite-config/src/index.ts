import tailwindcss from '@tailwindcss/vite'
import vue from '@vitejs/plugin-vue'
import { execSync } from 'node:child_process'
import type { ProxyOptions, UserConfig } from 'vite'
import { precompress } from './precompress.ts'
import { uiFont, type FirstText } from './ui-font.ts'

const BACKEND = 'http://127.0.0.1:8080'
/** Tailwind 4 的样式本来就要这些版本；noVNC 用到的顶层 await 它们也都支持 */
const BROWSERS = ['chrome111', 'edge111', 'firefox128', 'safari16.4']

/**
 * 面板版本号：发布流水线通过 THORN_VERSION 传入解析好的 tag（如 v0.1.13）；
 * 本地构建取 git tag，在 tag 之后还有提交时形如 v0.1.13-3-gabc1234，有未提交改动带 -dirty。
 */
function appVersion(): string {
    const fromEnv = process.env.THORN_VERSION?.trim()
    if (fromEnv) return fromEnv
    try {
        return execSync('git describe --tags --always --dirty', { stdio: ['ignore', 'pipe', 'ignore'] })
            .toString()
            .trim()
    } catch {
        return 'dev'
    }
}

interface AppOptions {
    port: number
    /** 开发服务器上的网址前缀；两个应用都从 portal 的端口打开 */
    devBase?: string
    proxy?: Record<string, ProxyOptions>
    /** 第一个页面上的文字，单独做成小字体先下载 */
    firstText?: FirstText[]
}

/** 每个应用的构建配置。打包后两个应用的文件放在同一个 /assets 下，相同的只存一份 */
export function appConfig(command: 'build' | 'serve', { port, devBase = '/', proxy, firstText }: AppOptions): UserConfig {
    return {
        base: command === 'serve' ? devBase : '/',
        plugins: [vue(), tailwindcss(), uiFont(firstText), precompress()],
        define: {
            __APP_VERSION__: JSON.stringify(appVersion()),
        },
        build: {
            target: BROWSERS,
            // 小字体不内嵌进样式，用到才下载
            assetsInlineLimit: (file) => (file.endsWith('.woff2') ? false : undefined),
        },
        optimizeDeps: { esbuildOptions: { target: BROWSERS } },
        server: {
            host: true,
            port,
            strictPort: true,
            proxy: {
                '/api': { target: BACKEND, changeOrigin: true, ws: true },
                // 订阅拉取地址由后端提供；缺少该代理时客户端拿到的是前端 HTML
                '^/sub/': { target: BACKEND },
                ...proxy,
            },
        },
    }
}
