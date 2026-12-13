<script setup lang="ts">
import { useToast, type ToastItem, type ToastKind } from '../../composables/useToast'

defineProps<{
    toasts: ToastItem[]
}>()

const { dismissToast, pauseToast, resumeToast } = useToast()

const ICONS: Record<ToastKind, string[]> = {
    success: ['m7.5 12.3 3 3 6-6.3'],
    info: ['M12 11v5', 'M12 7.6h.01'],
    warning: ['M12 7.5v5', 'M12 16.2h.01'],
    error: ['m8.5 8.5 7 7', 'm15.5 8.5-7 7'],
}
</script>

<template>
    <!--
        右上角提示：从右侧滑入，悬停暂停倒计时，其余提示平滑让位。
        类名不用 .toast（daisyUI 自带同名组件类）；type="transition" 让进出场只等过渡，不等错误提示的抖动动画。
    -->
    <TransitionGroup
        tag="div"
        name="notice"
        type="transition"
        class="pointer-events-none fixed top-4 right-4 z-[200] flex w-[min(calc(100vw-2rem),22rem)] flex-col gap-2.5"
        aria-live="polite">
        <div
            v-for="t in toasts"
            :key="t.id"
            class="notice pointer-events-auto"
            :class="`notice-${t.kind}`"
            :role="t.kind === 'error' ? 'alert' : 'status'"
            @mouseenter="pauseToast(t.id)"
            @mouseleave="resumeToast(t.id)">
            <span class="notice-icon" aria-hidden="true">
                <svg
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.4"
                    stroke-linecap="round"
                    stroke-linejoin="round">
                    <path v-for="(d, i) in ICONS[t.kind]" :key="i" :d="d" />
                </svg>
            </span>
            <p class="min-w-0 flex-1 pt-px text-[13px] leading-relaxed break-words text-base-content/90">
                {{ t.text }}
            </p>
            <button type="button" class="notice-close" aria-label="关闭提示" @click="dismissToast(t.id)">
                <svg
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2"
                    stroke-linecap="round"
                    aria-hidden="true">
                    <path d="m7 7 10 10M17 7 7 17" />
                </svg>
            </button>
            <span class="notice-progress" :style="{ animationDuration: `${t.duration}ms` }" />
        </div>
    </TransitionGroup>
</template>

<style scoped>
.notice {
    --accent: var(--color-info);
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    overflow: hidden;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 10%, transparent);
    border-radius: 12px;
    background-color: color-mix(in oklab, var(--color-base-100) 94%, transparent);
    padding: 0.7rem 0.6rem 0.75rem 0.75rem;
    box-shadow:
        0 10px 30px -12px rgb(0 0 0 / 0.28),
        0 2px 6px -2px rgb(0 0 0 / 0.08);
    backdrop-filter: blur(10px);
}
.notice-success {
    --accent: var(--color-success);
}
.notice-warning {
    --accent: var(--color-warning);
}
.notice-error {
    --accent: var(--color-error);
    /* 错误提示滑入后轻轻抖一下，引起注意 */
    animation: notice-shake 420ms ease-in-out 420ms;
}

.notice-icon {
    display: inline-flex;
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    background-color: color-mix(in oklab, var(--accent) 16%, transparent);
    color: var(--accent);
}
.notice-icon svg {
    width: 14px;
    height: 14px;
}
/* 图标随卡片一起弹入 */
.notice-enter-active .notice-icon {
    animation: notice-icon-pop 520ms cubic-bezier(0.34, 1.56, 0.64, 1) 120ms both;
}

.notice-close {
    display: inline-flex;
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    color: color-mix(in oklab, var(--color-base-content) 40%, transparent);
    transition:
        background-color 120ms ease,
        color 120ms ease;
}
.notice-close:hover {
    background-color: color-mix(in oklab, var(--color-base-content) 8%, transparent);
    color: var(--color-base-content);
}
.notice-close svg {
    width: 14px;
    height: 14px;
}

/* 底部倒计时条，悬停时暂停 */
.notice-progress {
    position: absolute;
    bottom: 0;
    left: 0;
    height: 2px;
    width: 100%;
    transform-origin: left;
    background-color: var(--accent);
    opacity: 0.55;
    animation-name: notice-countdown;
    animation-timing-function: linear;
    animation-fill-mode: forwards;
}
.notice:hover .notice-progress {
    animation-play-state: paused;
}

/* 进入：从右侧带回弹滑入；离开：向右淡出缩小；其余提示平滑移动 */
.notice-enter-active {
    transition:
        transform 520ms cubic-bezier(0.21, 1.02, 0.73, 1),
        opacity 320ms ease;
}
.notice-leave-active {
    position: absolute;
    right: 0;
    width: 100%;
    transition:
        transform 260ms ease-in,
        opacity 220ms ease-in;
}
.notice-enter-from {
    opacity: 0;
    transform: translateX(calc(100% + 1.5rem)) scale(0.96);
}
.notice-leave-to {
    opacity: 0;
    transform: translateX(40%) scale(0.94);
}
.notice-move {
    transition: transform 320ms cubic-bezier(0.21, 1.02, 0.73, 1);
}

@keyframes notice-countdown {
    from {
        transform: scaleX(1);
    }
    to {
        transform: scaleX(0);
    }
}
@keyframes notice-icon-pop {
    from {
        transform: scale(0.3) rotate(-30deg);
        opacity: 0;
    }
    to {
        transform: scale(1) rotate(0);
        opacity: 1;
    }
}
@keyframes notice-shake {
    0%,
    100% {
        translate: 0;
    }
    20%,
    60% {
        translate: -4px;
    }
    40%,
    80% {
        translate: 4px;
    }
}

@media (prefers-reduced-motion: reduce) {
    .notice-enter-active,
    .notice-leave-active,
    .notice-move {
        transition: opacity 150ms ease;
    }
    .notice-enter-from,
    .notice-leave-to {
        transform: none;
    }
    .notice-enter-active .notice-icon,
    .notice-error {
        animation: none;
    }
}
</style>
