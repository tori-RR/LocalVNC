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

`./tools/build.ps1 Release` 默认链接 NASM 优化的 OpenSSL。Debug 和 Test 与 Release 使用同一套 SDK。已构建的 SDK 可以直接使用，运行客户端不需要 NASM 或 OpenSSL DLL。

首次构建需要 PowerShell 7、Rust MSVC、Windows SDK、MSVC x64 Build Tools、原生 Windows Perl（含 IPC::Cmd）、tar 和 nasm.exe。将工具加入当前进程的 PATH，或按下方命令显式指定路径。提前执行 `cargo fetch --locked` 可准备离线依赖。

### 选择构建模式

```powershell
./tools/build.ps1 Release
./tools/build.ps1 Release -NoAsm
```

第一条命令是正式构建。第二条临时回退，适用于没有 NASM 或排查兼容性问题，也可用于 Debug、Test。默认模式不会静默回退。两个模式使用相同的应用输出路径，交付前请确认最后一次成功构建的模式。若要同时保留两套 EXE，分别指定独立的 `CARGO_TARGET_DIR`。

未配置 SDK 时，项目脚本分别在 Cargo 输出目录下的 `localvnc-openssl-nasm` 和 `localvnc-openssl` 构建并复用 SDK。Visual 仅运行组件预览。

### 共享 SDK

需要跨工作树复用时，选两个不同且尚未占用的可信绝对目录作为 `$sdk` 和 `$fallback`。将 `$perlExe`、`$nasmExe` 设为相应工具的绝对路径。若 PATH 已有工具，可省略 `-Perl` 和 `-Nasm`。按需构建回退 SDK。

```powershell
./tools/build-openssl.ps1 -Destination $sdk -Perl $perlExe -Nasm $nasmExe -Offline
./tools/build-openssl.ps1 -Destination $sdk -VerifyOnly
./tools/build-openssl.ps1 -Destination $fallback -Perl $perlExe -NoAsm -Offline
./tools/build-openssl.ps1 -Destination $fallback -NoAsm -VerifyOnly
```

在各仓本机 `.cargo/config.toml` 中用单引号设置绝对路径。旧版 no-asm SDK 可直接移用到回退配置。不要把两个变量指向同一目录。

```toml
[env]
OPENSSL_DIR = '<absolute NASM SDK directory>'
LOCALVNC_OPENSSL_NOASM_DIR = '<absolute no-asm SDK directory>'
OPENSSL_NO_VENDOR = '1'
OPENSSL_STATIC = '1'
```

[构建脚本](../tools/build-openssl.ps1) 按 Cargo.lock 校验 openssl-src 包，使用 VC-WIN64A、no-shared、no-filenames 和通用安装前缀。默认构建检查 AES-NI 目标文件，`-NoAsm` 才启用 no-asm。复用前校验 SDK 模式、配置、头文件和库的 SHA-256。升级时在新目录构建并切换配置，首次可用 `NSH_RUSTC_CACHE=0` 绕开旧缓存。

发行脚本会映射 Rust 路径并检查最终 EXE 的架构、构建路径和动态库引用。直接 Cargo 命令只读取默认的 `OPENSSL_DIR`，没有脚本的回退选择和发行检查。未配置 SDK 的直接 Cargo 构建沿用 vendored 特性。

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
