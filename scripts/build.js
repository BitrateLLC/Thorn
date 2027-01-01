// 打包两个应用，合成一个 dist：
//   index.html        前台（首页、登录、用户中心）
//   admin/index.html  管理后台
//   assets/           两边的脚本、样式和字体；文件名里有内容的摘要，相同的自然只有一份
import { cp, rm } from 'node:fs/promises'
import { resolve } from 'node:path'
import { build } from 'vite'

const root = resolve(import.meta.dirname, '..')
const [portal, admin] = ['portal', 'admin'].map((name) => resolve(root, 'apps', name))
const dist = resolve(root, 'dist')

await Promise.all([portal, admin].map((app) => build({ root: app })))
await rm(dist, { recursive: true, force: true })
await cp(resolve(portal, 'dist'), dist, { recursive: true })
await cp(resolve(admin, 'dist/assets'), resolve(dist, 'assets'), { recursive: true })
await cp(resolve(admin, 'dist/index.html'), resolve(dist, 'admin/index.html'))
