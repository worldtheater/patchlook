# Project State

## Purpose and Boundaries
- Patchlook 是 MIT 开源的 Rust／GPUI Kit 桌面 Git 查看器，面向 macOS、Windows、Linux。本地默认只读；启用读写后支持文件／文件夹／连续改动块的暂存、取消暂存和确认后丢弃，以及当前仓库／窗口内的撤销重做。Linux 服务器经 SSH 只读浏览。应用不执行 commit、checkout、fetch、pull 或 push；外部改动手动刷新。
- 独立文本比对无需仓库或 Git：粘贴文本、打开／拖入 UTF-8 文件，后台比对；内容只存在窗口内，不保存、不写回原文件。Git 文本 diff 同样要求 UTF-8，支持的图片独立预览，其他二进制仅展示变化信息。
- Git 浏览本地依赖 PATH 中的 Git；SSH 依赖客户端 OpenSSH 与服务端 Git／POSIX shell／常用 Linux 工具。支持密码、普通／加密私钥及默认密钥／agent。勾选后在系统凭证库记住密码或口令。不支持交互式 MFA、修改服务器密码或远程写操作。

## Current Architecture
- `main.rs` 在 GPUI 初始化前处理 ASKPASS 子进程，其余初始化主题、菜单和窗口；包名 `patchlook`，标识 `dev.patchlook.app`。`build.rs` 将 ICO 嵌入 Windows EXE，失败中止构建；标题栏控件隔离原生拖动命中。`text_compare.rs` 独立管理两侧 EditorState、导入任务和 DiffState，输入／结果共用空间；`text_diff.rs` 用 similar 在内存生成完整上下文 patch，再交 Kit 解析；`ui.rs` 共享图标按钮、语言菜单、主题按钮及分隔线；DisplaySettings 同步同进程窗口的语言／外观，仓库窗口同步内存偏好，文本窗口读最新偏好后只更新显示字段，避免覆盖仓库记录。
- `git.rs` 封装 Git CLI，RepositoryLocation 区分本地与 SSH；`git/transport.rs` 引用远程 POSIX 参数、复用分帧 SSH 会话，历史独立流式连接。NUL 分隔路径、禁用可选锁／外部 diff／textconv，完整上下文取 `i32::MAX / 2`，避免 Windows Git 溢出。窗口保留认证会话，切回复用；手动断开／重连／移除／关窗口终止对应会话并拒绝旧句柄。启动仅恢复本地仓库，远程须显式连接。
- `ssh_auth.rs` 以随机令牌保护本机内存通道供同一可执行文件 ASKPASS 取凭据，严格匹配目标提示。`ssh_credentials.rs` 经系统凭证库存储用户明确记住的凭证，按主机、端口、账号、认证方式、密钥和 SSH 配置区分。连接及仓库加载成功后应用保存或忘记操作。`ssh_host.rs` 排队展示首次 SHA-256 指纹确认，明确接受后由 OpenSSH 写入 known_hosts；后续严格验证，变更／撤销密钥拒绝连接，不自动覆盖；关闭窗口拒绝待处理请求。
- `git/staging.rs` 用 add／reset 更新明确路径，用 `git apply --cached` 更新块；丢弃反向应用工作区，保留索引。写前核对状态及两侧补丁，拒绝过期选择；`review.rs` 合并同路径，通常显示 HEAD → 工作区并标注块状态，第三版本／抵消／无法映射时分成 HEAD → 索引、索引 → 工作区。`git/undo.rs` 保存相关索引或文件字节／权限，恢复前核对 HEAD 与快照，只恢复明确路径；区分意向添加与真实空文件，兼容 SHA-1／SHA-256。
- `app.rs` 的 Working／History ChangeState 分离，Repos／History 共用历史快照；缓存列表、选择、树、滚动、diff及任务。已加载 Tab 不重读 Git；切仓库／刷新使另一快照失效，切浏览分支只重载历史。选择／目标／已加载仓库分离，取消过期任务；数据就绪后替换，Repos 进入新文件先展示目标加载态。写后只重算受影响路径、状态变化项及当前预览，复用其余统计／进度；仅当前仓库保留界面快照。
- `git/submodules.rs` 从索引 gitlink 发现直接子模块，在子模块目录内解析独立 `.git`，避免 Windows 反斜杠导致 gitfile 相对路径误判，禁止回落父仓库；进入后复用普通仓库功能，嵌套按进入逐层发现。SSH 子模块共享父认证会话，断开／重连清理共享连接。Preferences 持久化父子关系及各自浏览分支，子模块不重复列在顶层；移除父记录连同后代，不删除文件。
- 文本 diff 解析、虚拟滚动、复制及主题来自 Kit DiffFile／DiffState；视口／行高变化在绘制后通知，不依赖移动窗口触发首次布局。`change_tree.rs` 分离已跟踪／未跟踪树，批量操作限后代；`image_diff.rs` 处理图片；`external_open.rs` 用平台 API 列出应用图标，打开工作区最新文件，删除文件打开退出时清理的旧版本副本。
- `strings.rs` 管理九语言资源；`themes/` 统一配色，浅色沿用 Kit 语法色、正文深灰，暗色低饱和；暗色编辑器主题按当前 syntect 后端使用 `editor_*` 字段，行号栏继承不透明编辑器背景，避免横向滚动透字。Preferences 在系统配置目录原子替换 JSON。About 及 SSH Dialog 复用 Kit 弹窗／Presence，遮罩同步淡入淡出、遵循减少动态效果。Windows／Linux 窗口内菜单提供文本比对、关于、退出；macOS 系统菜单。
- `desktop.yml` 在 main／PR 三平台检查与开发打包，匹配 Cargo 版本的 v 标签执行正式 macOS 签名／公证与三平台 Release 草稿。`scripts/package.py` 默认 ad-hoc，正式签名失败不降级。`website/` 无前端依赖，Python 生成九语言主页及最新正式 Release 的下载版本／链接／附件 SHA-256；`release-sync.yml` 在最新正式 Release 发布／编辑后分开调度默认分支的 Pages 与独立 tap `update.yml`，跳过草稿／预发行及旧版本编辑；Pages 保留 main 环境限制。跨仓库调度使用仅有 tap Actions 写入权限的 `HOMEBREW_TAP_TOKEN`；tap 自身令牌负责校验后提交，六小时定时检查保留。两端从最新正式 Release 读取下载 URL／SHA-256，Homebrew 使用带公证票据的 macOS ZIP。

## Project Conventions
- 后续定制需求在 `jiangzhimingx/patchlook` 的 `custom/patchlook` 分支开发。该分支基于 macOS 预览包使用的功能提交 `987acf9`。
- GPUI 统一从 `gpui_kit` 导入，复用主题／控件；界面文案在九份 `locales/*.json`，键及占位符一致。Kit 0.8.0 的基础为 fork revision `a816d86870c469b472c2453a10945d2564d380be`，查找和差异总览接口在 `jiangzhimingx/patchlook` 的 `deps/gpui-kit-diff-search` 分支，固定 `680e3786572d02d71963fe8119d31d7a7c5a019f`。维护 Cargo.lock，升级及补丁归属见 `docs/development.md`。
- `.gitattributes` 强制 shell 脚本 LF；嵌入 SSH worker 不得随 Windows 检出转 CRLF，所有平台测试内嵌脚本换行。
- Git 基线：未暂存比较索引与工作区，暂存比较 HEAD 与索引；根提交按新增，合并提交比较第一父提交。历史／搜索固定首次解析的分支 tip；搜索完整消息忽略大小写的子串或 SHA 前缀，每页 100 条加一条前瞻。
- 测试共享进程级 locale，须串行：`cargo fmt --all -- --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked -- --test-threads=1`；交互验收使用 Release，打包改动另跑 Python 3.11+ 的 scripts 单元测试。系统应用查询／本机认证 socket 测试需要系统能力，不以沙箱失败判功能失败。
- 自动化使用临时仓库／配置；用户授权 `../patchlook_test` 交互测试，按其 README 恢复。SSH fixture 由 `scripts/ssh_test.py up/down` 管理，密钥／配置仅在忽略的 `dist/ssh-test/`，端口绑定本机、不挂载宿主仓库；真实 SSH 测试默认忽略。动画／短暂视觉变化由用户验收。
- Cargo 默认使用检出的 `target/`。本机由 DriveKind 登记 Cargo 工作区，构建和测试按挂载状态选择外盘或本地；运行、打包及 SSH 测试在同一操作中加载 Git 本地排除的 `.drivekind.env`，通过 `cargo metadata` 定位产物。DriveKind 为可选的本机设置。dev 为 line-tables-only、packed split-debuginfo，test 继承 dev，保留增量，常用检查保持相同特性组合。

## Implementation State
### Implemented
- 独立文本比对：菜单／欢迎页／⌘N 或 Ctrl+N 打开，两侧粘贴、选择或拖入文件，也可一次拖入两个；交换左右，开始比对（⌘Enter／Ctrl+Enter）、返回编辑、关闭窗口快捷键。默认并排且关闭折行（不继承仓库折行偏好），支持行内、语法语言选择、手动折行及相同内容折叠；相同文本明确提示。标题栏复用主窗口的语言／主题切换；操作为图标按钮与 tooltip，左右名称／打开入口与比对控制合为一行 32 px 工具栏，左右各占内容区一半，结果操作不挤动标题；开始比对、文件夹与编辑（铅笔）按钮常驻；结果页可返回输入区编辑导入文件的临时副本或粘贴替换任一侧内容，输入页编辑按钮禁用，无上下差异按钮。标题栏刷新（⌘R／Ctrl+R／F5）重读文件，保留粘贴侧；结果页刷新／换文件会后台生成新 diff，全部成功后统一替换，失败保留原内容。只读文件快照，无 Git 写入口和内容持久化。代码及中英文使用说明已完成。
- 仓库连接：本地选择、SSH 主机／端口／用户名／路径分开填写，密码或密钥，高级配置可选；秘密可切明文，切认证清空。六类非秘密字段各留 20 条可删除历史。Recent 按名称排序，远程先显示连接占位；连接状态及更多菜单支持断开／重连，切仓库保留认证。仅两种仓库同时存在时显示可折叠“本地／远程”标题。本地仓库详情独立于当前选择，后台读取 Git 远端、HEAD 最近 365 天逐日提交及源文件字节占比；按周排布热力图，语言用不同色相，路径可打开和复制。
- 子模块：父仓库双行名称／路径、子模块 30 px 单行，树线表达层级、选中背景边界一致，完整路径 tooltip。普通根条目无箭头占位，有子模块才留栏，箭头仅颜色响应 hover；未初始化禁用。用户已验收本地与 SSH 效果，已提交 `e5d8001`。
- Recent 顶层仓库的右键菜单和减号共用移除逻辑。移除父仓库时一起清理后代的最近记录，保留本地检出。移除其它条目时保留当前选择。重新添加父仓库会重新发现子模块。
- Repos 三栏，中栏上下分隔提交与改动文件，文件树常驻，直接切换右栏 diff；Changes／History 保留 Tab 选择、滚动和筛选；Recent／Branches 默认等高，拖动比例持久化。分支整行切浏览、眼睛标记查看项，不改 HEAD；顶部分支随视图，History 不重复标分支。未筛选的历史列表支持 Shift 点击连续区间，按最旧提交的第一父提交（根提交用空树）到最新提交显示净变化，端点须有祖先关系；区间复用文件列表、统计、预览和外部打开。差异工具栏上下箭头复用 Kit 的差异块导航，在当前文件内跳转。历史搜索超过 20 条常驻，Load more 为尾项；消息匹配高亮、SHA 不高亮；提交说明可选／显隐，点击 SHA 复制后原位短暂提示。
- Recent 按显示路径筛选仓库，匹配子模块时展开其父级。Branches 按名称筛选本地和远程分支。两个列表实时筛选，匹配任一空白分隔关键词，忽略大小写，清空后恢复全列表和原来的折叠状态。
- 文件树／平铺与统计：主流类型图标、状态色、根路径 `.`、移动来源；键盘父子／相邻导航，选文件均打开 diff。目录行 22 px、图标树 16／平铺 20 px；轻填充文件夹、紧凑勾选间距，路径 tooltip 只绑名称。120 ms 内连续选文件尾随防抖，单次立即加载。
- 本地写入：同文件单条，空框／横线／对号表示暂存程度，部分显示 x/y；目录／分组批量操作限后代。右侧行号栏勾选连续块，左侧 `»` 确认丢弃，无单行入口或额外缩进；已暂存背景保留 30%，hover 半透明，行号不触发整行选择。撤销／重做每次点击一步，跨文件共用栈，刷新保留，切仓库／关窗口清空，外部冲突拒绝覆盖；二进制／非普通文件仅整文件操作，冲突交外部工具。
- Git diff：并排／行内、语法与行内高亮、折行、同步滚动、复制、上下文折叠；仓库和独立文本窗口共用 3,000 字节的单行行内高亮上限，超长行保留整行底色；波浪分隔线按方向每次最多展开 20 行，剩余一行仍折叠，顶部全部展开／收起保留；改动状态改变而文本不变时不替换 diff，补丁变动保留稳定源视口。图片支持适应／1:1／缩放。持久化外观、语言、diff 布局、文件列表样式、行号／统计／折行／说明、Recent、浏览分支和 Repos 侧栏比例；其余窗口／Tab／选择／搜索不保存。每窗口默认绿灯闭锁只读，橙灯开锁读写；锁按钮无文字、tooltip 说明，操作中禁用保持外观。
- 仓库文本 diff 的差异色块和半透明滚动滑块共用右侧轨道。色块和滑块按当前折叠状态下的显示行定位，新增为绿、删除为红、替换用双色，悬停显示改动类型和行号，点击跳转。左缘可拖动调整宽度，默认 28 px，窗口内切换文件保留宽度。
- 仓库和独立文本 diff 共用 `diff_search.rs`。单行选区在释放鼠标后匹配，⌘F／Ctrl+F 唤出字面查找，输入防抖及后台取消避免扫描积压。折叠行参与匹配，导航仅展开命中附近，未改两侧行共用命中计数。
- 应用菜单的快捷键设置支持录入、冲突提示和恢复默认，保存到本地 Preferences 后立即更新 GPUI 键位。macOS 默认 ⌘↑／⌘↓ 在 diff 正文跳转差异，⌥⌘←／⌥⌘→ 按列表顺序切换改动文件。查找和刷新可改键，刷新另有 F5。快捷键由当前窗口的 GPUI 事件处理。
- About、logo、许可证、中英文 README及真实浅暗截图；九语言主页提供语言菜单、直接切主题、平台下载浮层、Homebrew、单行 SHA-256 和复制，缺失／无效附件哈希阻止构建。SEO 元数据／JSON-LD／sitemap 与内容同源，Google 验证标签已部署；项目 Pages 的 sitemap 需自行提交站长工具。

### In Progress
- [paused] 提交说明局部高亮及实时拖选：用户决定等待 Kit Base 上游；当前 SelectableText 缺局部高亮 API，拖选变化未重绘。列表高亮已完成。

### Next
暂无已确认的后续范围。

## Known Problems and Risks
- P2 [risk]: diff 布局／上下文／滚动依赖 Kit fork；升级核对上游合入，并保留消费方 `tests/diff_layout.rs`、`tests/scroll_bounce.rs` 回归。

## Open Decisions
暂无。

## Verification
- 右键移除和 SSH 凭证已通过 Linux 格式、Clippy 和 138 项常规 Rust 测试。使用两套隔离 OpenSSH 服务运行了 9 项真实连接测试，并用隔离的 Linux Secret Service 凭证库验证两台服务器的凭证可以独立保存、读取和忘记。右键回归覆盖子模块、当前选择和重新发现。
- 应用内快捷键已通过 Linux 格式检查、Clippy 和 137 项 Rust 测试，9 项 SSH fixture 测试按配置跳过。界面回归覆盖 diff 与查找框的焦点隔离、文件跳转、冲突提示、保存即生效和恢复默认。
- 合并总览与滚动条后，Linux 格式检查、Clippy、136 项 Rust 测试及 4 项打包脚本测试通过，9 项 SSH fixture 测试按配置跳过。界面回归覆盖拖宽／拖窄、拖滑块滚动、点色块跳转和折叠后可见比例。
- Diff 查找已从固定 Git 依赖通过 Linux 格式、Clippy、全量 Rust 测试（136 通过，9 项 SSH fixture 测试按配置跳过）及 4 项打包脚本测试。界面回归覆盖拖选期间零匹配、松手后匹配、快捷键和折叠上下文中的命中跳转。
- 差异总览已通过 Linux 格式检查、Clippy 和全量 Rust 测试（134 通过，9 项 SSH fixture 测试按默认配置跳过）。界面回归验证视口外新增／删除的相对位置、点击跳转及文件选择。
- `custom/patchlook` 的仓库与分支搜索已通过 Linux 格式检查、Clippy 和全量 Rust 测试（133 通过，9 项 SSH fixture 测试按默认配置跳过）。覆盖多关键词、大小写、远程仓库、折叠子模块、清除搜索与选择分支，并通过提交区间、常驻文件树和差异块跳转回归。
- 常驻文件树和差异块跳转已通过 Linux 全量 Rust 测试（131 通过，9 忽略）、Clippy 与 4 项打包脚本测试；提交区间的回归也通过。
- 临时 macOS 预览构建的 arm64 和 x86_64 均通过 Rust 测试与 DMG 完整性校验并上传 Actions 附件。预览使用 ad-hoc 签名，未做 Apple 公证或安装实机验收。[构建 45962678864](https://github.com/jiangzhimingx/patchlook/actions/runs/45962678864)
- 提交区间已通过 Linux 全量 Rust 测试（130 通过，9 忽略），覆盖 Shift 点击、返回单选、区间内切换文件、净变化抵消、根提交和分叉端点。macOS／Windows 尚未本机交互验收。
- v0.1.8 的行内高亮上限 3,000 字节与波浪分隔线分批展开已通过本地检查及三平台 CI：macOS 129、Windows 127、Linux 128 项 Rust 测试，打包脚本 4 项；真实 SSH fixture 按配置忽略。9 项 diff 回归覆盖并排／行内、首／中／尾折叠区、双向 20 行展开和剩余一行，旧 Kit 可复现失败。四份正式附件已核对摘要／归档，macOS App／DMG 公证票据及 App 签名／Gatekeeper 通过。实际视觉效果由用户验收，Windows／Linux 未实机验证。
- 仓库详情已通过 macOS 测试，覆盖空仓库、逐日计数与日期边界、热力图宽度、已提交文件大小及跨仓库复制路径；子模块 118 项常规及 9 项 Docker SSH／界面测试通过，用户确认本地与 SSH 可用；暂存／撤销用真实提交树覆盖第三版本、改名、二进制、CRLF、意向添加、SHA-1／SHA-256及外部冲突。SSH 已覆盖密码／加密私钥、主机信任／变更拒绝、凭据隔离、断线重连及连接复用；用户确认 macOS → WSL、Windows SSH 可用。新功能之外未重跑这些真实远程测试。
- [v0.1.9 正式版](https://github.com/worldtheater/patchlook/releases/tag/v0.1.9) 于 2026-12-01 07:41 UTC 发布，指向 `2e37e91`；[构建 46596882563](https://github.com/worldtheater/patchlook/actions/runs/46596882563) 三平台检查、打包和上传通过。四份公开附件均下载核对长度及 SHA-256，归档完整；macOS App 签名及 App／DMG 公证票据通过。
- v0.1.9 [发布同步](https://github.com/worldtheater/patchlook/actions/runs/46600467079) 已实测由正式发布事件自动触发。[Homebrew 更新](https://github.com/worldtheater/homebrew-tap/actions/runs/46600493704) 完成安装、审计、签名与公证验证后提交 `dd1202f`，Cask 版本、URL 和 SHA-256 与正式版 macOS ZIP 一致。
- [主页部署](https://github.com/worldtheater/patchlook/actions/runs/46600527064) 后核对线上九语言的显示／结构化版本及三平台 URL／SHA-256，均与 v0.1.9 Release 一致。既有桌面／窄屏交互、复制哈希和 Google 验证标签曾验证；站长工具收录及 AI 引用无完成证据。

## Source Pointers
- `src/{main,app,text_compare,text_diff,ui,preferences,strings}.rs`、`locales/`、`themes/` — 窗口、状态、文本比对、偏好和多语言。
- `src/git{.rs,/transport.rs,/ssh_worker.sh,/staging.rs,/review.rs,/undo.rs,/submodules.rs}`、`src/{ssh_auth,ssh_credentials,ssh_host,remote_repository}.rs`、`tests/` — Git／SSH及写入契约、回归。
- `src/{change_tree,image_diff,file_icons,external_open,about}.rs`、`assets/` — 列表、预览、系统打开与关于。
- `README*.md`、`docs/development.md`、`scripts/`、`.github/workflows/`、`website/` — 依赖、构建／发行、SSH fixture和主页；独立 `worldtheater/homebrew-tap` 维护 Cask。
