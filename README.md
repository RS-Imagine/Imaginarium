# Imaginarium

用 Rust 和 Dioxus 搭建个人写作站。读者从 `/` 进入，站长在同一个域名的 `/studio/` 写作。一个 Cloudflare Worker 负责渲染和发布，一个私有 R2 桶保存内容。发布文章或短记不需要重新部署。

前台与 Studio 共用暖色明暗主题、Dioxus 导航和玻璃材质。Studio 的三个主入口是文章、短记和图片，圆形设置按钮收纳基本信息、外观与图标、关于页面、作者与署名、备份与安全。手机和桌面的读者导航都以首页、文章和短记为主，「更多」收纳关于和归档。浏览器增强启用时，常驻导航在切换期间保持可用，站内请求只传内容和必要状态，不重复载入导航。桌面按主内容和侧栏显示加载骨架；手机固定底部 Dock，正文优先，辅助内容放到下方或既有的弹层、面板中。只替换变动的区域，保留浏览器历史和「减少动态效果」设置。首页、文章、短记、关于和归档的站内切换都使用根地址 `/`；文章详情仍可复制链接或直接访问；短记直接在列表中展示正文，没有独立详情页。外链、下载和禁用浏览器脚本时的普通链接保留原生行为。

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/RS-Imagine/Imaginarium/tree/main)

## 第一次部署

先在目标 Cloudflare 账户开通 [R2](https://developers.cloudflare.com/r2/get-started/)。无需 D1、Cloudflare Access 或自定义域名。根据是否已经持有仓库，选择一种方式：

### 新建仓库

点击上方[一键部署按钮](https://developers.cloudflare.com/workers/platform/deploy-buttons/)。它会复制源码并创建新仓库和 Worker，因此仓库名不能与已有仓库重名。为 `STUDIO_BUCKET` 指定全新的私有 R2 桶，在部署页面填写下方两个登录字段。不要开启桶的公共访问。

### 直接使用已有 GitHub 仓库

1. 在同一账户创建私有 R2 桶，默认名为 `imaginarium-private`。如果用了其他桶名，在仓库根目录的 `wrangler.json` 修改 `r2_buckets[0].bucket_name`，保留绑定名 `STUDIO_BUCKET` 和 `remote: false`。
2. 在 [Workers Builds](https://developers.cloudflare.com/workers/ci-cd/builds/configuration/) 连接仓库，选择 **Worker**，而不是 Pages。Worker 名称与 `wrangler.json` 的 `name` 一致，默认为 `imaginarium`。
3. 按下表配置构建。连接已有仓库时不要依赖一键部署表单；建好 Worker 后，手动设置下方两项运行时密钥。

| 设置 | 值 |
| --- | --- |
| 生产分支 | `main` |
| 根目录 | 仓库根目录 |
| 构建命令 | `npm run build` |
| 部署命令 | `npx wrangler deploy` |

### 登录 Studio

在 Worker 的 **Settings → Variables and Secrets** 确认两项[运行时密钥](https://developers.cloudflare.com/workers/configuration/secrets/)已设置，类型选 **Secret**。不要把登录信息放进构建变量或提交到 Git。

| 名称 | 要求 |
| --- | --- |
| `IMAGINARIUM_STUDIO_USERNAME` | 自设登录名，最多 64 字节，不能包含空白或控制字符。 |
| `IMAGINARIUM_STUDIO_PASSWORD` | 用密码管理器生成独立随机密码，建议 24 位以上。至少 16 个字符、6 种不同字符，最多 256 字节，不使用常见弱密码。 |

首次部署使用分配的 HTTPS `workers.dev` 地址。打开 `/studio/` 登录，没有默认账号。若首页或登录页返回 **503 站点尚未就绪**，先核对两项密钥、密码要求、R2 绑定以及模板中的 `STUDIO_VERSION_METADATA`。发布新 Worker 版本后可能需要重新登录。

## 写作与备份

- **写文章**：在 Studio 的「文章」打开稿件后，正文、预览、文章信息和发布都在同一页。桌面左侧写作、右侧改地址、署名和日期；手机用「写作 / 预览 / 文章信息」切换。 桌面「分栏」可联动滚动正文和预览。写作工具栏支持常用 Markdown 格式及图库插图；点「沉浸写作」可专注正文，按 Esc 或点退出按钮返回。保存草稿不会改动公开版；确认「发布」才公开当前内容。改地址并发布后，旧文章链接会转到新地址。 文章和短记的 Markdown 正文按 UTF-8 计可保存至 1 MiB；排版异常复杂时，系统会提示拆分，不会覆盖已发布版本。
- **写短记**：Studio 桌面端左侧选短记、右侧直接编辑。手机点已有短记会在选中卡片下方展开，点「写短记」会在列表顶部展开，不会另开页面。短记只需正文，可选署名和日期，不用填写标题、摘要或网址。可直接「发布」（按钮仅在确认公开版本更新后显示成功），也可先「保存草稿」，再从短记列表发布或撤回。
- **管理作者**：在 Studio 的「设置 → 作者与署名」新增常用作者，并点击姓名左侧的头像上传或更换 PNG。文章和短记共用作者名单：点击展开，点亮以署名，再点一次取消；署名按选择顺序排列。未选择作者时沿用站点默认署名。作者不是 Studio 登录账号。可把作者移出常用名单，已有稿件署名和头像不变；重新添加同名作者可恢复。
- **图片**：文章与短记编辑器都可从图库选择已有图片，或上传后在光标处插入。图库可多选（每批最多 12 张，逐张上传），也可搜索、预览、复制 Markdown 引用或改名。图库标出当前引用，文章、短记、相关设置正在使用或引用无法核实时，后台会阻止删除。未引用的图片可移入回收站并恢复；回收站不抹除文件，也不释放桶容量。复制和插图的默认图片描述是去掉扩展名的图片名称。上传有明确失败时可只重试未完成项；网络结果不明时先去图库核对，避免重复上传。单张最多 10 MiB，支持 PNG、JPEG、GIF、WebP、常见静态 AVIF、常见 ICO 和无压缩 BMP。长边最多 12,288 像素且总面积不超过 5,000 万像素；动图最多 240 帧，帧画布累计不超过 1 亿像素。每篇稿件最多引用 12 张不同图片，作者头像仍用 PNG。图库懒加载原图，不转码或更换原链接。稿件里的图片只在该稿件发布并引用时公开。
- **阅读**：从首页切换文章、短记和关于，可在同一页面更新内容。文章有独立详情链接，列表可按作者筛选或浏览归档，详情页支持复制链接；也可以订阅（`/feed.xml`）；短记正文、作者和发布时间都在列表显示，可通过日历按北京时间筛选。点「搜索」或按 Ctrl/⌘ + K 可在当前页打开搜索弹层，只查已发布文章。关闭浏览器脚本后仍可通过普通链接阅读，并使用独立搜索页。
- **网站设置**：在「设置」分别编辑基本信息、外观与图标、关于页面、作者和备份。保存只更新草稿。网站信息、文章和短记共用发布按钮，服务器确认公开版本更新后才显示成功。
- **站点图标**：在「外观与图标」左侧预览当前图标，右侧可上传、从私有图库选择、保存草稿或移除图标。原文件最多 50 KiB，支持静态 PNG、JPEG、GIF、WebP、常见 ICO 和无压缩 BMP；动图取第一帧。图标单边最多 1,024 像素，总面积最多 262,144 像素，以保护解码内存。公开图标统一输出为 PNG，前台和 Studio（含登录页）共用；只保存草稿不会改变公开图标。
- **备份**：在「设置 → 备份与安全」下载 ZIP，包含未发布内容，请私下保管。导出采用流式 ZIP，不再设 24 MiB 或 192 条的总量限制。Cloudflare 运行限制和普通记录 2 MiB 的单条限制仍适用（图片单独计算）。下载时请避免改动内容；若中断，重新下载完整备份。当前只支持导出，不提供文件导入或恢复。
- **更新**：后续更新代码时沿用同一个私有桶。换桶会改变站点读取的数据，删除桶会丢失其中的内容。当前 Worker 对页面发送 `noindex, nofollow`，不应把该标记当作访问权限控制。

## 自定义域名（可选）

先让默认地址正常工作。若要在部署时配置 [Custom Domain](https://developers.cloudflare.com/workers/configuration/routing/custom-domains/)，在 **Settings → Build → Build variables and secrets** 添加 `IMAGINARIUM_CUSTOM_DOMAIN`，填入同一 Cloudflare 账户管理的空闲主机名，不含协议、端口、路径或通配符。将部署命令改为 `npm run deploy` 后重新部署。此模式会为配置的域名生成路由并关闭 `workers.dev` 入口；默认部署命令不会读取这个构建变量。

## 源码与构建

| 位置 | 职责 |
| --- | --- |
| `src/ui.rs`、`src/theme/`、`src/theme.rs` | Dioxus 组件与 Rust 生成的样式，前台和 Studio 共用玻璃材质及明暗主题。 |
| `reader/shell/` | 读者端 Rust/Wasm 增强，负责同页切换和交互反馈。 |
| `src/studio/` | 写作界面、登录、路由、R2 读写及公开版本渲染。 |
| `build-worker.sh`、`wrangler.json` | 编译资源和 Worker，声明入口与绑定。 |

在 Linux x86_64 环境的仓库根目录运行：

```sh
npm ci
npm run build
```

读者端和 Studio 实时预览使用同一个 `browser` 编译配置，在一次构建中复用共享依赖，分别生成独立的 Wasm 模块。没有更新的 Studio 程序可由当前浏览器复用，仍须验证登录；页面、草稿和私有媒体不进入浏览器 HTTP 缓存。Worker 单独使用 `release` 编译。部署入口是 `build/index.js`；`target/reader-assets` 只包含配套静态资源，不能单独作为整站发布。构建产物无需提交。
