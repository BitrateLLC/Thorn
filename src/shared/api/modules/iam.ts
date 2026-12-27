import { httpRequest } from '../../http/client'
import type {
    CreateGroupReq,
    CreatePermissionReq,
    CreateUserReq,
    EvalDecisionView,
    EvaluatePbacReq,
    MoveUsersReq,
    SetUsersEnabledReq,
    PermissionGroupView,
    PermissionView,
    UpdateGroupReq,
    UpdateUserReq,
    UserView,
} from '../models'

export const iamApi = {
    listUsers: () => httpRequest<UserView[]>('/api/v1/users'),
    createUser: (body: CreateUserReq) =>
        httpRequest<UserView>('/api/v1/users', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
    updateUser: (id: number, body: UpdateUserReq) =>
        httpRequest<UserView>(`/api/v1/users/${id}`, {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    moveUsers: (body: MoveUsersReq) =>
        httpRequest<{ moved: number }>('/api/v1/users/move', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
    setUsersEnabled: (body: SetUsersEnabledReq) =>
        httpRequest<{ changed: number }>('/api/v1/users/enabled', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
    deleteUsers: (userIds: number[]) =>
        httpRequest<{ deleted: number }>('/api/v1/users/delete', {
            method: 'POST',
            body: JSON.stringify({ user_ids: userIds }),
        }),
    deleteUser: (id: number) =>
        httpRequest<{ deleted: boolean }>(`/api/v1/users/${id}`, {
            method: 'DELETE',
        }),

    listGroups: () => httpRequest<PermissionGroupView[]>('/api/v1/groups'),
    createGroup: (body: CreateGroupReq) =>
        httpRequest<PermissionGroupView>('/api/v1/groups', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
    updateGroup: (id: number, body: UpdateGroupReq) =>
        httpRequest<PermissionGroupView>(`/api/v1/groups/${id}`, {
            method: 'PUT',
            body: JSON.stringify(body),
        }),
    deleteGroup: (id: number) =>
        httpRequest<{ deleted: boolean }>(`/api/v1/groups/${id}`, {
            method: 'DELETE',
        }),

    setRegisterGroup: (id: number) =>
        httpRequest<PermissionGroupView>(`/api/v1/groups/${id}/register-default`, {
            method: 'PUT',
        }),

    listPermissions: () => httpRequest<PermissionView[]>('/api/v1/permissions'),
    createPermission: (body: CreatePermissionReq) =>
        httpRequest<PermissionView>('/api/v1/permissions', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
    deletePermission: (id: number) =>
        httpRequest<{ deleted: boolean }>(`/api/v1/permissions/${id}`, {
            method: 'DELETE',
        }),

    evaluatePbac: (body: EvaluatePbacReq) =>
        httpRequest<EvalDecisionView>('/api/v1/pbac/evaluate', {
            method: 'POST',
            body: JSON.stringify(body),
        }),
}
