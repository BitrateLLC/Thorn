<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import IdcDialog from '../../components/idc/IdcDialog.vue'
import IdcTable from '../../components/idc/IdcTable.vue'
import ModuleHeader from '../../layout/ModuleHeader.vue'
import SubPageTabs from '../../layout/SubPageTabs.vue'
import DragHandle from '@thorn/ui/DragHandle.vue'
import FormField from '@thorn/ui/FormField.vue'
import NumberInput from '@thorn/ui/NumberInput.vue'
import RowActions from '@thorn/ui/RowActions.vue'
import Segmented from '@thorn/ui/Segmented.vue'
import Select from '@thorn/ui/Select.vue'
import Switch from '@thorn/ui/Switch.vue'
import { useAuth } from '@thorn/shared/useAuth'
import { useConfirm } from '@thorn/ui/useConfirm'
import { useDragSort } from '@thorn/ui/useDragSort'
import { useIdcPage } from '../../composables/useIdcPage'
import { useI18n } from '@thorn/i18n'
import type { IdcClusterView, IdcImageView, SaveIdcImageReq } from '@thorn/api/models'
import { idcApi } from '@thorn/api/idc'
import { TONE_CLASS } from '@thorn/shared/utils/server'

/** 系统镜像：用户能装哪些系统，各对应 PVE 上的哪个模板 */
const { hasPermission: can } = useAuth()
const { t } = useI18n()
const { confirm } = useConfirm()

const images = ref<IdcImageView[]>([])
const clusters = ref<IdcClusterView[]>([])
const { ready, busy, run } = useIdcPage(async () => {
    const [i, c] = await Promise.all([idcApi.images.list(), idcApi.clusters.list()])
    if (sort.draggingId.value === null) images.value = i
    clusters.value = c
})
const sort = useDragSort(images, async () => {
    await run(() => idcApi.images.reorder(images.value.map((i) => i.id)), '已调整顺序')
})
const draggingId = sort.draggingId

/** 各集群上的模板；同名模板算一个 */
const templates = computed(() => {
    const found = new Map<string, { disk: number; clusters: Set<string>; container: boolean }>()
    for (const c of clusters.value) {
        for (const tpl of c.inventory.templates) {
            const entry = found.get(tpl.name) ?? { disk: 0, clusters: new Set<string>(), container: false }
            entry.disk = Math.max(entry.disk, tpl.disk_gb)
            entry.clusters.add(c.name)
            found.set(tpl.name, entry)
        }
        for (const file of c.inventory.container_templates) {
            const entry = found.get(file.id) ?? { disk: 0, clusters: new Set<string>(), container: true }
            entry.clusters.add(c.name)
            found.set(file.id, entry)
        }
    }
    return found
})
const where = (template: string) => [...(templates.value.get(template)?.clusters ?? [])].join('、')
/** local:vztmpl/debian-12.tar.zst 只显示文件名 */
const shortName = (template: string) => template.split('/').pop() ?? template
const templateOptions = computed(() => {
    const names = [...templates.value].filter(([, x]) => x.container === form.container).map(([name]) => name).sort()
    // 模板可能刚好不在线，编辑时仍要能看到原来的
    if (form.template && !names.includes(form.template)) names.unshift(form.template)
    return names.map((name) => ({ value: name, label: shortName(name) }))
})

const blank = (): SaveIdcImageReq => ({
    name: '',
    template: '',
    login: 'root',
    min_disk_gb: 1,
    enabled: true,
    container: false,
    windows: false,
})
const form = reactive(blank())
/** undefined：没打开；null：新增 */
const editing = ref<IdcImageView | null>()

function open(image: IdcImageView | null) {
    Object.assign(form, blank())
    if (image) {
        const { id: _, ...rest } = image
        Object.assign(form, rest)
    }
    editing.value = image
}

/** 三种系统；换类型后原来的模板就不能用了 */
const kind = computed({
    get: () => (form.container ? 'ct' : form.windows ? 'windows' : 'linux'),
    set: (value) => {
        const container = value === 'ct'
        if (container !== form.container) form.template = ''
        Object.assign(form, { container, windows: value === 'windows' })
        form.login = form.windows ? 'Administrator' : 'root'
    },
})

function pickTemplate(name: string | number | undefined) {
    form.template = String(name ?? '')
    const disk = templates.value.get(form.template)?.disk
    if (disk) form.min_disk_gb = disk
}

async function save() {
    const id = editing.value?.id ?? null
    if (await run(() => idcApi.images.save(id, { ...form }), '已保存')) editing.value = undefined
}

async function remove(image: IdcImageView) {
    const ok = await confirm({ title: `删除镜像「${image.name}」？`, action: '删除', danger: true })
    if (ok) await run(() => idcApi.images.remove(image.id), '已删除')
}
</script>

<template>
    <div class="flex min-h-0 flex-1 flex-col">
        <ModuleHeader :title="t('nav.idc.images')">
            <template #actions>
                <button
                    v-if="can('idc:create')"
                    type="button"
                    class="btn btn-primary btn-sm h-9 min-h-9 px-3.5 text-[13.5px]"
                    @click="open(null)">
                    + 新增镜像
                </button>
            </template>
        </ModuleHeader>
        <SubPageTabs module="idc" />

        <main class="page-shell flex flex-1 flex-col pt-4 pb-5">
            <IdcTable
                :columns="['', '名称', 'PVE 模板', '登录用户', '最小硬盘', '状态', '操作']"
                :ready="ready"
                :empty="images.length === 0"
                empty-text="还没有镜像">
                <tr
                    v-for="i in images"
                    :key="i.id"
                    :data-sort-id="i.id"
                    class="border-b border-base-300/40"
                    :class="draggingId === i.id && 'bg-primary/[0.07]'">
                    <td class="w-8 pr-0">
                        <DragHandle v-if="can('idc:update')" :id="i.id" :name="i.name" :sort="sort" />
                    </td>
                    <td class="font-medium">
                        {{ i.name }}
                        <span v-if="i.container" class="ml-1.5 text-[12px] font-normal text-base-content/50">容器</span>
                    </td>
                    <td>
                        <span class="num" :title="i.template">{{ shortName(i.template) }}</span>
                        <span v-if="where(i.template)" class="ml-2 text-base-content/50">{{ where(i.template) }}</span>
                        <span v-else class="ml-2 text-warning">集群上没有这个模板</span>
                    </td>
                    <td class="num">{{ i.login }}</td>
                    <td class="num">{{ i.min_disk_gb }} GB</td>
                    <td>
                        <span
                            class="rounded-full px-2 py-0.5 text-[12px] font-medium"
                            :class="TONE_CLASS[i.enabled ? 'success' : 'muted']">
                            {{ i.enabled ? '可选' : '停用' }}
                        </span>
                    </td>
                    <td class="text-right">
                        <RowActions
                            :items="[
                                { label: '编辑', hidden: !can('idc:update'), onSelect: () => open(i) },
                                { label: '删除', danger: true, hidden: !can('idc:delete'), onSelect: () => remove(i) },
                            ]" />
                    </td>
                </tr>
            </IdcTable>
        </main>

        <IdcDialog
            :open="editing !== undefined"
            :title="editing ? `编辑镜像「${editing.name}」` : '新增镜像'"
            :busy="busy"
            width="max-w-lg"
            @close="editing = undefined"
            @submit="save">
            <template #aside>
                <label class="flex cursor-pointer items-center gap-2 text-[12.5px]">
                    <Switch v-model="form.enabled" size="xs" label="启用" />
                    启用
                </label>
            </template>
            <Segmented
                v-model="kind"
                block
                size="md"
                label="类型"
                :options="[
                    { value: 'linux', label: 'Linux' },
                    { value: 'windows', label: 'Windows' },
                    { value: 'ct', label: 'LXC 容器' },
                ]" />
            <FormField label="PVE 模板" required>
                <Select
                    :model-value="form.template || undefined"
                    class="w-full"
                    :options="templateOptions"
                    :placeholder="templateOptions.length ? '选择模板' : '集群上还没有模板'"
                    @update:model-value="pickTemplate" />
            </FormField>
            <FormField label="名称" for="image-name" required>
                <input
                    id="image-name"
                    v-model="form.name"
                    class="input input-sm w-full"
                    maxlength="60"
                    placeholder="Debian 13"
                    required />
            </FormField>
            <div class="grid grid-cols-2 gap-3.5">
                <FormField label="登录用户" for="image-login" required>
                    <input id="image-login" v-model="form.login" class="input input-sm num w-full" maxlength="32" required />
                </FormField>
                <FormField label="最小硬盘" for="image-disk" required>
                    <NumberInput id="image-disk" v-model="form.min_disk_gb" :min="1" unit="GB" />
                </FormField>
            </div>
        </IdcDialog>
    </div>
</template>
