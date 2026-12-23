# Imaginarium UI

可单独复制的 Rust 设计库。Corner Nook 的卡片语言，Caramel Drawer 的焦糖色明暗主题。没有博客路由、存储、账号、字体网络请求或 Cloudflare 依赖。

## 接入 Dioxus 0.7

复制整个目录到你的项目（例如 `vendor/imaginarium-ui/`），在应用的 `Cargo.toml` 添加：

```toml
[dependencies]
imaginarium-ui = { path = "vendor/imaginarium-ui", features = ["components"] }
```

在文档中挂载一次样式，根容器使用 `im-app`。以下为可渲染的最小页面：

```rust
use dioxus::prelude::*;
use imaginarium_ui::{ActionButton, PaneLayout, SupportingPane};

fn app() -> Element {
    let styles = imaginarium_ui::stylesheet();
    rsx! {
        style { dangerous_inner_html: styles }
        main { class: "im-app",
            PaneLayout {
                section { h1 { "地震事件" } ActionButton { primary: true, "查看波形" } }
                SupportingPane { label: "波形参数", "采样率 100 Hz" }
            }
        }
    }
}
```

生产环境也可在构建时写出 `stylesheet()` 的返回值，只加载一次；无需单独维护 CSS。默认跟随系统明暗；在文档根元素设置 `data-theme="light"` 或 `"dark"` 可覆盖。宿主决定是否持久化该选择，以及按钮点击、表单、路由的业务逻辑。

- **组件**：`ActionButton`（主次、等待、禁用）、`ToolbarButton`（工具组统一选用 `ToolbarSurface::Plain` 或 `Filled`）、`OutlineIcon`、`PaneLayout` / `SupportingPane`、`PhotoCard`。工具按钮由宿主传名称、图标和命令，不依赖业务容器来获得外观；`PhotoCard` 由宿主传链接、图片、标题、角标和署名插槽。
- **外观**：每个文档放一组 `ThemeToggle {}`、`ThemePanel {}`；使用 `selected` 和 `on_choice` 读取或更新选择，由应用设置文档的 `data-theme`。
- **导航**：`navigation(label, "reader-dock", &items, &actions, false, menu_id, more_label)`。每个 `NavItem` 的目标、文字、图标及当前状态由宿主填写；不同导航菜单采用各自的 `menu_id`。默认支持 2–5 个主入口。
- **不用 Dioxus**：不启用 `components` 即可直接使用 `foundation::LIGHT` / `DARK` 的 RGB、样式生成器及图形。HTML/WebView 可以复用渲染组件；SwiftUI/Compose 等原生控件只复用设计值，不会转换成原生组件。

**动效**：`stylesheet()` 已包含 `motion` 的时长、曲线和关键帧。自行组装样式时，先调用一次 `motion::foundation`，再按需使用 `popover`、`enter`、`exclusive_options`（三态）、`multi_options` 或 `arrivals`。最后一项只给真正新插入的项添加 `data-im-arrive`（取值 0 到 4），恢复缓存时移除。键盘焦点和数据状态不等待动画，减少动态效果或强制颜色时直接显示终态。

**跨应用复用**：骨架、等待环、展开、页面到达、确认与定位使用同一组语义动效（`--im-feedback-*`、`--im-view-*`）。接入方只把它们关联到自己的加载、展开与成功状态；不要把网络超时、保存逻辑或路由写进 UI 库。弹层只在浏览器支持时延续视觉退场，键盘和焦点立即生效。
