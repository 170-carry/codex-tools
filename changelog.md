## 更新日志 / Changelog

### Released

- v3.3.4

1. 设置新增按 ChatGPT 账号检测模型指纹。可立即检测，也可为所选账号开启定时检测。采样每次最多请求 3 次，可能消耗额度，需要本机 Node.js 22 或更新版本。（#268）
2. 本机 API 反代新增 Codex 快速模式开关。保存后重新打开 Codex 会话即可使用，仍遵循平台 Key 的服务等级权限。（#270）

1. Check the model fingerprint for each ChatGPT account from Settings. Run a check now or enable scheduled checks for selected accounts. Each check makes up to three requests, can consume quota, and requires Node.js 22 or newer. (#268)
2. Add a Fast mode switch for Codex bound to the local API proxy. Reopen the Codex session after saving. The proxy continues to enforce each key's allowed service tiers. (#270)

- v3.3.3

1. Antigravity 新增定时唤醒，默认开启，每天本地时间 09:00 执行。Codex Tools 运行时会通过当前登录的 agy CLI 账号发送一次简短请求，消耗额度。可在「Antigravity → 定时唤醒」修改时间或关闭。（#264）
2. Antigravity 支持通过文件或粘贴凭据导入账号，以及单个和批量导出。导出文件包含登录凭据，请妥善保管。账号详情新增基于本地日志估算的 Token 用量和输出速度，额度列表优先展示较新的 Gemini 通用模型。（#261）
3. 修复 Codex 压缩会话用量漏算和重复计数。小时分布覆盖全部已扫描记录，会话总数不再受 500 条明细限制。账号列表和详情的额度条显示剩余比例。（#262）
4. 修复本地反代拒绝 Codex Persistent 模式请求的问题，保留模型和平台 Key 的推理权限限制。（#266）

1. Antigravity daily warm-up is enabled by default at 09:00 local time. While Codex Tools is running, it sends one short request using the current agy CLI login. This consumes quota. Change the time or turn it off under Antigravity → Scheduled warm-up. (#264)
2. Import Antigravity accounts from files or pasted credentials and export one or all accounts. Keep exports private because they contain credentials. Account details now estimate token usage and output speed from local logs. The quota preview prioritizes newer general-purpose Gemini models. (#261)
3. Count compressed Codex sessions and remove duplicate usage. Hourly charts cover all scanned records, and session totals include sessions beyond the 500-row detail limit. Account quota bars show the remaining balance. (#262)
4. Fix rejected Codex Persistent requests in the local proxy while respecting model and API key reasoning restrictions. (#266)

- v3.3.2

1. 修复使用 ChatGPT 账号时，API 反代列出 `gpt-6.3-astra` 却在请求时返回 `model_not_found` 的问题。离线模型目录现已包含 GPT-6.3 Astra。（#263）
2. 桌面反代和独立代理在启动时及每小时同步 Codex 官方稳定版号和模型目录。新请求自动使用更新后的版本号，离线时沿用缓存，内置版本为 0.177.4。

1. Fix `model_not_found` for `gpt-6.3-astra` with ChatGPT accounts and include GPT-6.3 Astra in the offline model catalog. (#263)
2. The desktop and standalone proxies check the official stable Codex version and model catalog at startup and hourly. New requests use refreshed headers automatically. Offline, the proxy uses the cached version or the bundled 0.177.4.

- v3.3.1

增加 反代 agy 的额度和模型

- v3.3.0

增加了 Google Antigravity 账号切换

- v3.2.3

修复了api 账号无法统计额度的问题 。

- v3.2.2

#### English

1. Add GPT-6.2 Sol and Astra to the proxy and the Codex model picker. Refresh the official OpenAI Codex catalog at startup and hourly, with an offline cache and existing key restrictions.
2. Reconnect once after an upstream HTTP connection fails before submission and show the underlying transport error if it persists.
3. Sign the complete macOS application bundle and verify the app inside both the DMG and the updater archive on Apple Silicon and Intel.
4. Embed the Windows quota widget in the taskbar. Fall back to a floating widget when Windows cannot attach it.

#### 中文

1. 反代和 Codex 模型选择器支持 GPT-6.2 Sol、Astra。启动时及每小时从 OpenAI Codex 官方目录同步可见模型，离线使用缓存，并保留平台 Key 的模型限制。
2. 上游 HTTP 建连失败时重建连接并重试一次，持续失败时显示底层网络错误。
3. 为完整的 macOS 应用包签名，并检查 Apple Silicon 和 Intel 的 DMG 与自动更新归档中的应用签名。
4. Windows 额度小组件嵌入任务栏，Windows 无法挂载时回退到悬浮显示。

- v3.2.1

#### English

1. Continue desktop account switching when local session sync fails, and show that the session was not synced. Interrupted transactions still require recovery.
2. Log the failing file, operation, JSON position and filesystem error without including credential contents.
3. Desktop release for macOS and Windows. npm CLI packages are not published in this release.

#### 中文

1. 本地会话同步失败时继续切换桌面账号，并提示会话未同步；中断的事务仍需先恢复。
2. 补充失败文件、操作阶段、JSON 解析位置和文件系统错误日志，不记录凭证内容。
3. 本次发布 macOS 与 Windows 桌面安装包，不发布 npm CLI 包。

- v3.2.0

#### English

1. Add Claude account management, OAuth and credential import, usage refresh and session maintenance, with a choice of app for authorization links.
2. Preserve local workspaces when switching accounts and improve project/session recovery and switch input handling.
3. Unify account, analytics, proxy, settings and dialog layouts; add responsive account details, consistent controls and concise operation feedback.
4. Refine account rows with colored plan stamps, credit balances and 24-hour token usage. Keep large layouts stationary and use short transitions only for overlays and feedback.
5. Desktop release for macOS and Windows. npm CLI packages are not published in this release.

#### 中文

1. 新增 Claude 账号管理、OAuth 与凭据导入、用量刷新和会话维护，授权链接支持选择打开应用。
2. 完善账号切换时的本地工作区保留、项目与会话恢复，以及切换输入处理。
3. 统一账号、分析、API 反代、设置及弹窗布局，完善响应式详情面板、公共控件和操作反馈。
4. 账号行采用彩色套餐标识，集中展示余额和近 24 小时 Token；大面积布局保持静止，仅浮层和提示保留短过渡。
5. 本次发布 macOS 与 Windows 桌面安装包，不发布 npm CLI 包。

- v3.1.5

#### English

1. Preserve local Codex projects and conversation assignments when switching between local ChatGPT accounts. Enabled by default; existing explicit opt-outs remain unchanged.
2. Preview project merges and recover interrupted switches without overwriting conflicting external changes.
3. Keep historical project mappings and stale sidebar records from blocking valid project transfers.
4. Includes desktop, CLI and TUI integration. This release publishes desktop installers; npm CLI packages are not published.

#### 中文

1. 本地 ChatGPT 账号切换时保留 Codex 项目及对话归属，默认开启，已有明确关闭设置保持不变。
2. 提供项目合并预览及切换中断恢复，避免覆盖存在冲突的外部修改。
3. 修复历史项目映射及旧侧栏记录阻止有效项目迁移的问题。
4. 功能覆盖桌面、CLI 和 TUI。本次发布桌面安装包，暂不发布 npm CLI 包。

- v3.1.4

#### English

1. Report interrupted Responses streams explicitly for both HTTP SSE and WebSocket clients, while preserving partial output and successful completion.
2. Accept incremental tool catalogs at their original conversation positions in Responses Lite.
3. Add GPT-6.1 Terra and GPT-Image-2.5 Sunburst/Flare to proxy model controls, and include Terra's native Codex model metadata. Existing Key restrictions remain in effect; upstream account access is still required.
4. Desktop release only; npm CLI packages are not published in this release.

#### 中文

1. HTTP SSE 和 WebSocket 的 Responses 流中断时返回明确失败，保留已有输出并正确区分正常完成。
2. 修复 Responses Lite 拒绝会话中增量工具目录的问题，保留工具加入顺序。
3. 反代模型控制新增 GPT-6.1 Terra、GPT-Image-2.5 Sunburst/Flare，并提供 Terra 的原生 Codex 模型目录。已有 Key 权限不变，仍需上游账号具有相应模型权限。
4. 本次只发布桌面版本，暂不发布 npm CLI 包。

- v3.1.3

#### English

1. Improve quota refresh reliability and show partial failures clearly.
2. Remember window size and position, and improve API account and Windows startup compatibility.
3. Clarify session Token statistics and improve number precision.

#### 中文

1. 提升额度刷新稳定性，明确提示部分账号刷新失败。
2. 记住窗口大小和位置，改善 API 账号及 Windows 启动兼容性。
3. 明确会话 Token 统计口径，优化数字精度。

- v3.1.2

#### English

1. Fix image generation failures for ChatGPT accounts using the API proxy.
2. Use the classic interface throughout and simplify layout settings.
3. Improve account status, plan labels and usage display.

#### 中文

1. 修复 ChatGPT 账号通过 API 反代生成图片失败的问题。
2. 统一使用经典界面，简化布局设置。
3. 优化账号状态、套餐标签和用量展示。

- v3.1.1

#### English

1. Refresh the classic account list, summary cards and detail panel with compact account statistics, clearer plan/status styling and responsive layouts.
2. Show per-account local Token totals for the last 24 hours, 7 days and 30 days, estimated output speed, last activity and Credits balances. Usage is attributed to the account that created each Codex session; speed is estimated from local log timing, excluding long idle intervals.
3. Show quota reset times directly in usage meters. Split account details, statistics, recent switches and styles into focused modules while preserving account ordering and reset-credit controls from v3.1.0.
4. Desktop release only; npm CLI packages are not published in this release.

#### 中文

1. 更新经典账号列表、汇总卡片与详情面板，展示紧凑账号统计，优化套餐、状态样式与响应式布局。
2. 展示每个账号近 24 小时、7 天和 30 天的本地 Token 用量、估算输出速度、最近使用时间及 Credits 余额。按 Codex 会话创建账号归属用量；速度依据本地日志耗时估算，排除长时间空闲间隔。
3. 在用量条直接展示额度重置时间；将账号详情、统计、最近切换和样式拆分为独立模块，保留 v3.1.0 的账号排序和重置卡操作。
4. 本次只发布桌面版本，暂不发布 npm CLI 包。

- v3.1.0

#### English

1. Add account-group ordering and a strict priority proxy strategy (#223). Each request prefers the highest available priority, falls back when quota is exhausted, and returns to recovered accounts. Average and sequential strategies remain available.
2. Schedule automatic warm-up within a daily local-time window, including overnight periods (#222). Recheck the selected accounts, current settings and time before sending; the application must be running.
3. Fix manual five-hour activation being skipped after a recent attempt (#226). Manual activation bypasses success and failure cooldowns while retaining active-window, weekly-quota and authorization checks. Automatic warm-up keeps its persisted cooldowns.
4. Show proxy-pool average quota and valid-account counts in the macOS menu bar (#221). Exclude duplicate, disabled, API, unauthorized and stale accounts; percentages are averages rather than a total token balance.
5. Redeem a selected reset credit from account details after confirmation (#224). Recheck availability and expiry, persist the request ID, and distinguish redemption from a failed quota refresh. Redemption was validated with a local mock service; no real credit was consumed during testing.
6. Keep #205 (Luna client failure) and #206 (Windows OpenCode settings visibility) open for current-version native reproduction. Existing protocol and simulated UI checks do not establish that these reports are resolved.

#### 中文

1. 新增账号组排序与独立的优先级反代策略（#223）：每次请求优先选择可用的高优先级账号，额度耗尽后回退，恢复后重新优先使用；保留平均和逐个策略。
2. 自动预热支持每日系统本地时间范围及跨午夜时段（#222）；发送前重新核对账号选择、最新设置与时间，应用需要保持运行。
3. 修复手动激活 5h 窗口被近期预热记录拦截的问题（#226）：手动操作绕过成功和失败冷却，仍检查已激活窗口、周额度和授权状态；自动预热继续使用持久化冷却。
4. macOS 菜单栏可显示代理账号池平均额度与有效账号数（#221），排除重复、禁用、API、授权异常及过期数据；显示的是百分比平均值，并非 Token 总量。
5. 账号详情支持选择重置卡并确认使用（#224），提交前核对状态和有效期、持久化请求 ID，并区分兑换结果与额度刷新失败。消费流程经过本地模拟服务验证，测试未消费真实重置卡。
6. #205（Luna 客户端报错）与 #206（Windows OpenCode 设置页消失）继续保留，等待当前版本的原生复现；现有协议与模拟界面检查不能证明原报告已解决。

- v3.0.3

#### English

1. Merge #220: prevent keyboard focus in Settings from scrolling the entire window shell. Keep an overflow fallback for older WebKit versions.
2. Fix #219: synchronize an explicit Codex model catalog so GPT-6.1 Sol appears when using the local API proxy. Existing bindings can sync the catalog directly; restart Codex afterward. Preserve model switches, key allowlists and original configuration backups.
3. Keep the current page visible while a lazy view loads, preload the intended tab on hover/focus, and smooth classic navigation while respecting reduced motion.
4. Reuse bounded date/number formatters across account rows, analytics and proxy charts. Eliminate four duplicate startup reads while retaining manual refresh, language switching and hidden-window polling controls.
5. Remove six unused legacy components and duplicated embedded model instructions. Preserve existing account, analytics, proxy and settings functionality in both layouts.

#### 中文

1. 合并 #220：修复设置页键盘聚焦导致整个窗口外壳滚动、界面偏移的问题，并保留旧 WebKit 的溢出样式回退。
2. 修复 #219：为本机反代同步 Codex 专用模型目录，解决 GPT-6.1 Sol 不出现在模型选择器中的问题。已有绑定可直接「同步模型目录」，完成后重启 Codex；保留模型开关、Key 白名单和原始配置备份。
3. 懒加载切页时保持当前页面可见，悬停或键盘聚焦时预加载目标页；改善经典导航过渡，并遵循减少动态效果设置。
4. 账号列表、分析和反代图表复用有容量上限的日期、数字格式化器；去除启动时四次重复读取，保留手动刷新、语言切换及隐藏窗口的轮询控制。
5. 清理六个未使用的旧组件和重复内嵌的模型提示词；两种布局下的账号、分析、反代和设置功能保持完整。

- v3.0.2

#### English

1. Restore the original interface as the default for new installations and upgrades without a saved layout preference. Keep the compact interface available as an option.
2. Add Original / Compact layout selection to the title bar and Settings → General. Apply changes immediately and remember the choice across restarts.
3. Restore account summary cards, visible search and filters, Token totals, the account list and permanent detail panel. Restore expanded analytics, API proxy and settings sections, and the original default window size.
4. Preserve stable account order, visible proxy-participation switches, reset-credit counts, API-account editing and authentication safeguards in both layouts. Isolate their styles while reusing the current business logic.

#### 中文

1. 新安装和未保存布局偏好的升级用户默认恢复原版界面，精简布局保留为可选项。
2. 在窗口右上角和「设置 → 通用」增加原版 / 精简布局切换，立即生效并记住选择，重启后继续使用。
3. 恢复账号统计卡片、常显搜索筛选、Token 汇总、账号列表与右侧详情；分析、API 反代和设置恢复分区展开，初始窗口恢复原版尺寸。
4. 两种布局均保留稳定账号顺序、反代参与开关、重置卡数量、API 账号编辑和认证操作保护；隔离样式并复用现有业务逻辑。

- v3.0.1

#### English

1. Restore directly accessible proxy-participation switches on every account row (#216). Keep optimistic feedback, disable the control while saving, and restore saved state on failure.
2. Show reset-credit counts next to plan tags, preserve zero/unknown values and plan-variant counts, and keep the account table at five columns.
3. Remove the duplicate proxy switch from the More menu. Preserve keyboard access, account detail synchronization, stable row order and the minimum-window layout.

#### 中文

1. 账号列表常显各账号的反代参与开关（#216），一键切换；保存期间禁用，失败时回退原状态。
2. 重置卡数量移到套餐标签右侧，保留零张、未知数量与套餐变体对应数量；账号表格保持五列。
3. 去掉更多菜单中的重复反代开关，保留键盘操作、详情状态同步、稳定列表顺序和最小窗口布局。

- v3.0.0

#### English

1. Replace the desktop workspace with a compact five-column account table, title-bar navigation, an on-demand inspector and keyboard actions. Use a 920 × 700 default window with a 640 × 500 minimum; support light/dark themes and system appearance.
2. Reorganize analytics, API proxy and settings into focused sections, preserve drafts while changing sections, and load secondary views on demand. Split page adapters, dialogs, account logic, settings, proxy controls and chart calculations into small modules.
3. Show complete quota reset dates in the system time zone, display reset-credit counts directly, preserve cached error states and keep imported account order stable across refreshes and switches.
4. Preserve the saved API-account editor in the new workspace, including optional secret replacement; keep existing account switching, Relay routing, warm-up controls, quota displays and export tools.
5. Add GPT-6.1 Sol to model listings, aliases, permissions, Responses Lite and compact requests with Codex 0.159.0 identity; validate reasoning efforts, apply its distinct token prices and rebuild old cost caches (#214).
6. Mask API keys by default in import/edit dialogs, keep focus inside modal dialogs, restore trigger focus when they close, and retain all five import methods and five locales.
7. Add page-render regressions to the macOS/Windows release checks, pin the frontend compiler for supported Safari/WebView targets, and verify npm publication identity before compiling CLI packages.

#### 中文

1. 桌面工作区改为紧凑五列账号表格、标题栏导航、按需详情检查器与键盘操作。默认窗口为 920 × 700，最小窗口为 640 × 500；支持明暗主题与系统外观。
2. 分析、API 反代和设置按功能分组，切换页内分组保留未提交草稿，次级视图按需加载。视图适配、弹窗、账号逻辑、设置、反代控制与图表计算拆分为独立模块。
3. 按系统本地时区显示完整额度重置日期，直接展示重置卡可用数量，保留缓存失败状态，并让账号列表在刷新与切换后保持导入顺序。
4. 在新工作区保留已保存 API 账号编辑及可选密钥替换，保留账号切换、Relay 路由、预热控制、额度展示与导出工具。
5. 新增 GPT-6.1 Sol 支持，覆盖模型列表、别名、权限、Responses Lite 和 compact 请求；使用 Codex 0.159.0 标识，校验推理强度，应用独立 Token 费率并重建旧成本缓存（#214）。
6. 导入与编辑弹窗默认遮挡 API Key，限制模态弹窗内焦点并在关闭后恢复，保留全部五种导入方式和五种语言。
7. 将页面渲染回归加入 macOS/Windows 发布校验，固定适配现有 Safari/WebView 目标的前端编译器，并在编译 CLI 包前核对 npm 发布身份。

- v2.10.0

#### English

1. Restore macOS account switching for current Codex app bundles, use the managed file credential store, stop the verified desktop before replacing credentials, preserve shared settings, and verify the relaunched CODEX_HOME. Disabling launch-after-switch leaves the desktop closed. Merge #211 and fix #209.
2. Support GPT-6 Sol and Luna across the proxy model catalog, aliases, permissions and Responses Lite transports with the required Codex client identity. Add standard token cost estimates and rebuild cached costs. Merge #207 and fix #208. Existing API-key model allowlists remain unchanged.
3. Use an HTTP-only custom provider for Relay profiles to avoid first-message WebSocket handshake delays (#202). Preserve the legacy openai_base_url route for existing sessions and remove Relay routing when returning to ChatGPT.
4. Add editing of saved API accounts: URL, model, label and optional key replacement (#201). A blank key preserves the stored key. Switch to the account again to apply edited desktop settings.
5. Keep account rows in stable import order across quota refreshes and account switches (#203), and make quota icons follow the selected five-hour or weekly window (#204).
6. Preserve Chat Completions stream termination and upstream errors for response.done, incomplete, failed, cancelled and truncated streams (#205). Client validation errors do not trigger retries across every account.
7. Bundle every standalone-proxy module through a shared installer/deployment manifest and compile that packaged source in CI, fixing missing-module failures during remote deployment.
8. Parse complete structured warm-up events, stop treating unused zero-percent windows as active, and distinguish a completed request from quota-confirmed activation (#199). Warm-up stays opt-in, bounded and protected by persisted cooldowns.

#### 中文

1. 修复新版 macOS Codex 账号切换：识别当前应用包内的 CLI，使用托管文件凭据，替换授权前关闭经过验证的桌面进程，保留共享设置，并验证重启进程的 CODEX_HOME。关闭“切换后启动”时，切换后桌面保持关闭。合并 #211，修复 #209。
2. 反代支持 GPT-6 Sol 和 Luna，覆盖模型目录、别名、权限和 Responses Lite 协议，使用所需客户端标识；增加标准 Token 费用估算并重建旧成本缓存。合并 #207，修复 #208；已有 API Key 的模型白名单不自动扩大。
3. Relay profile 改用仅 HTTP 的自定义 provider，避免新会话首条消息等待 WebSocket 握手失败（#202）；保留旧会话的 openai_base_url 路由，切回 ChatGPT 时清理 Relay 路由。
4. 支持编辑已保存 API 账号的地址、模型、名称及 Key（#201）；Key 留空保留原值，保存后再次切换到该账号即可应用桌面配置。
5. 账号列表按导入顺序稳定展示，刷新额度和切换账号不再重排（#203）；额度图标跟随所选 5h 或 1 周窗口（#204）。
6. 补全 Chat Completions 对 response.done、未完成、失败、取消和截断流的处理，返回结束原因或原始上游错误（#205）；普通请求参数错误不再遍历所有账号重试。
7. 安装资源与远程部署共用完整源码清单，并在 CI 中直接编译打包后的独立代理，修复远程构建缺少子模块的问题。
8. 预热改为解析完整结构化完成事件，不把未使用的 0% 窗口误判为已激活，并区分“请求完成”和“额度已确认激活”（#199）；保留默认关闭、请求上限及持久化冷却。

- v2.9.0

#### English

1. Add GPT-6 Astra to the proxy model list, model restrictions, aliases and API transports. Responses, Chat Completions, Anthropic Messages and WebSocket requests use its Responses Lite format and Codex CLI 0.153.4 identity. Support low through max reasoning, map ultra to max, and reject unsupported none/minimal requests. Existing default model remains GPT-5.6 Sol.
2. Fix Plus five-hour quota values being overwritten by weekly usage when the API reports a valid 0%, including account-store reloads (#193). Prevent short fork histories from panicking the token and cost scan (#194).
3. Add Astra cost estimates and select GPT-5.6 Sol/Terra/Luna historical rates using each usage event's timestamp. Rebuild older cost caches. Estimates use standard short-context API rates; date-only price announcements use UTC day boundaries.
4. Explain unavailable membership expiry, offer re-login, preserve original server refresh errors, and keep the active account snapshot intact when reauthorizing another account. Improve Windows Store ChatGPT/Codex detection, native process shutdown and private-file ACL performance; stop verified old desktop versions before changing account files.
5. Honor Claude Code output_config.effort after explicit reasoning fields. Allow CODEX_TOOLS_PROXY_SERVICE_TIER to configure the fallback service tier; explicit requests keep precedence and Key restrictions still apply. Preserve existing Average load balancing.
6. Split model catalog, request policy, Responses Lite conversion, historical pricing, membership UI and desktop lifecycle into focused modules. Require macOS and Windows regression tests and standalone proxy checks before publishing desktop and npm packages.

#### 中文

1. API 反代新增 GPT-6 Astra，覆盖模型列表、模型权限、别名与各 API 入口。Responses、Chat Completions、Anthropic Messages、WebSocket 请求采用其 Responses Lite 格式和 Codex CLI 0.153.4 标识。支持 low 至 max 推理，ultra 映射 max，并拒绝不支持的 none/minimal；已有默认模型保持 GPT-5.6 Sol。
2. 修复接口返回有效五小时 0% 时被周用量覆盖的问题，同时修复账号存储重新加载路径（#193）；防止短分叉历史导致 Token 和成本扫描越界崩溃（#194）。
3. 增加 Astra 成本估算，并按每条用量事件的时间选择 GPT-5.6 Sol/Terra/Luna 历史费率；旧成本缓存自动重建。费用按标准短上下文 API 费率估算，只提供日期的调价公告采用 UTC 日界线。
4. 为会员到期时间缺失提供说明和重新登录入口，保留原始服务端刷新错误，重新授权其他账号时保留当前账号快照。改进 Windows Store ChatGPT/Codex 识别、原生进程退出及私有文件 ACL 性能；切换账号前停止已核实的旧版本桌面进程。
5. Claude Code 的 output_config.effort 在显式 reasoning 字段之后生效。允许 CODEX_TOOLS_PROXY_SERVICE_TIER 配置默认速度，显式请求优先且继续受 Key 权限限制；保留既有 Average 负载均衡。
6. 将模型目录、请求配置、Responses Lite 转换、历史计价、会员界面与桌面生命周期拆分为独立模块；桌面和 npm 发布前必须通过 macOS / Windows 回归测试与独立代理编译检查。

- v2.8.0

#### English

1. Add guarded account warm-up. A manual quick action and an opt-in per-account automatic mode can activate an inactive 5h window with a fixed `hello` request using no reasoning, low verbosity, standard service tier, and disabled response storage. Active windows, exhausted weekly quotas, Relay accounts, concurrent requests, and persisted success/failure cooldowns prevent unnecessary usage.
2. Preserve the desktop client's newest rotated authorization snapshot before switching profiles, preventing a recently authorized account from reverting to an already-used refresh token and restoring reliable manual and periodic usage refreshes.
3. Remove the Windows quota component from the `explorer.exe` child-window hierarchy and eliminate UI Automation descendant scans. It now uses an independent no-activate taskbar overlay with a lower layout polling rate, avoiding Explorer hangs while retaining placement, fullscreen, auto-hide, and Explorer-restart handling.
4. Change the API proxy's unspecified service tier and generated Codex binding to `default`; `fast` maps to upstream `priority` only when a client explicitly requests it.
5. Improve Anthropic Messages and Claude Code compatibility: accept but do not forward unsupported `max_tokens`, prevent duplicate streamed `tool_use` blocks per call ID, reuse stable client session IDs for prompt-cache routing, and strip dynamic Anthropic billing-header lines from instructions.
6. Add the safe `ctc delete` CLI command with interactive confirmation, explicit `--yes` automation, ambiguity rejection, JSON output, and active-account pointer cleanup.

#### 中文

1. 新增受保护的账号预热。账号快捷操作和默认关闭的按账号自动模式，可用固定 `hello` 请求激活尚未启动的 5h 窗口；请求关闭推理、使用低输出和标准速度，并禁止响应存储。已有活跃窗口、周额度耗尽、Relay 账号、并发操作以及持久化的成功/失败冷却都会阻止不必要的额度消耗。
2. 切换 profile 前保存桌面端最新轮换的授权快照，避免刚授权的账号退回已使用过的 refresh token，并恢复手动及周期用量刷新的稳定性。
3. Windows 额度组件不再加入 `explorer.exe` 子窗口层级，同时移除 UI Automation 后代扫描；改为独立的无激活任务栏浮层并降低布局轮询频率，在保留位置、全屏、自动隐藏和 Explorer 重启恢复能力的同时避免任务栏卡死。
4. API 反代未指定速度和生成 Codex 绑定配置时改用 `default` 标准档；只有客户端显式请求 `fast` 时才映射为上游 `priority`。
5. 改善 Anthropic Messages 与 Claude Code 兼容性：接受但不转发上游不支持的 `max_tokens`，按 call ID 防止重复流式 `tool_use` 块，复用稳定客户端 session ID 提高 prompt cache 命中，并从 instructions 中移除动态 Anthropic billing header。
6. 新增安全的 `ctc delete` CLI 命令，支持交互确认、脚本显式 `--yes`、歧义拒绝、JSON 输出和 active 账号指针清理。

- v2.7.0

#### English

1. Add cross-platform quota surfaces and first-run setup. macOS can independently enable a text quota status item and five compact quota icon styles, while Windows can place an experimental native quota component on either side of the primary taskbar or keep the quota in the system tray.
2. Keep quota surfaces current with one coordinated 60-second native refresh, shared cached/error states, reduced freshness-only disk writes, Explorer restart recovery, fullscreen and auto-hide handling, and rate-limited Windows UI Automation scans.
3. Recover genuinely newer rotated authorization snapshots without reviving stale refresh failures, and keep Windows preview credentials isolated from production account data.
4. Restore the README Star History chart through a working no-token data source while the official GitHub stargazer endpoint remains restricted.

#### 中文

1. 新增跨平台额度展示与首次运行设置。macOS 可独立启用文字额度状态项和五种紧凑额度图标；Windows 可将实验性原生额度组件放在主任务栏左侧或右侧，也可仅保留系统托盘额度图标。
2. 使用统一的原生 60 秒调度刷新所有额度展示，共享缓存和错误状态，减少仅新鲜度变化造成的磁盘写入，并支持 Explorer 重启恢复、全屏/自动隐藏处理及限频的 Windows UI Automation 扫描。
3. 仅恢复确实更新且已轮换的授权快照，避免重新引入过期刷新失败；Windows 预览环境不再复制生产账号与授权数据。
4. 在官方 GitHub stargazer 接口受限期间，改用可工作的免 Token 数据源恢复 README 的 Star History 图表。

- v2.6.0

#### English

1. Add Relay-aware remote compaction and compressed request support: expose the explicit `/v1/responses/compact` route, keep Codex `remote_compaction_v2` on `/v1/responses`, preserve sticky turn context, service tier and prompt cache fields, and accept bounded zstd, gzip and HTTP deflate bodies.
2. Harden the API proxy boundary: authenticate before reading request bodies, limit concurrent decoding, decompressed size and expansion ratio, cap compact upstream responses, preserve actionable upstream errors, and cancel long-running compact work when the client disconnects.
3. Move API proxy usage history to SQLite WAL with a background writer, cross-process-safe legacy migration and schema upgrades, atomic clearing of legacy JSON, SQL bucket aggregation, and non-overlapping polling only while the proxy page is visible.
4. Add CSV export by time range and platform Key, including event details and per-Key/per-model summaries for calls and input, output, cached-input and total tokens when known. Exports use a consistent writer barrier and read snapshot, private atomic files, and spreadsheet-formula protection without exposing secret Key values.
5. Fix the macOS custom title bar so a primary-button drag still moves the window while a double click toggles maximization.
6. Render account action menus through a viewport-positioned portal so scrolling containers no longer clip their options.
7. Hide macOS-only status-item title settings on unsupported platforms instead of presenting controls that silently do nothing.

#### 中文

1. 增加支持 Relay 的远程压缩与压缩请求：开放显式 `/v1/responses/compact` 路由，保持 Codex `remote_compaction_v2` 继续走 `/v1/responses`，保留 turn-state、service tier 与 prompt cache 字段，并在明确上限内支持 zstd、gzip 和标准 HTTP deflate 请求体。
2. 加固 API 反代边界：读取请求体前先完成鉴权，限制解码并发、解压后大小和膨胀比，限制 compact 上游响应体，保留可判断的上游错误；客户端断开时会取消长时间运行的 compact 请求。
3. 将 API 反代用量历史迁移到 SQLite WAL：使用后台 writer，跨进程安全地执行旧数据迁移和 schema 升级，清空时同步删除旧 JSON，通过 SQL 分桶聚合，并仅在反代页面可见时执行不重叠轮询。
4. 增加按时间范围和平台 Key 导出 CSV：包含事件明细及按 Key/模型汇总的调用数，并在可识别时导出 input、output、cached-input 和 total token。导出使用 writer barrier 与一致只读快照、私有原子文件和公式注入防护，不包含秘密 Key 值。
5. 修复 macOS 自定义标题栏：鼠标主键拖动仍可移动窗口，双击则切换最大化。
6. 账号操作菜单改为通过按视口定位的 portal 渲染，不再被滚动容器裁切。
7. 在不支持的平台隐藏仅对 macOS 状态栏标题生效的设置，避免展示静默无效的开关。

- v2.5.0

#### English

1. Improve the macOS status bar and usage labels: use the color app icon, default to showing one-week remaining usage, optionally show 5h / 1w labels, hide the entire status item when disabled, and keep the account meters labeled 5h / 1w even when both values are currently identical.
2. Significantly reduce default background energy use: remove Codex inference keepalive calls, deduplicate refreshes, pause foreground polling while the application's entire main window is hidden, and avoid repeated full log scans by reusing unchanged per-file results and tail-reading appended bytes for both the Token summary and detailed cost analytics. Detailed analytics now refreshes incrementally every minute as a fixed behavior; entering Analytics no longer starts a separate refresh, and the refresh-mode toggle has been removed.
3. Improve first-launch account feedback: show stored accounts and the last saved quota snapshot immediately, refresh remote quota and non-critical startup work concurrently, show freshness only during first-load work, and hide the freshness badge after a successful refresh. Failed or unavailable states remain visible; failures show a concise cause while retaining the full error on hover.
4. Fix startup and the macOS status bar after a Plus-to-Pro upgrade: reuse the cached Pro account when stale auth metadata still says Plus, keep the last quota visible during refresh, and correctly select the current account.
5. Unify local Token analytics and the 7-day heatmap: derive actual increments from cumulative Token snapshots, ignore unchanged rebroadcasts, and exclude verified parent-history replays from forked sessions. Hourly buckets use local time, retain useful color contrast, localize labels, and show exact Token counts immediately on hover. Total, seven-day, project, session, prompt, and heatmap costs now share the same local-log model pricing. The seven-day card uses the previous seven completed local calendar days, while the cost alert uses the rolling latest 168 hours. Analytics no longer requests or caches official Profile activity.
6. Preserve shared Codex configuration when switching accounts: MCP servers, hooks, features, pet settings, and other user-managed keys now follow the active configuration, while model-provider fields remain account-specific.
7. Reject session imports without a usable refresh token and direct users to OAuth or a complete `auth.json`, preventing accounts that cannot refresh from being saved.
8. Improve API proxy observability: fix Unix-second timestamps in recent logs and allow usage charts to switch between model and API-key dimensions.
9. Harden sensitive files and credentials: create private files with restrictive permissions, compare proxy keys in constant time, and avoid printing the full proxy key in daemon output.
10. Keep deployed remote proxies synchronized after account changes and discover Zig installed through WinGet on Windows.

#### 中文

1. 优化 macOS 状态栏和用量标签：使用彩色应用图标，默认仅显示一周剩余用量，可选显示 5h / 1w 标签，选择“不显示”时隐藏整个状态项；即使两个周期当前数值相同，账号用量栏仍分别标注 5h / 1w。
2. 大幅降低默认模式下的后台耗电：移除 Codex 推理保活请求，去重刷新任务，在应用的整个主窗口隐藏时暂停前台轮询；Token 汇总与详细成本分析都会复用未变化文件的逐文件结果，并对增长日志采用尾量读取，避免反复完整扫描。详细分析现固定为每分钟增量刷新；进入分析页不再额外触发刷新，并移除刷新模式 toggle。
3. 改善首次启动账号反馈：立即显示本地账号与上次保存的额度快照，并发刷新远端额度和非关键启动任务；新鲜度提示仅在首次加载期间出现，刷新成功后自动隐藏。失败或暂无数据状态仍会保留，其中失败提示直接显示简短原因，悬停时仍可查看完整错误。
4. 修复 Plus 升级为 PRO 后的启动与状态栏账号识别：当认证元数据仍显示 Plus 时复用带缓存的 PRO 账号，刷新期间继续显示上次额度，并正确选中当前账号。
5. 统一本机 Token 分析与 7 日热力图：根据累计 Token 快照计算实际增量，忽略累计值未变化的重复广播，并排除 fork 会话中已验证的父会话历史回放。小时数据按本地时间分桶，保留有效色阶，标签跟随界面语言，并在悬停时立即显示精确 Token 数量。总成本、7 日成本、项目、会话、prompt 与热力图现共用相同的本机日志模型计价。7 日成本采用前 7 个完整本地自然日，成本预警采用滚动最近 168 小时。分析页不再请求或缓存官方 Profile 活动量。
6. 切换账号时保留共享 Codex 配置：MCP、hooks、features、宠物设置及其他用户配置跟随当前配置保存，模型供应商字段仍按账号隔离。
7. 拒绝导入缺少有效 refresh token 的会话，并引导使用 OAuth 或完整 `auth.json`，避免保存后无法刷新的账号。
8. 改善 API 反代可观测性：修复近期日志 Unix 秒级时间戳显示错误，并支持用量图表按模型或 API Key 两种维度查看。
9. 加固敏感文件与凭证：敏感文件创建即使用严格权限，代理密钥采用常量时间比较，守护进程不再输出完整代理密钥。
10. 账号变化后自动同步已部署的远程代理，并在 Windows 上发现通过 WinGet 安装的 Zig。

- v2.4.0
  1. macOS 支持启动新版 `ChatGPT.app`，并继续兼容旧版 `Codex.app`、`Codex Desktop.app` 与 `codex app` 回退
  2. 切换账号时按已验证的桌面主进程树安全重启 ChatGPT/Codex，避免误杀终端独立运行的 Codex CLI
  3. 补充 ChatGPT/Codex 启动兼容测试与使用说明

- v2.3.0
  1. API 反代新增 GPT-5.6 Sol、Terra、Luna，并兼容 `gpt-5.6` 与常见历史别名
  2. 支持完整推理强度与速度入口，默认使用 `gpt-5.6-sol`、`xhigh`、`fast`
  3. GPT-5.6 请求适配 Codex 0.144.0 Responses Lite 契约
  4. 一键绑定本机反代时为缺失配置写入新的模型、推理强度与速度默认值
  5. 补齐远程 proxyd 打包源码，并更新 GPT-5.6 三种模型的成本估算费率

- v2.0.1
  1. 修复 Codex 反代备份目录权限，避免恢复原配置时因目录不可访问失败
  2. 优化用量刷新令牌过期提示，避免误判为账号授权彻底失效

- v2.0.0
  1. 优化了整体UI
  2. 增加CLI
  3. 增加运行热切换
  4. 增加Anthropic Message 兼容
  5. 增加TUI,CLI
  6. API 反代面板增加一键切换 Codex App/CLI 到本机反代地址，并支持恢复原配置
  7. 恢复账号列表全部导出按钮
  8. 桌面端 API 反代改为监听内网地址，内网 Base URL 可被其他设备访问
  9. API 反代模型范围收窄为 gpt-5.4、gpt-5.5、gpt-image-2

- v1.9.5
  1. 修复重新登录问题
  2. API 反代逐个模式增加 session affinity，支持 wrapper/app bind 场景下不关闭 Codex App/CLI 的运行中轮换
- v1.8.9
  1. 同步版本号并发布补丁更新
- v1.8.8
  1. 增加保活
- v1.8.7
  1. 增加账号是否参与 API 反代的开关
  2. 关闭参与反代后，该账号不再进入反代负载均衡候选池
  3. 同步版本号并发布补丁更新
- v1.8.5
  1. 支持通过代理暴露 Codex 账号图片生成能力
  2. 保持最新发布基线下的 Codex 流式兼容性
  3. 同步版本号并发布补丁更新
- v1.8.4
  1. 增加 Codex token 用量统计与展示
  2. 修复 gpt-5.5 代理
  3. 修复若干问题
  4. 同步版本号并发布补丁更新
- v1.8.3
  1. 修复刷新用量后账号 profile 配置不完整提示
  2. 同步版本号并发布补丁更新
- v1.8.2
  1. 同步版本号并发布补丁更新
- v1.8.1
  1. 增强 token 保活刷新，过期 refresh token 会提示重新授权
  2. 支持 gpt-5.5 API 反代模型名映射
- v1.8.0
  1. 同步版本号并发布
- v1.7.7
  1. 修复 Cursor / Codex 插件接入时 `prompt_cache_retention` 参数导致的上游报错
  2. 修复 Windows 下已设置 Codex 启动路径仍无法拉起的问题
  3. 增加微软应用商店安装目录与 WindowsApps 路径探测
  4. 补充 CC Switch 通过 `responses` 协议接入 Codex 反代的文档
- v1.7.6
  1. 兼容官方 Codex 插件使用 `gpt-5.4` 模型名
  2. 保持兼容 `gpt-5-4` 历史别名
- v1.7.5
  1. 修复图标问题
  2. 修复导入导出问题
- v1.7.2
  1. 修复 Windows 11 下重复启动会产生多个实例和托盘图标的问题
- v1.7.1
  1. 修复在windows系统上的稳定性
  2. 修复打包版本号未同步的问题
- v1.7.0
  1. 修复在windows系统上的稳定性
- v1.6.4
  1. 修复代理问题,增加稳定性
- v1.6.3
  1. 修复 Windows 远程连接/部署时临时 SSH 私钥权限过宽导致连接失败的问题
- v1.6.2
  1. 恢复全部导出按钮
- v1.6.1
  1. 增加稳定性,导出支持单选
- v1.6.0
  1. 增加稳定性
- v1.5.5
  1. 修复统一账号切换问题
- v1.5.4
  1. 修复端口占用
- v1.5.3
  1. 修复稳定性
- v1.5.0
  1. 优化整体登录的逻辑和ui
- v1.4.1
  1. 去除工作区相关,因为无法获取到用户工作区
- v1.4.0
  1. 支持自己选择codex路径
  2. 优化opencode 授权
- v1.3.2
  1. 优化UI
- v1.3.1
  1. 增加工作区名字显示
- v1.3.0
  1. 修复同一工作区下不同账号会互相顶掉的问题
  2. 修复账号存储损坏时被重建清空的问题
  3. 补齐远程部署缺少 Rust 工具链时的自动安装路径
- v1.2.1
  1. 增加账号别名编辑
- v1.2.0
  1. 优化设置页信息布局，增加版本信息、GitHub 仓库直达链接、问题反馈入口、版本发布与更新日志入口。
  2. 重做应用图标
- v1.1.3
  1. 修复 Windows 构建失败问题，整理跨平台条件导入
- v1.1.2
  1. 将本地 API 代理上游总超时调整为 30 分钟，避免长请求在约 180 秒时被中断
- v1.1.1
  1. 同步版本号并发布
- v1.1.0
  1. 增加opencode客户端启动
  2. 增加导出功能
  3. 修复若干问题
- v1.0.1
  1. 优化黑色主题,修改多账号同步问题
- v1.0.0
  1. 整体布局重构，更接近原生体验
  2. 优化若干体验问题
  3. 优化远程代理服务器连接
- v0.6.3
  1. 修复反代服务器路径检测问题(打包版走的是 GUI 进程环境，和终端里的 shell 环境不同)
- v0.6.2
  1. 更新刷新错误文案
- v0.6.1
  1. 修复cursor无法代理的问题
- v0.6.0
  1. 增加反代理远程服务器支持 （测试版本，预计会有一些问题）
  2. 支持cloudflared公网访问支持
- v0.5.5
  1. 修复反代理间歇性失效问题
- v0.5.1
  1. 优化布局
- v0.5.0
  1. 增加 API 反代功能
- v0.4.1
  1. 增加日语韩语支持
- v0.4.0
  1. 国际化支持en
  2. 欢迎大家提交pr, 进行国际化开发
- v0.3.3
  1. 增加刷新错误提示
- v0.3.2
  1. 增加用量排序
- v0.3.1
  1. 优化UI表现
- v0.3.0
  1. 修复关闭无效的问题
  2. 优化弹窗样式
- v0.2.7
  1. 增加 用量接口候选
  2. 修复 添加账号偶尔出现消失问题
- v0.2.5
  1. 优化 app 启动退出。
- v0.2.4
  1. 优化整体 UI 布局。
  2. 增加后台运行。
- v0.2.3
  1. 设置增加切换账号是否重启编辑器（兼容 Codex 编辑器插件）。
  2. 修复启动稳定性问题（配置文件报错时自动恢复，避免崩溃）。
  3. 修复 Windows 下 opencode 认证文件目录识别不正确的问题。
- v0.2.2
  1. 设置中增加 Opencode 快捷切换功能，开启后切换 Codex 同时会切换 Opencode 授权。
  2. 优化下载页样式。
- v0.2.1：优化整体启动方式。
