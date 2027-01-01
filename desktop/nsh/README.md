# LocalVNC NSH 工作区

Windows 上的 NSH Rust 组件库，配有独立的原生 Storybook。默认展示三栏工作区。左侧目录可以筛选组件，右上角可以重置示例和切换深浅主题。收起目录可检查实际工作区宽度。

正式客户端在 [app](app/src/main.rs)，共享会话服务在 [core](core/src/lib.rs)。先按[开发说明](../../docs/development.md)安装依赖，再在本目录运行以下命令。

```powershell
cargo run --locked -p localvnc
cargo run --locked -p localvnc-storybook
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

## 组件与示例

| 位置 | 内容 |
| --- | --- |
| [设计约定](DESIGN.md) 和 [主题](src/ui/theme.rs) | 色彩、圆角、交互动效和密度 |
| [图标](src/ui/icons.rs) | 复用客户端 SVG 与 Macintosh 标识，编译时需要保留仓库的 src 目录 |
| [基础控件](src/ui/controls.rs) | 操作按钮、图标按钮、输入、复选、分段选择 |
| [面板](src/ui/panels.rs) | 标题与页脚、搜索、服务器行、状态、空画面和模态框 |
| [工作区](src/ui/workspace.rs) 和 [虚拟键盘](src/ui/keyboard.rs) | 响应式三栏、SSH 连接表单、原生 Terminal 和按键布局 |
| [预览目录](examples/storybook/book.rs) | 切换工作区状态、控件示例和主题 |
| [模拟会话](examples/storybook/preview.rs) 和 [弹窗](examples/storybook/dialogs.rs) | 样例数据、事件响应、对话框组合 |
| [交互测试](examples/storybook/tests/flows.rs) | 通过 NSH Headless 操作真实组件树 |

客户端接入时只引用 `localvnc-ui`。在 NSH 组件作用域中创建信号，由调用方提供事件处理。

```rust
use localvnc_ui::ui::{Ui, Variant};
use nsh_core::prelude::*;

fn connect(on_connect: impl Fn() + 'static) -> impl IntoElement {
    Ui::Dark.action(Variant::Primary, "连接", on_connect)
}
```

## 预览范围

- 工作区的“连接”会打开模拟认证。进入模拟画面后可接管、暂停、打开剪贴板或展开虚拟键盘。重连和错误为固定状态。
- “连接 SSH”显示只读的本地终端样本。没有 PTY、网络、凭据、客户端配置或系统剪贴板读写。表单只演示本次预览中的名称、地址、类型和控件状态，请勿输入真实密码。
- 切换示例、切换主题或重置会重建演示数据。保留系统标题栏，展开远程桌面只影响预览区域。
- Windows NSH CLI 0.12.0 可在 `examples/storybook` 运行 `nsh test Visual.test.tsx --target windows --headless`，检查原生绘制。截图保存在示例的 `.nsh/visual-*.png`，首次执行需构建测试宿主。
