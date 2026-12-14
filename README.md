# Imaginarium

用 Rust 和 Dioxus 编写的个人写作站点。文章、短记和归档在同一个 Cloudflare Worker 上动态读取；`/studio/` 是单账号写作后台。发布内容不需要重新构建站点。

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/RS-Imagine/Imaginarium/tree/main)

## 部署到 Cloudflare

- **新建站点**：用上面的一键部署按钮从 `main` 创建新仓库和 Worker。在同一账户开通 [R2](https://developers.cloudflare.com/r2/get-started/)，为 `STUDIO_BUCKET` 选一个全新的私有桶，不公开访问。首次部署使用 [`workers.dev`](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/)，不填域名或迁移参数。
- **使用已有 GitHub 仓库**：在 Cloudflare Workers Builds 连接仓库，生产分支选 `main`，根目录用仓库根目录。构建命令填 `npm run build`。默认部署可保留 Cloudflare 的 `npx wrangler deploy`；若使用下方的旧桶或域名构建变量，将部署命令改为 `npm run deploy`。让 `STUDIO_BUCKET` 绑定到该站已有的私有桶，不要换桶。
- **设置登录**：在 Worker 的 Settings → Variables and Secrets 添加两项运行时 Secret：`IMAGINARIUM_STUDIO_USERNAME` 和 `IMAGINARIUM_STUDIO_PASSWORD`。用户名不含空白、最多 64 字节；密码建议用密码管理器生成 24 位以上的随机密码（至少 16 个字符、6 种不同字符、最多 256 字节）。没有默认密码，不需要 Cloudflare Access。部署后访问分配的 HTTPS 地址，再进入 `/studio/`。

不要把密码填到仓库、构建变量或公开配置。缺少后台登录或私有存储绑定时，Worker 会返回 503。常规部署不需要 D1、额外校验桶或迁移开关。

## 站点使用

- **读者**：从首页切换常用栏目可在同一页面更新内容；文章详情仍有可分享的链接。关闭浏览器脚本也能通过普通链接阅读。
- **站长**：在 Studio 管理文章、短记、不同署名和头像、网站信息。登录账号只有一个；署名不是登录账号。草稿和已发布版本分开，修改草稿不会立即改变前台。
- **部署**：正常仅更新当前 Worker 的代码，不清空已有 R2、不改文章与短记。关闭浏览器脚本、根路径导航与旧站只读试阅是不同功能，接入旧站不会自动将它变成此站的公开内容。

## 从 CloudInk 只读试阅（可选，不切换旧站）

全新站点只需要上面的 **2 个登录 Secret、1 个私有 R2 桶 `STUDIO_BUCKET`**。已有 CloudInk 的站长如果想在 Studio 试阅旧站的**当前公开版本**，只需再接入 **1 个已有的旧站 R2 桶**；不需要额外登录凭据、ZIP、预览开关、媒体报告或重复填写域名。

任选一种方式，**不要两种同时配置**：

- 推荐：在 Settings → Build → Build variables and secrets 设置 `IMAGINARIUM_CLOUDINK_SOURCE_BUCKET`，值为旧站实际使用的 R2 桶名（不是旧 Worker 中的绑定名 `STORAGE`）。保留这个构建变量，继续使用 `npm run deploy`。
- 已通过文件管理绑定：在 `wrangler.json` 的 `r2_buckets` 追加 `{"binding":"CLOUDINK_SOURCE","bucket_name":"cloudink-existing-private","remote":false}`（换成实际旧桶名），不设置上述构建变量。不要替换 `STUDIO_BUCKET`，也不要仅在控制台手动配置后依赖后续部署保留绑定。

部署后登录 `/studio/`，打开「网站设置 → 试阅 CloudInk 已发布内容」。试阅只识别旧桶里明确指向当前发布的版本；未发布、格式不符或读到一半版本更换时不会回退到草稿或历史。连接旧桶不会导入稿件、改变公开站点或写回 CloudInk。只读是 Rust 适配器的行为，不是 R2 绑定授予的权限；`remote:false` 仅约束本地调试。

未配置旧站地址时不能确认历史正文里的绝对图片地址属于旧站，后台试阅会安全降级，不会向任意网址取图。把旧 URL 切换给公开读者、开放公开旧图或运行发布迁移，都不是上述绑定自动开启的功能，需要单独验证并显式启用。

## 自定义域名（可选）

第一次用默认域名即可。要改用自己的域名，可在 Cloudflare 的 [Domains & Routes](https://developers.cloudflare.com/workers/configuration/routing/custom-domains/) 给 Worker 添加空闲的 HTTPS 自定义域名。如果希望由部署脚本管理它，在 Settings → Build → Build variables and secrets 设置可选的 `IMAGINARIUM_CUSTOM_DOMAIN`，只填主机名（例如 `notes.example.org`），保留 `npm run deploy`，不要把域名填成运行时 Secret。

脚本配置自定义域名时会关闭该 Worker 的 `workers.dev` 入口。若已在用旧网站的正式域名，不要把它直接分配给新 Worker；迁移域名和数据应单独验证。这里的默认部署不会切换现有 CloudInk 网站。

## 代码与部署入口

- `src/studio/`：后台、内容模型和 Worker 路由；公开页面按 R2 发布状态生成。
- `src/ui.rs`、`src/theme.rs`、`reader/shell/`：Dioxus 界面、Rust 生成的样式和浏览器端 Rust/Wasm 增强。
- `build-worker.sh`、`wrangler.json`：生成 Worker 和前端资产；`npm run deploy` 先生成部署配置，再运行 Wrangler。
