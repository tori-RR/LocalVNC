# 构建 LocalVNC

从仓根运行 [PowerShell 入口](../tools/build.ps1)，也可以直接使用 Cargo。先按[开发说明](../docs/development.md)准备 Windows SDK、Rust 和 OpenSSL。

| 任务 | PowerShell | Cargo 或 NSH |
|---|---|---|
| 客户端与组件预览 | `./tools/build.ps1` | `cargo build --locked --workspace` |
| 工作区测试 | `./tools/build.ps1 Test` | `cargo test --locked --workspace --all-targets -- --test-threads=1` |
| 发行客户端 | `./tools/build.ps1 Release` | 请使用左侧脚本完成发行检查 |
| Windows 视觉测试 | `./tools/build.ps1 Visual` | 在 `apps/storybook` 执行 `nsh test Visual.test.tsx --target windows --headless` |

依赖就绪后可加 `-Offline`。工作区清单与锁文件位于仓根。客户端和 Storybook 在 `apps/`，会话、RFB 与 UI 库在 `crates/`，共享静态资源在 `resources/`。窗口图标和清单随 Windows 宿主保留。

## Windows x64 静态 OpenSSL

使用 PowerShell 7、Rust MSVC、Windows SDK 和 MSVC x64 Build Tools。首次构建还需原生 Windows Perl（含 IPC::Cmd）和 tar。提前执行 `cargo fetch --locked` 可准备离线依赖。无需全局安装 OpenSSL。

没有指定 SDK 时，Debug、Test 和 Release 会在 Cargo 输出目录的 `localvnc-openssl` 下首次构建并复用 SDK。Visual 只运行组件预览。需要在多个工作树间共享时，先选一个可信、尚不存在的绝对目录，执行一次以下命令。

```powershell
./tools/build-openssl.ps1 -Destination $sdk -Perl $perlExe -Offline
./tools/build-openssl.ps1 -Destination $sdk -VerifyOnly
```

`$sdk` 为新 SDK 目录，`$perlExe` 为原生 perl.exe 路径，在 PATH 中可省略 `-Perl`。将同一目录填入各仓本机 `.cargo/config.toml` 的以下配置，用单引号并将占位符替换为绝对路径。避免在进程中另设库路径和平台专用覆盖值。

```toml
[env]
OPENSSL_DIR = '<absolute SDK directory>'
OPENSSL_NO_VENDOR = '1'
OPENSSL_STATIC = '1'
```

[构建脚本](../tools/build-openssl.ps1) 按 Cargo.lock 校验 openssl-src 源包，使用 VC-WIN64A、no-shared、no-asm、no-filenames 和通用安装前缀执行 nmake build_libs。脚本核对 SDK 清单、配置和两个静态库的 SHA-256。源码或参数变更时在新目录构建，验证后切换配置，保留旧目录供回退。首次切换 SDK 可在当前进程设置 `NSH_RUSTC_CACHE=0`，完成后恢复。

发行请用 `./tools/build.ps1 Release`，它会映射 Rust 路径并检查最终 EXE 的架构、构建路径和动态库引用。直接 Cargo 命令在配置上述环境后可链接同一 SDK，但不会执行这些发行检查。没有本机配置的直接 Cargo 构建沿用 vendored 特性。

## 本机安装

成功验证 Release 后，可运行 `./tools/install.ps1 -Directory $installDir -EvidenceDirectory $newEvidenceDir`。指定安装目录和全新的验收目录。脚本使用合成窗口测试构建产物，在目标目录暂存并替换 `LocalVNC.exe`，将上一版保存至同目录下的 `.bak/`，再从正式位置复测并记录哈希。同一版本重复安装不会产生重复备份。请先关闭运行中的客户端。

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
