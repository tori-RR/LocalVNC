# LocalVNC 参考项目与直接依赖

首次来源核验于 2026-11-15，文档整理于 2026-11-18。后续核验日期见对应条目。

以下登记客户端的实现参考、候选参考、直接依赖及外部系统组件。版本声明与锁定版本分别以依赖清单和 `desktop/nsh/Cargo.lock` 为准。

## NSH 组件库与 Storybook

- 2026-12-31 另核对 [NSH CLI 0.12.0](https://github.com/longbridge/nsh/tree/v0.12.0/crates/nsh-cli/src)（`7b4d3a743925613d6b709ed111032741c7f49383`）。可选的 [Cargo 缓存适配器](tools/nsh-rustc-cache.rs) 使用 `main.rs` 的 `NSH_RUSTC_CACHE_ACTIVE` 分派及 `rustc_cache.rs` 的 `run`，参考 `rust_app/build.rs` 的 `apply_rustc_cache`。仅本机构建时使用，编译依赖仍按下表锁定。配置、覆盖与停用见[开发说明](docs/development.md)。

2026-12-22 核验。[独立工作区](desktop/nsh/README.md) 使用自己的 [Cargo.lock](desktop/nsh/Cargo.lock)，正式客户端、组件库、会话核心和 Storybook 共用此锁文件。

- [GPUI-KIT TSX](https://github.com/tori-RR/gpui-kit-tsx)。参考 `nsh/packages/kit/src/button.tsx` 的 Button 变体和紧凑尺寸、`input.tsx` 的清除交互、`nsh/storybook/App.tsx` 的目录搜索与主题，以及 `ButtonStory.tsx` 的可调状态。对应 [Rust 控件](desktop/nsh/src/ui/controls.rs)、[面板](desktop/nsh/src/ui/panels.rs) 和 [预览目录](desktop/nsh/examples/storybook/book.rs)，无 TSX 运行时依赖。
- [Native Shell v0.10.1](https://github.com/longbridge/nsh/tree/v0.10.1) 对应 `b799cb02bf7b01ffec81b2d2df6b42fee56f9b74`。参考 `examples/tasks-rs` 的 Rust 入口、`crates/nsh-base/src/term/mod.rs` 和 `crates/nsh-base/tests/base/term.rs` 的 Terminal 绑定、原始字节输出，应用在 [正式客户端](desktop/nsh/app/src/terminal.rs) 以及 Storybook 的 `main.rs` 和 `preview.rs`。原版图标、布局和交互来自本仓历史版本 f536f7c 的 `src/index.html`、`src/assets/macintosh.svg`、`src/styles.css` 和 `src/virtual-keyboard.js`。

- 2026-12-22 核对同版本 NSH 的 `nsh-core/src/element/desktop.rs`、`nsh-base/src/title_bar.rs` 与 Windows 后端 `chrome.rs`。正式客户端使用 `TitleBarStyle::Hidden`、`window_drag` 和实时窗口按钮占位，见[窗口](desktop/nsh/app/src/main.rs)、[工具栏](desktop/nsh/src/ui/workspace.rs)和[画面顶栏](desktop/nsh/app/src/panels.rs)。

- 2026-12-22 核对 NSH 0.10.1 [鼠标捕获与取消](https://github.com/longbridge/nsh/blob/v0.10.1/crates/nsh-platform-windows/src/window.rs#L1829-L1893)、[motion 和 finish](https://github.com/longbridge/nsh/blob/v0.10.1/crates/nsh-platform-windows/src/input.rs#L2471-L2620)、[PRESS_SLOP](https://github.com/longbridge/nsh/blob/v0.10.1/crates/nsh-core/src/input.rs#L24) 及 [on_touch](https://github.com/longbridge/nsh/blob/v0.10.1/crates/nsh-core/src/element/builder.rs#L2347-L2355)。[远端输入](desktop/nsh/app/src/surface.rs) 按原始触点的 Start、Move、End 和 Cancel 保持左键状态，点击手势用于确认接管。见[回环拖拽回归](tests/pointer-drag.ps1)。

- 2026-12-22 核对 NSH 0.10.1 的 [NativeComponent::draw](https://github.com/longbridge/nsh/blob/v0.10.1/crates/nsh-platform-windows/src/native.rs)、`set_components` 和 `nsh-core/src/element/host.rs` 的 `native`。客户端通过既有 `nsh-platform-windows` 的 `windows` 重导出接入 Windows Direct2D，使用 [ID2D1Bitmap::CopyFromMemory](https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1bitmap-copyfrommemory) 做局部上传。见[画布实现](desktop/nsh/app/src/d2d.rs)。Direct2D 是 Windows 系统组件。

- 2026-12-22 核对本地 Cargo 锁定的 [NSH 0.10.1](https://github.com/longbridge/nsh/tree/v0.10.1) 中 `nsh-platform-windows/src/image.rs` 的图源切换与 `loaded` 回调、`nsh-core/src/element/builder.rs` 的 `Image::on_load` 和 `on_error`。对应 [TileGrid](desktop/nsh/app/src/surface.rs) 的双层显示与[连续刷新测试](tests/tile-refresh.ps1)。

- 2026-12-27 核验 [Native Shell v0.11.1](https://github.com/longbridge/nsh/tree/v0.11.1)（`9b9260cd8ce04e797729e424c6188f79715bce85`）。Windows 后端 `native.rs` 的 `ComponentContext::redraw`、`ComponentItem::clips_to_bounds` 对应 [Direct2D 画布](desktop/nsh/app/src/d2d.rs) 的定向重绘。`window.rs` 的 `WM_CAPTURECHANGED` 和 `input.rs` 的 `finish` 对应[画布接管](desktop/nsh/app/src/surface.rs)和[拖拽回归](tests/pointer-drag.ps1)。保留上面的首次参考版本。

- 2026-12-31 核验 [Native Shell v0.12.0](https://github.com/longbridge/nsh/tree/v0.12.0)（`7b4d3a743925613d6b709ed111032741c7f49383`）。客户端、组件库、Storybook 和 Headless 测试同步升级。Windows 原生画布、双缓冲回退及键鼠接管继续使用已有实现。核对 `nsh-platform-windows/src/input.rs` 的移动分发与 `nsh-core/src/input.rs` 的 `AuxClickTracker::move_pointer`，在[拖拽探针](tests/pointer-drag.ps1)中支持隔离桌面指针对齐。

| 直接依赖 | 声明 / 锁定 | 范围及用途 |
| --- | --- | --- |
| [nsh-core](https://github.com/longbridge/nsh/tree/v0.12.0/crates/nsh-core) | `=0.12.0` / 0.12.0 | 客户端、组件库与示例运行，元素、信号和布局 |
| [nsh-base](https://github.com/longbridge/nsh/tree/v0.12.0/crates/nsh-base) | `=0.12.0` / 0.12.0 | 控件行为、输入和弹窗，`term` 提供终端 |
| [localvnc-ui](desktop/nsh/Cargo.toml) | path `../..` / 0.1.0 | Storybook 与正式客户端（path `..`）直接使用组件库 |
| [nsh-platform-windows](https://github.com/longbridge/nsh/tree/v0.12.0/crates/nsh-platform-windows) | `=0.12.0` / 0.12.0 | Windows 客户端与示例宿主，`svg` 与 `term` |
| [nsh-engine](https://github.com/longbridge/nsh/tree/v0.12.0/crates/nsh-engine)、[nsh-testing](https://github.com/longbridge/nsh/tree/v0.12.0/crates/nsh-testing) | 均为 `=0.12.0` / 0.12.0 | 仅测试，Headless 工作流 |

NSH crate 均禁用默认特性。无新增 build-dependencies。Windows 截图脚本单独使用 NSH CLI 0.12.0 的 `nsh/test`。

## 参考源码快照

未另注日期的源码快照核验于 2026-11-15。应用依赖版本以锁文件为准。

| 项目 | ref / commit SHA |
| --- | --- |
| TigerVNC | `master` / `d07907c8a1541350fe9a3e564f3d78f006e9825c`，稳定版 [v1.16.2](https://github.com/TigerVNC/tigervnc/releases/tag/v1.16.2) / `b555312d70d7ff017f866649a7e7167af4eb8fca`（2026-11-20 核验） |
| Tauri | `dev` / `2e23492ab9bcec06bab041e0e47447aaa0da298c` |
| noVNC | `v1.6.0` / `a8dfd6a3ea3c74244f5ebdaa5a7f1023007a7820` |
| xterm.js | `6.0.0` / `f447274f430fd22513f6adbf9862d19524471c04` |
| OpenSSL | `openssl-3.6.3` / `aae016bfd52fcad2bc9657c2c782cfdf73b1ed5f` |
| WezTerm / portable-pty | `main` / `e1eae81a56be8b5487dc77a29616afa568fb57b7` |
| Windows OpenSSH | `latestw_all` / `0172cc6adb99d8b4324b8f0391b5b1fd6f39b2c6` |

## 实现与接口参考

### 原生 RFB 核心

2026-12-22 核验。下列两个上游用于协议行为和架构参考，均未链接进客户端。原生实现位于 [localvnc-rfb](desktop/nsh/rfb/src/lib.rs)。

- [madeye/rv](https://github.com/madeye/rv) · main `2f620fb28316f5cb8894d2e9c33c4505a97c059f`。参考 [ard.rs](https://github.com/madeye/rv/blob/2f620fb28316f5cb8894d2e9c33c4505a97c059f/crates/rv-session/src/ard.rs) 的定长字段与凭据边界、[compositor.rs](https://github.com/madeye/rv/blob/2f620fb28316f5cb8894d2e9c33c4505a97c059f/crates/rv-session/src/compositor.rs) 的矩形合成与会话帧合并思路。对应 [auth.rs](desktop/nsh/rfb/src/auth.rs)、[decode.rs](desktop/nsh/rfb/src/decode.rs) 和 [session.rs](desktop/nsh/app/src/session.rs)。
- [HsuJv/vnc-rs](https://github.com/HsuJv/vnc-rs) · main `74c388745b9ca22099277480c3c6f34522b2f1d4`。核对 [client/auth.rs](https://github.com/HsuJv/vnc-rs/blob/74c388745b9ca22099277480c3c6f34522b2f1d4/src/client/auth.rs) 的挑战读取与认证结果处理、[ARD 验证场景](https://github.com/HsuJv/vnc-rs/blob/74c388745b9ca22099277480c3c6f34522b2f1d4/ARD-VERIFICATION.md)。对应本地 login 与合成认证测试。
- [RFC 6143](https://www.rfc-editor.org/rfc/rfc6143.html) 和 [RFB 扩展](https://github.com/rfbproto/rfbproto/blob/master/rfbproto.rst) 用于核对连接初始化、矩形编码、QEMU 扫描码与 [Extended Clipboard](desktop/nsh/rfb/src/clipboard.rs)。历史快照表中的 noVNC、Tauri 与 xterm.js 已退出构建。

### 桌面刷新算法

2026-12-22 对照上表的两个版本。仅参考更新策略，保持自研 Rust RFB 核心。

- noVNC v1.6.0 [Display._damage / flip](https://github.com/novnc/noVNC/blob/v1.6.0/core/display.js#L236-L296) 和 [RFB._framebufferUpdate](https://github.com/novnc/noVNC/blob/v1.6.0/core/rfb.js#L2621-L2668) 的批次边界。对应本地 [RFB 快照与局部上传](desktop/nsh/rfb/src/lib.rs) 和 [Direct2D 绘制](desktop/nsh/app/src/d2d.rs)。
- TigerVNC v1.16.2 [PlatformPixelBuffer::commitBufferRW / getDamage](https://github.com/TigerVNC/tigervnc/blob/v1.16.2/vncviewer/PlatformPixelBuffer.cxx#L94-L109) 和 [DesktopWindow::draw](https://github.com/TigerVNC/tigervnc/blob/v1.16.2/vncviewer/DesktopWindow.cxx#L482-L619) 的持久化像素缓冲和损伤区域合并。对应 [Screen::mark / snapshot](desktop/nsh/rfb/src/decode.rs) 和 NSH 画布。窗口合成由 NSH 执行。

### TigerVNC

- 上游：[TigerVNC/tigervnc](https://github.com/TigerVNC/tigervnc)。
- 地址格式：参考其 `host:display` / `host::port` 使用方式，单冒号后小于 100 的数字按显示编号换算，双冒号表示端口。本地实现：[desktop/nsh/core/src/address.rs](desktop/nsh/core/src/address.rs)；原有说明：[README.md](README.md)。
- 认证协商：参考 [`CConnection::processSecurityTypesMsg`](https://github.com/TigerVNC/tigervnc/blob/master/common/rfb/CConnection.cxx)，先选择服务器提供且客户端支持的认证类型，再请求所需凭据。本地实现：[desktop/nsh/rfb/src/auth.rs](desktop/nsh/rfb/src/auth.rs) 的 `choose_security` / `negotiate`；LocalVNC 另外保留自己的优先 TLS / 必须 TLS 策略。
- 认证及输入框：参考 [`CSecurityVncAuth`](https://github.com/TigerVNC/tigervnc/blob/master/common/rfb/CSecurityVncAuth.cxx)、[`CSecurityDH`](https://github.com/TigerVNC/tigervnc/blob/master/common/rfb/CSecurityDH.cxx) 和 [`AuthDialog(needsUser, needsPassword)`](https://github.com/TigerVNC/tigervnc/blob/master/vncviewer/AuthDialog.cxx)，按认证要求显示用户名或密码；DH 参数长度边界也用于后端校验。本地实现：[凭据表单](desktop/nsh/app/src/dialogs.rs)、[desktop/nsh/rfb/src/auth.rs](desktop/nsh/rfb/src/auth.rs)。
- 集成方式：参考协议与交互流程，客户端使用自研 Rust RFB 核心；TigerVNC Viewer 不嵌入应用。
- 2026-11-20 核对了 X0 桌面的剪贴板转发、默认选区和大小限制，用于[远程剪贴板使用说明](docs/usage.md#远程剪贴板)。[1.15.0 发布说明](https://github.com/TigerVNC/tigervnc/releases/tag/v1.15.0)、[XSelection.cxx](https://github.com/TigerVNC/tigervnc/blob/ecbab04621580b9c38a54275a925dce47d017801/unix/x0vncserver/XSelection.cxx)、[x0vncserver 手册](https://github.com/TigerVNC/tigervnc/blob/ecbab04621580b9c38a54275a925dce47d017801/unix/x0vncserver/x0vncserver.man)。
- 同日在隔离的 X11 桌面复核了稳定版 1.16.2 对已有选区和新复制文字的处理。[XDesktop](https://github.com/TigerVNC/tigervnc/blob/v1.16.2/unix/x0vncserver/XDesktop.cxx) 在桌面启用时处理选区所有者变化，[SConnection](https://github.com/TigerVNC/tigervnc/blob/v1.16.2/common/rfb/SConnection.cxx) 根据已知选区回复 Peek。LocalVNC 据此在剪贴板中区分无可用文字和读取尚未得到回复。

## 候选参考

### RustDesk

- 上游 [rustdesk/rustdesk](https://github.com/rustdesk/rustdesk)。2026-11-20 核验，`master` / `c50ae975128e3061ee5c209f4eb8fb4a2605380f`。
- 可查阅[画面采集](https://github.com/rustdesk/rustdesk/tree/c50ae975128e3061ee5c209f4eb8fb4a2605380f/libs/scrap)、[视频服务](https://github.com/rustdesk/rustdesk/blob/c50ae975128e3061ee5c209f4eb8fb4a2605380f/src/server/video_service.rs)及[输入转发](https://github.com/rustdesk/rustdesk/blob/c50ae975128e3061ee5c209f4eb8fb4a2605380f/src/server/input_service.rs)。

## 直接依赖

2026-12-22 核验。[桌面应用](desktop/nsh/app/Cargo.toml) 依赖上表的 NSH、localvnc-ui、[localvnc-core](desktop/nsh/core/Cargo.toml) 和 [localvnc-rfb](desktop/nsh/rfb/Cargo.toml)（两个本地 crate 均为 0.1.0），以及下表同版本的 tokio、serde 和 serde_json。core 也依赖 localvnc-rfb 共享错误和认证类型。Windows SDK 的 rc.exe 经 [build.rs](desktop/nsh/app/build.rs) 编译图标与 manifest。

### RFB 画面与认证

协议库使用下表的 serde、tokio、openssl、tokio-openssl 和测试用 openssl-sys。OpenSSL 也用于 VNCAuth 和 ARD。附加运行依赖如下。

| crate | 声明 / 锁定 | 用途 |
| --- | --- | --- |
| [flate2](https://github.com/rust-lang/flate2-rs) | 1 / 1.1.11，关闭默认特性，启用 zlib-rs | Tight 四路流、ZRLE、Zlib 和扩展剪贴板 |
| [image](https://github.com/image-rs/image) | 0.25 / 0.25.10，仅 jpeg、png | 解码 Tight 图像并限制尺寸及分配 |
| [zeroize](https://github.com/RustCrypto/utils) | 1 / 1.9.2 | 认证临时缓冲区清理 |

### Rust 会话核心

| crate | 声明 / 锁定 | 类型 | 上游 | 具体用途与本地位置 |
| --- | --- | --- | --- | --- |
| `dirs` | `6` / 6.0.0 | 运行 | [dirs-dev/dirs-rs](https://github.com/dirs-dev/dirs-rs) | 定位 Documents 配置及 PVE CA 目录。见 [lib.rs](desktop/nsh/core/src/lib.rs)、[pve_trust.rs](desktop/nsh/core/src/pve_trust.rs)。旧元数据链接 `soc/dirs-rs` 已跳转至此；核验时上游已归档。 |
| `futures-util` | `0.3` / 0.3.34 | 运行 | [rust-lang/futures-rs](https://github.com/rust-lang/futures-rs) | 异步 WebSocket Sink / Stream 操作。见 [transport.rs](desktop/nsh/core/src/transport.rs)、[auth.rs](desktop/nsh/rfb/src/auth.rs)。 |
| `native-tls` | `0.2` / 0.2.18 | 运行 | [rust-native-tls/rust-native-tls](https://github.com/rust-native-tls/rust-native-tls) | PVE WSS 的 TLS 连接与证书信任。见 [transport.rs](desktop/nsh/core/src/transport.rs)。 |
| `openssl` | `0.10`，`vendored` / 0.10.81 | 运行 | [rust-openssl/rust-openssl](https://github.com/rust-openssl/rust-openssl) | TLSVnc 专用匿名 TLS context、握手与记录处理。见 [tlsanon.rs](desktop/nsh/rfb/src/tlsanon.rs)。 |
| `tokio-openssl` | `0.6` / 0.6.5 | 运行 | [tokio-rs/tokio-openssl](https://github.com/tokio-rs/tokio-openssl) | 将 OpenSSL TLS 流接入 Tokio 异步 TCP。见 [tlsanon.rs](desktop/nsh/rfb/src/tlsanon.rs)。 |
| `socket2` | `0.6`，`all` / 0.6.7 | 运行 | [rust-lang/socket2](https://github.com/rust-lang/socket2) | 设置直连 VNC TCP keepalive 参数。见 [transport.rs](desktop/nsh/core/src/transport.rs)。 |
| `portable-pty` | `0.9` / 0.9.0 | 运行 | [wezterm/wezterm](https://github.com/wezterm/wezterm) | 创建 PTY／Windows ConPTY，启动和管理 OpenSSH 子进程并调整终端尺寸。见 [ssh.rs](desktop/nsh/core/src/ssh.rs)。 |
| `reqwest` | `0.12`，`native-tls` / `json` / 0.12.28 | 运行 | [seanmonstar/reqwest](https://github.com/seanmonstar/reqwest) | PVE HTTPS 登录、申请 VNC 票据及 API 响应处理。见 [pve.rs](desktop/nsh/core/src/pve.rs)。 |
| `serde` | `1`，`derive` / 1.0.230 | 运行 | [serde-rs/serde](https://github.com/serde-rs/serde) | 配置及网络数据结构的序列化／反序列化。见 [lib.rs](desktop/nsh/core/src/lib.rs)、[pve.rs](desktop/nsh/core/src/pve.rs)、[ssh.rs](desktop/nsh/core/src/ssh.rs)。 |
| `serde_json` | `1` / 1.0.157 | 运行 | [serde-rs/json](https://github.com/serde-rs/json) | JSON 配置与 PVE API 数据处理。见 [config.rs](desktop/nsh/core/src/config.rs)、[pve.rs](desktop/nsh/core/src/pve.rs)。 |
| `tokio` | `1` / 1.54.2 | 运行 | [tokio-rs/tokio](https://github.com/tokio-rs/tokio) | 异步 TCP、IO、任务、队列、取消与超时。见 [transport.rs](desktop/nsh/core/src/transport.rs)、[ssh.rs](desktop/nsh/core/src/ssh.rs)、[auth.rs](desktop/nsh/rfb/src/auth.rs)。 |
| `tokio-tungstenite` | `0.26`，`native-tls` / 0.26.2 | 运行 | [snapview/tokio-tungstenite](https://github.com/snapview/tokio-tungstenite) | PVE 远端 WSS 与有序字节流适配。见 [transport.rs](desktop/nsh/core/src/transport.rs)、[auth.rs](desktop/nsh/rfb/src/auth.rs)。 |
| `urlencoding` | `2` / 2.1.3 | 运行 | [kornelski/rust_urlencoding](https://github.com/kornelski/rust_urlencoding) | 编码 PVE VNC WebSocket URL 中的票据。见 [pve.rs](desktop/nsh/core/src/pve.rs)。 |
| `rand_core` | `0.6`，`getrandom` / 0.6.4 | 运行 | [rust-random/rand](https://github.com/rust-random/rand) | 从系统随机源生成会话及临时标识。见 [error.rs](desktop/nsh/core/src/error.rs)。 |
| `sha2` | `0.10` / 0.10.9 | 运行 | [RustCrypto/hashes](https://github.com/RustCrypto/hashes) | 对规范化 PVE HTTPS origin 做 SHA-256，定位端点 CA 文件。见 [pve_trust.rs](desktop/nsh/core/src/pve_trust.rs)。 |
| `windows` | `0.62` / 0.62.2 | 运行 | [microsoft/windows-rs](https://github.com/microsoft/windows-rs) | Windows 凭据管理器、配置文件替换及系统 API。见 [secrets.rs](desktop/nsh/core/src/secrets.rs)、[config.rs](desktop/nsh/core/src/config.rs)、[ssh.rs](desktop/nsh/core/src/ssh.rs)。 |
| `openssl-sys` | `0.9` / 0.9.117 | 测试 | [rust-openssl/rust-openssl](https://github.com/rust-openssl/rust-openssl) | 构造准确的 OpenSSL 引擎错误码，验证可恢复传输错误和终止性 TLS 错误的分类。见 [tlsanon.rs](desktop/nsh/rfb/src/tlsanon.rs)。 |

原生 TLS 引擎的上游为 [openssl/openssl](https://github.com/openssl/openssl)。它由 `openssl` 的 `vendored` feature 经间接依赖 `openssl-src` 编译并静态链接；原生引擎与上表的 Rust 绑定分别标注。仓库附带的许可文本见 [licenses/OpenSSL.txt](licenses/OpenSSL.txt)。

## 外部系统组件

| 项目 | 上游 | 调用方式与本地位置 |
| --- | --- | --- |
| Windows OpenSSH | [源码：PowerShell/openssh-portable](https://github.com/PowerShell/openssh-portable)；[发布与 Wiki：PowerShell/Win32-OpenSSH](https://github.com/PowerShell/Win32-OpenSSH) | 调用系统安装的 `OpenSSH/ssh.exe`；认证、主机指纹、密钥和 SSH 配置交由该客户端处理。见 [ssh.rs](desktop/nsh/core/src/ssh.rs)。上游 Win32-OpenSSH README 指向 openssh-portable 作为实际开发源码。 |
