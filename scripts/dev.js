// 同时启动两个应用的开发服务器；都从 http://localhost:5173 打开，/admin 转给后台
import { resolve } from 'node:path'
import { createServer } from 'vite'

const apps = resolve(import.meta.dirname, '../apps')
const [portal] = await Promise.all(
    ['portal', 'admin'].map(async (name) => (await createServer({ root: resolve(apps, name) })).listen()),
)
portal.printUrls()
