# Imaginarium

Rust + Dioxus 个人写作站。读者访问 `/`，站主在 `/studio` 写文章、短记和管理图片。一个 Cloudflare Worker 加一个**私有 R2 桶**，无需 D1；发布内容不用重新部署。

- **只用设计系统**：复制 [`ui/`](ui/README.md)，不需要网站源码、Node 或 Cloudflare 账号。
- **复刻完整网站**：使用整个仓库。下文所有命令在仓库根目录运行。

## 部署到自己的 Cloudflare

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/RS-Imagine/Imaginarium/tree/main)

先开通 [R2](https://developers.cloudflare.com/r2/get-started/)。一键部署从上游 `main` 创建新仓库；已有源码或自己的分支可直接在 [Workers Builds](https://developers.cloudflare.com/workers/ci-cd/builds/configuration/) 连接自己的 GitHub 仓库，选择 **Worker** 而不是 Pages：

1. 新建私有 R2 桶（默认 `imaginarium-private`）。改名时同步修改 `wrangler.json` 的 `bucket_name`，保留绑定名 `STUDIO_BUCKET`、`remote: false` 和版本绑定 `STUDIO_VERSION_METADATA`。
2. Worker 名称与 `wrangler.json` 的 `name` 一致。生产分支选 `main`，根目录不变，构建 `npm run build`，部署 `npx wrangler deploy`。
3. 设置两个 **Worker 运行时 Secret**（不是构建变量）：`IMAGINARIUM_STUDIO_USERNAME` 和 `IMAGINARIUM_STUDIO_PASSWORD`。用户名最长 64 字节，无空白或控制字符；密码至少 16 个字符、6 种不同字符，最多 256 字节。推荐密码管理器生成独立随机密码。
4. 打开分配的 HTTPS 地址，在 `/studio` 登录并发布。没有默认账号；私有桶不要开放公共访问。后续升级沿用原桶。

可选：要由部署脚本接管自定义域名，在构建变量设置 `IMAGINARIUM_CUSTOM_DOMAIN`（同账户的空闲主机名，不含协议/路径），部署命令改为 `npm run deploy`。该模式会关闭 `workers.dev`，普通 `npx wrangler deploy` 不读取这个变量。

## 在本机运行

Linux x86_64、Node.js ≥22.19、npm；首次构建需要联网获取固定工具链和依赖。构建脚本会准备 Rust、Wasm 和 Worker 编译工具。

```sh
npm ci
npm run build
cp -n .dev.vars.example .dev.vars
# 填入本机专用的用户名和密码，再启动：
npx wrangler dev --local --ip 127.0.0.1 --local-protocol https
```

打开终端给出的本机 HTTPS 地址；本地开发证书可能提示不受信任。数据写入本地 Wrangler 状态，不连接生产 R2。不要提交 `.dev.vars`、备份或构建产物。构建入口是 `build/index.js`；静态资源在 `target/reader-assets`，单独上传后者不是完整网站。

## Markdown 写作

文章和短记共用预览与公开渲染器。选中文字或网址后按 `Ctrl/Cmd + K` 插入链接。表格工具可设置列数、数据行数，选中的逗号分隔文字可直接用作表头。表格内容中的竖线写作 `\|`。

围栏首行填写 `rust`、`js`、`py`、`sql` 等语言标记可启用高亮。未识别的语言及超过 64 KiB 的单个代码块保留纯文本。站内链接使用以 `/` 开头的公开路径或 `#` 锚点，发布时拒绝原始 HTML 和私有 Studio 链接。

构建后运行 `node --test tests/studio-drafts.mjs`，使用本地 Wasm 和临时 R2 验证预览与发布。

## 代码放哪里

| 目录 | 职责 |
| --- | --- |
| [`ui/`](ui/README.md) | 独立设计库：暖色明暗主题、图标、按钮、导航、卡片、主辅布局 |
| `src/reader/`、`reader/shell/` | 公开页面的服务端渲染、浏览器端渐进增强 |
| `src/studio/` | Studio 的写作、图库与发布；`edge/` 对接 Worker 与私有 R2 |
| `src/chrome.rs`、`src/theme/` | 网站外壳及页面样式，把业务数据交给 UI 组件 |
| `tests/` | 只在本机临时 R2 运行的行为回归，不随网站部署 |

核心方向：**网站 → UI**。站点决定链接、身份、数据和动作；UI 不读取路由、登录状态或存储。

发布后撤回才可删除草稿；正在被引用或无法核实引用的图片不可删除。Studio「设置 → 备份与安全」可导出私有 ZIP；备份含草稿和原图，未加密，分卷需整组保存。见[离线备份与恢复](BACKUP.md)。
