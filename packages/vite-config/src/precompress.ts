import { readdir, readFile, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { promisify } from 'node:util'
import { brotliCompress, gzip } from 'node:zlib'
import type { Plugin } from 'vite'

/** 给脚本和样式各存一份 .br 和 .gz，后端按浏览器支持的直接送出，不用每次现压 */
export function precompress(): Plugin {
    let dir = ''
    return {
        name: 'precompress',
        apply: 'build',
        configResolved(config) {
            dir = resolve(config.root, config.build.outDir, config.build.assetsDir)
        },
        async writeBundle() {
            const files = (await readdir(dir)).filter((f) => /\.(js|css|svg)$/.test(f))
            await Promise.all(
                files.map(async (f) => {
                    const raw = await readFile(join(dir, f))
                    if (raw.length < 1024) return
                    await writeFile(join(dir, `${f}.br`), await promisify(brotliCompress)(raw))
                    await writeFile(join(dir, `${f}.gz`), await promisify(gzip)(raw, { level: 9 }))
                }),
            )
        },
    }
}
