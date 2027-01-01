# 构建 LocalVNC

从仓根运行 [PowerShell 入口](../tools/build.ps1)，也可以直接使用 Cargo。先按[开发说明](../docs/development.md)准备 Windows SDK、Rust 和 OpenSSL。

| 任务 | PowerShell | Cargo 或 NSH |
|---|---|---|
| 客户端与组件预览 | `./tools/build.ps1` | `cargo build --locked --workspace` |
| 工作区测试 | `./tools/build.ps1 Test` | `cargo test --locked --workspace --all-targets -- --test-threads=1` |
| 发行客户端 | `./tools/build.ps1 Release` | `cargo build --locked --release -p localvnc` |
| Windows 视觉测试 | `./tools/build.ps1 Visual` | 在 `apps/storybook` 执行 `nsh test Visual.test.tsx --target windows --headless` |

依赖就绪后可加 `-Offline`。工作区清单与锁文件位于仓根。客户端和 Storybook 在 `apps/`，会话、RFB 与 UI 库在 `crates/`，共享静态资源在 `resources/`。窗口图标和清单随 Windows 宿主保留。

## 输出与缓存

在仓库根目录查看当前路径和已加载的工作区成员。

```powershell
$workspace = cargo metadata --offline --locked --format-version 1 --no-deps | ConvertFrom-Json
$workspace.target_directory
$workspace.packages.name
```

`build/` 只保存构建说明和[编译缓存适配器源码](nsh-rustc-cache.rs)。默认产物位于 `target/`，用 `./tests/client-path.ps1 -Profile debug` 或 `./tests/client-path.ps1` 定位实际 EXE。Visual 入口将独立测试宿主构建目录放在 Cargo 输出目录的 `visual/` 下。NSH 会在示例旁的 `.nsh/` 写生成文件与截图。

为每个工作树指定独立的 `target-dir`。如果只想临时覆盖目标目录，可为当前进程设置 `CARGO_TARGET_DIR`。本机配置放在仓根 `.cargo/config.toml`，不要提交机器路径。

需要跨工作树共享依赖时，按[缓存配置](../docs/development.md#可选的本机共享缓存)编译适配器。相同工具链、特性和编译参数可复用依赖，各自完成应用链接。Visual 入口识别本地 `[build]` 下单引号绝对路径形式的 `rustc-wrapper = '…/nsh-rustc-cache.exe'`。显式 `RUSTC_WRAPPER` 优先。使用 `NSH_RUSTC_CACHE_LOG` 记录命中，`NSH_RUSTC_CACHE=0` 可停用适配器缓存。
