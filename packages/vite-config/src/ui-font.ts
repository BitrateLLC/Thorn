import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, join, resolve } from 'node:path'
import subsetFont from 'subset-font'
import type { Plugin } from 'vite'

const ID = 'virtual:ui-font.css'
const PACKAGES = resolve(import.meta.dirname, '../..')
const MISANS = join(dirname(createRequire(import.meta.url).resolve('misans/package.json')), 'lib')

/** 相对应用目录的文件；给了 lines 就只取匹配的行 */
export interface FirstText {
    file: string
    lines?: RegExp
}

/**
 * MiSans 切成了 56 份，每份约 200 个字，界面只用到其中几个字也要下载整份。
 * 打包时把这个应用和公共包里写死的界面文字挑出来，另做一批只含这些字的小字体；
 * 后台填写的内容里有别的字时，浏览器再下载原来的整份。新增文案不用改这里。
 */
export function uiFont(first: FirstText[] = []): Plugin {
    let root = ''
    let build = false
    return {
        name: 'ui-font',
        configResolved(config) {
            root = config.root
            build = config.command === 'build'
        },
        // 开发时用完整字体，不必等生成
        resolveId: (id) => (id === ID ? (build ? generate(root, first) : `\0${ID}`) : undefined),
        load: (id) => (id === `\0${ID}` ? '' : undefined),
    }
}

async function generate(root: string, firstText: FirstText[]): Promise<string> {
    const out = join(root, 'node_modules/.cache/ui-font')
    await rm(out, { recursive: true, force: true })
    await mkdir(out, { recursive: true })

    const first = await firstChars(root, firstText)
    const packages = (await readdir(PACKAGES)).map((name) => join(PACKAGES, name, 'src'))
    const rest = (await sourceChars([join(root, 'src'), ...packages])).difference(first)
    const css: string[] = []

    async function add(name: string, family: string, source: string, chars: string[]) {
        const font = await subsetFont(await readFile(source), chars.join(''), { targetFormat: 'woff2' })
        await writeFile(join(out, `${name}.woff2`), font)
        const range = chars.map((c) => `U+${c.codePointAt(0)!.toString(16)}`).join()
        css.push(
            `@font-face{font-family:'${family}';font-style:normal;font-weight:150 700;font-display:swap;` +
                `src:url('./${name}.woff2') format('woff2');unicode-range:${range}}`,
        )
    }

    const ascii = Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i))
    const symbols = [...first, ...rest].filter((c) => c > '~' && c < '\u2e80')
    await add('latin', 'MiSansLatin VF', join(MISANS, 'Latin/MiSansLatinVF.woff2'), [...ascii, ...symbols])

    const slices = await readSlices(join(MISANS, 'Normal/MiSansVF.min.css'))
    // 界面已经用到大半的几份都是常用字，剩下的也带上：后台填写的内容多半会用到
    for (const { chars } of slices) {
        const missing = chars.filter((c) => !first.has(c) && !rest.has(c))
        if (missing.length < chars.length / 2) missing.forEach((c) => rest.add(c))
    }
    for (const [set, chars] of Object.entries({ first, rest })) {
        for (const [i, slice] of slices.entries()) {
            const used = slice.chars.filter((c) => c > '~' && chars.has(c))
            if (used.length) await add(`${set}-${i}`, 'MiSans VF', join(MISANS, 'Normal', slice.file), used)
        }
    }

    const file = join(out, 'index.css')
    await writeFile(file, css.join('\n'))
    return file
}

async function firstChars(root: string, texts: FirstText[]): Promise<Set<string>> {
    const read = texts.map(async ({ file, lines }) => {
        const text = await readFile(join(root, file), 'utf8')
        return lines ? text.split('\n').filter((line) => lines.test(line)).join('\n') : text
    })
    return new Set(withoutComments((await Promise.all(read)).join('\n')))
}

async function sourceChars(dirs: string[]): Promise<Set<string>> {
    const read = dirs.map(async (dir) => {
        const files = (await readdir(dir, { recursive: true })).filter((f) => /\.(vue|ts)$/.test(f))
        return Promise.all(files.map((f) => readFile(join(dir, f), 'utf8')))
    })
    return new Set((await Promise.all(read)).flat().map(withoutComments).join(''))
}

const withoutComments = (code: string) => code.replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->|(?<=^|\s)\/\/.*$/gm, '')

/** 原来每一份字体的文件名，以及它包含哪些字 */
async function readSlices(cssFile: string) {
    const css = await readFile(cssFile, 'utf8')
    return [...css.matchAll(/url\('([^']+)'\)[^}]*unicode-range:([^;}]+)/g)].map(([, file, ranges]) => {
        const chars = ranges.split(',').flatMap((r) => {
            const [from, to] = r.trim().slice(2).split('-')
            const first = parseInt(from, 16)
            const count = parseInt(to ?? from, 16) - first + 1
            return Array.from({ length: count }, (_, i) => String.fromCodePoint(first + i))
        })
        return { file, chars }
    })
}
