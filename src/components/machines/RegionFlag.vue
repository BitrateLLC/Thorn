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

const props = withDefaults(
    defineProps<{
        code: string | null | undefined
        /** lg 用于机器卡片，与系统标志同高 */
        size?: 'sm' | 'lg'
    }>(),
    { size: 'sm' },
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

const flag = computed(() => props.code?.toUpperCase() ?? '')
const src = computed(() => flags[flag.value.toLowerCase()] ?? null)
</script>

<template>
    <img
        v-if="src"
        :src="src"
        :alt="flag"
        :title="flag"
        class="shrink-0 object-cover ring-1 ring-base-content/20"
        :class="size === 'lg' ? 'h-[18px] w-6 rounded-[4px]' : 'h-[13px] w-[18px] rounded-[2px]'"
        draggable="false" />
    <span
        v-else
        class="num bg-base-content/10 text-base-content/70"
        :class="
            size === 'lg'
                ? 'rounded-[4px] px-1.5 text-[11px] leading-[18px]'
                : 'rounded-[3px] px-1 text-[10px] leading-4'
        "
        :title="flag || '未知地区'">
        {{ flag || '--' }}
    </span>
</template>
