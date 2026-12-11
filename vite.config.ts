import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

export default defineConfig({
    plugins: [vue(), tailwindcss()],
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
