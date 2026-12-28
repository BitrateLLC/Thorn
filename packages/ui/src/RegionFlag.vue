<script setup lang="ts">
import { computed } from 'vue'
/**
 * 地区旗直接用 flag-icons 里的真实 SVG（随构建打包，不走外网、不用 emoji）。
 * 静态 import 保证 Vite 只打包列出的这几面旗。
 */
import au from 'flag-icons/flags/4x3/au.svg?url'
import br from 'flag-icons/flags/4x3/br.svg?url'
import ca from 'flag-icons/flags/4x3/ca.svg?url'
import cn from 'flag-icons/flags/4x3/cn.svg?url'
import de from 'flag-icons/flags/4x3/de.svg?url'
import fr from 'flag-icons/flags/4x3/fr.svg?url'
import gb from 'flag-icons/flags/4x3/gb.svg?url'
import hk from 'flag-icons/flags/4x3/hk.svg?url'
import in_ from 'flag-icons/flags/4x3/in.svg?url'
import jp from 'flag-icons/flags/4x3/jp.svg?url'
import kr from 'flag-icons/flags/4x3/kr.svg?url'
import nl from 'flag-icons/flags/4x3/nl.svg?url'
import ru from 'flag-icons/flags/4x3/ru.svg?url'
import sg from 'flag-icons/flags/4x3/sg.svg?url'
import tw from 'flag-icons/flags/4x3/tw.svg?url'
import us from 'flag-icons/flags/4x3/us.svg?url'
import auSquare from 'flag-icons/flags/1x1/au.svg?url'
import brSquare from 'flag-icons/flags/1x1/br.svg?url'
import caSquare from 'flag-icons/flags/1x1/ca.svg?url'
import cnSquare from 'flag-icons/flags/1x1/cn.svg?url'
import deSquare from 'flag-icons/flags/1x1/de.svg?url'
import frSquare from 'flag-icons/flags/1x1/fr.svg?url'
import gbSquare from 'flag-icons/flags/1x1/gb.svg?url'
import hkSquare from 'flag-icons/flags/1x1/hk.svg?url'
import inSquare from 'flag-icons/flags/1x1/in.svg?url'
import jpSquare from 'flag-icons/flags/1x1/jp.svg?url'
import krSquare from 'flag-icons/flags/1x1/kr.svg?url'
import nlSquare from 'flag-icons/flags/1x1/nl.svg?url'
import ruSquare from 'flag-icons/flags/1x1/ru.svg?url'
import sgSquare from 'flag-icons/flags/1x1/sg.svg?url'
import twSquare from 'flag-icons/flags/1x1/tw.svg?url'
import usSquare from 'flag-icons/flags/1x1/us.svg?url'

const props = withDefaults(
    defineProps<{
        code: string | null | undefined
        /** tile 是方形旗，用于机器卡片，与 OsIcon 的尺寸、圆角、描边一致 */
        shape?: 'flag' | 'tile'
    }>(),
    { shape: 'flag' },
)

const flags: Record<string, string> = {
    au,
    br,
    ca,
    cn,
    de,
    fr,
    gb,
    hk,
    in: in_,
    jp,
    kr,
    nl,
    ru,
    sg,
    tw,
    us,
}

const squareFlags: Record<string, string> = {
    au: auSquare,
    br: brSquare,
    ca: caSquare,
    cn: cnSquare,
    de: deSquare,
    fr: frSquare,
    gb: gbSquare,
    hk: hkSquare,
    in: inSquare,
    jp: jpSquare,
    kr: krSquare,
    nl: nlSquare,
    ru: ruSquare,
    sg: sgSquare,
    tw: twSquare,
    us: usSquare,
}

const flag = computed(() => props.code?.toUpperCase() ?? '')
const src = computed(() => (props.shape === 'tile' ? squareFlags : flags)[flag.value.toLowerCase()] ?? null)
</script>

<template>
    <img
        v-if="src"
        :src="src"
        :alt="flag"
        :title="flag"
        class="shrink-0 object-cover ring-1"
        :class="
            shape === 'tile'
                ? 'h-5 w-5 rounded-[5px] ring-base-content/10'
                : 'h-[13px] w-[18px] rounded-[2px] ring-base-content/20'
        "
        draggable="false" />
    <span
        v-else
        class="num bg-base-content/10 text-base-content/70"
        :class="
            shape === 'tile'
                ? 'inline-flex h-5 min-w-5 shrink-0 items-center justify-center rounded-[5px] px-0.5 text-[10px]'
                : 'rounded-[3px] px-1 text-[10px] leading-4'
        "
        :title="flag || '未知地区'">
        {{ flag || '--' }}
    </span>
</template>
