import { locale } from './index'

/**
 * 后端固定返回中文的错误提示和内置名称，在英文界面下的对应写法。
 * 只收录登录、注册、初始化和用户中心会遇到的；没有收录的原样显示。
 */
const EXACT: Record<string, string> = {
    请输入用户名和密码: 'Enter your username and password',
    '登录失败次数过多，请稍后再试': 'Too many failed attempts. Try again later',
    用户名或密码错误: 'Wrong username or password',
    '该账户已被禁用，请联系管理员': 'This account is disabled. Please contact the administrator',
    '所属权限组已被禁用，请联系管理员': 'Your group is disabled. Please contact the administrator',
    仅管理员权限组且具备后台登录策略的账户可登录管理后台: 'This account is not allowed to sign in to the admin console',
    当前权限组未授权访问前台门户: 'Your group cannot access the user center',
    '当前已关闭公开注册，请联系管理员创建账户': 'Sign-up is closed. Ask the administrator for an account',
    '面板尚未初始化，请先创建管理员账户': 'This panel is not set up yet. Create the administrator first',
    '尝试次数过多，请稍后再试': 'Too many attempts. Try again later',
    '面板已完成初始化，请直接登录': 'This panel is already set up. Please sign in',
    初始化令牌不正确: 'Wrong setup token',
    验证码不正确: 'Wrong code',
    退订链接无效: 'This unsubscribe link is not valid',
    '两步验证已过期，请重新登录': 'Two-step verification timed out. Please sign in again',
    '登录已过期，请重试': 'Sign-in timed out. Please try again',
    '登录已过期，请返回重新开始': 'Sign-in timed out. Please start over',
    '登录结果已过期，请重新登录': 'Sign-in timed out. Please sign in again',
    '登录必须在发起它的浏览器里完成，请返回重新开始': 'Finish signing in in the browser where you started it',
    '无法连接 Telegram，请检查网络后重试': 'Cannot reach Telegram. Check your network and try again',
    已取消授权: 'Authorization was cancelled',
    本站没有开启邮箱验证码登录: 'Email code sign-in is not enabled on this site',
    '本站没有开启 Passkey 登录': 'Passkeys are not enabled on this site',
    '这个 Passkey 没有在本站登记，可能已被删除': 'This passkey is not registered here. It may have been removed',
    '这个 Passkey 的签名计数倒退了，可能被复制过': 'This passkey looks cloned (its counter went back)',
    '页面地址和登录设置里的面板地址不一致': 'This page is not at the panel address set in the sign-in settings',
    '用户名长度需在 3~48 个字符之间': 'The username must be 3–48 characters',
    '用户名仅支持字母、数字、下划线、连字符和点号':
        'The username can contain only letters, digits, underscores, hyphens and dots',
    '密码长度需在 6~128 个字符之间': 'The password must be 6–128 characters',
    显示名称不能为空: 'Enter a display name',
    修改密码必须提供当前密码: 'Enter your current password',
    当前密码不正确: 'The current password is wrong',
    该套餐当前不可购买: 'This plan is not available right now',
    该用户尚未开通订阅: 'You have no subscription yet',
    无权操作他人订单: 'This order belongs to another account',
    '当前已有生效中的订阅，无法重复自助领取免费套餐（防止覆盖付费套餐或重复刷取）':
        'You already have an active subscription, so you cannot claim a free plan',
    每个账号仅限自助领取一次该免费套餐: 'Each account can claim this free plan only once',
    优惠码无效或已过期: 'This coupon is not valid or has expired',
    '该支付方式暂不可用，请换一种': 'This payment method is not available. Choose another one',
    '管理员还没有填写站点地址，暂时无法在线支付': 'Online payment is not set up yet',
    '易支付只支持人民币（CNY）计价的套餐': 'This payment method only accepts plans priced in CNY',
    '优惠码输错次数过多，请一小时后再试': 'Too many wrong coupon codes. Try again in an hour',
    免费套餐不需要优惠码: 'Free plans do not take coupons',
    这个优惠码不适用于该套餐: 'This coupon does not apply to this plan',
    这个优惠码不能和长期折扣一起用: 'This coupon cannot be combined with the discount for longer terms',
    优惠码已被用完: 'This coupon has been used up',
    你已用过这个优惠码: 'You have already used this coupon',
    请填写标题: 'Enter a subject',
    请填写内容: 'Enter a message',
    工单不存在: 'Ticket not found',
    未知的工单状态: 'Unknown ticket status',
    请填写邮箱验证码: 'Enter the email code',
    请填写邮箱: 'Enter your email',
    邮箱格式不正确: 'This email address is not valid',
    '本站不支持使用这个邮箱注册，请更换邮箱': 'This site does not accept sign-ups with this email. Use another one',
    该邮箱已被其他账户使用: 'This email is already used by another account',
    '验证码不正确或已过期，请重新获取': 'The code is wrong or expired. Request a new one',
    '验证码错误次数过多，请重新获取': 'Too many wrong codes. Request a new one',
    '该邮箱请求验证码过于频繁，请一小时后再试': 'Too many codes for this email. Try again in an hour',
    '还没有设置注册默认的权限组，请联系管理员':
        'No group is set for new accounts. Please contact the administrator',
    '这个邮箱已有本站账户，但还没有验证。请先用密码登录，再到个人资料里绑定':
        'An account here uses this email but has not confirmed it. Sign in with your password, then link it from your profile',
    '有多个账户使用这个邮箱，无法确定是哪一个，请先用密码登录后在个人资料里绑定':
        'Several accounts use this email. Sign in with your password, then link it from your profile',
    请先完成人机验证: 'Please complete the human check first',
    '人机验证没有通过，请重试': 'The human check failed. Please try again',
    '人机验证的密钥已失效，请联系管理员': 'The human check is misconfigured. Please contact the administrator',
    '无法连接 Cloudflare 人机验证服务，请稍后再试': 'Cannot reach the human check service. Try again later',
    '请求验证码过于频繁，请稍后再试': 'Too many code requests. Try again later',
    '验证码邮件发送失败，请稍后再试或联系管理员':
        'Could not send the code email. Try again later or contact the administrator',
    '站点未开启邮件发送，请联系管理员': 'Email is not set up on this site. Please contact the administrator',
    '如果该账户存在且绑定了邮箱，验证码已发送': 'If the account exists and has an email, a code is on its way',
    '该邮箱绑定了多个账户，请改用用户名找回': 'Several accounts use this email. Use your username instead',
    请填写用户名或邮箱: 'Enter your username or email',
    这已经是当前绑定的邮箱: 'This is already your email',

    接口不存在: 'No such endpoint',
    接口不支持这种请求方法: 'Method not allowed',
    '人工审核 / 预留支付渠道': 'Manual confirmation',
    '通用 URI (Base64)': 'Generic URI (Base64)',
    超级管理员组: 'Super administrators',
    运维管理员组: 'Operators',
    普通用户组: 'Members',
}

/** 带变量的提示：$1、$2 对应正则里的分组 */
const PATTERNS: [RegExp, string][] = [
    [/^用户名 '(.+)' 已被占用$/, "The username '$1' is already taken"],
    [/^管理员密码长度需在 (\d+)~(\d+) 个字符之间$/, 'The administrator password must be $1–$2 characters'],
    [
        /^待支付订单数量已达上限（最多 (\d+) 笔），请先支付或取消已有订单$/,
        'You have reached the limit of $1 unpaid orders. Pay or cancel one first',
    ],
    [/^未注册的支付渠道: (.+)$/, 'Unknown payment method: $1'],
    [/^「(.+)」不支持 (\S+) 计价的套餐$/, '$1 does not accept plans priced in $2'],
    [/^(.+) 返回错误（(.+)）：(.+)$/, '$1 returned an error ($2): $3'],
    [/^无法连接 (.+)：(.+)$/, 'Cannot reach $1: $2'],
    [/^(Stripe|BTCPay|NOWPayments) 没有返回付款页地址$/, '$1 did not return a payment page'],
    [/^标题最多 (\d+) 个字$/, 'The subject can be at most $1 characters'],
    [/^内容最多 (\d+) 个字$/, 'A message can be at most $1 characters'],
    [
        /^最多同时保留 (\d+) 个未关闭的工单，请先关闭已解决的工单$/,
        'You can keep at most $1 open tickets. Close the solved ones first',
    ],
    [/^验证码已发送，请 (\d+) 秒后再试$/, 'A code was just sent. Try again in $1s'],
    [/^验证码已发送到 (.+)$/, 'Code sent to $1'],
    [/^验证码不正确，还可以再试 (\d+) 次$/, 'Wrong code. $1 tries left'],
    [/^免费套餐「(.+)」已自动开通$/, 'The free plan $1 is active'],
    [
        /^订单 (\S+) 已创建（(.+)），请联系管理员确认收款或在支付网关接入后自动结算。$/,
        'Order $1 created ($2). Please contact the administrator to confirm the payment.',
    ],
]

/** 把后端返回的文字转成当前界面语言 */
export function serverText(text: string): string {
    if (locale.value === 'zh') return text
    if (EXACT[text]) return EXACT[text]
    const hit = PATTERNS.find(([re]) => re.test(text))
    return hit ? text.replace(hit[0], hit[1]) : text
}

export function errorText(err: unknown): string {
    return serverText(err instanceof Error ? err.message : String(err))
}
