import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'
import { execSync } from 'node:child_process'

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

export default defineConfig({
    plugins: [vue(), tailwindcss()],
    define: {
        __APP_VERSION__: JSON.stringify(appVersion()),
    },
    // 预先声明依赖，避免开发期发现新依赖时重建缓存（会触发沙箱批量删除保护）
    optimizeDeps: {
        include: [
            'monaco-editor',
            'gsap',
            'gsap/ScrollTrigger',
            'reka-ui',
            '@tanstack/vue-table',
            'clsx',
            'tailwind-merge',
            'class-variance-authority',
        ],
    },
    server: {
        host: true,
        port: 5173,
        proxy: {
            '/api': {
                target: 'http://127.0.0.1:8080',
                changeOrigin: true,
                ws: true,
            },
            // 订阅拉取地址由后端提供；缺少该代理时客户端拿到的是前端 HTML
            '^/sub/': {
                target: 'http://127.0.0.1:8080',
            },
        },
    },
})

