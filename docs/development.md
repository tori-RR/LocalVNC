# 开发与验证

正式入口为 [desktop/nsh/app](../desktop/nsh/app/src/main.rs)。主窗口使用 NSH Rust，表单、状态和终端共用 [localvnc-ui](../desktop/nsh/src/ui/)。[localvnc-core](../desktop/nsh/core/src/) 处理 PVE、直连、凭据、文件和 OpenSSH。[localvnc-rfb](../desktop/nsh/rfb/src/) 是独立协议库。桌面构建和运行仅使用原生工具链。

## 构建

需要 Windows、MSVC Build Tools、Windows SDK 和 Rust。默认使用 vendored OpenSSL，需原生 Windows Perl。也可在单次构建进程中设置 OPENSSL_NO_VENDOR=1、OPENSSL_STATIC=1 和 OPENSSL_DIR，指向匹配目标架构、含 include 与 lib 的静态 OpenSSL。不要用动态库构建单文件交付版。

```powershell
Push-Location desktop/nsh
cargo run --locked -p localvnc
cargo run --locked -p localvnc-storybook
cargo build --locked --release -p localvnc
Pop-Location
```

以上启动命令分别用于正式应用和[独立 Storybook](../desktop/nsh/README.md)，按需运行。发行产物位于 Cargo 输出目录下的 `release/LocalVNC.exe`。从仓根执行 `./tests/client-path.ps1` 可取得绝对路径，调试版加 `-Profile debug`。Windows SDK 的 rc.exe 编译图标和应用清单，可用 RC 指定路径。

[构建脚本](../desktop/nsh/app/build.rs) 仅编译图标与应用清单。应用启用 NSH Windows 的 svg 和 term 特性。可用 `cargo tree --locked -p localvnc -e features` 检查依赖。

### 可选的本机共享缓存

客户端和 Storybook 属于同一个 Cargo 工作区。在仓根本机文件 `.cargo/config.toml` 的现有 `[build]` 中指定项目独立的绝对 `target-dir`。显式 `CARGO_TARGET_DIR` 可以覆盖默认目录，回归脚本也要用相同的环境。旧目录不会自动迁移或清空。

直接使用 Cargo 时，可将 [缓存适配器](../tools/nsh-rustc-cache.rs) 编译到项目专用工具目录。编译前在当前进程设置 `LOCALVNC_NSH_EXE` 为 NSH 0.12.0 的真实 EXE 路径，`LOCALVNC_NSH_CACHE` 为已有且只允许可信用户写入的共享目录。在仓根执行 `rustc --edition 2024 tools/nsh-rustc-cache.rs -o <适配器绝对路径>`，将该路径设为同一 `[build]` 下的 `rustc-wrapper`。保留适配器和配置，清理工具目录前先撤掉配置。无需更改全局 Cargo 环境。

适配器只为依赖编译调用 NSH 内部的 rustc 缓存入口，路径在编译时确定。主包及工作区链接包装器直接放行。用 `NSH_RUSTC_CACHE_LOG` 指定日志文件，改用空 target 核对 HIT 和产物哈希。`NSH_RUSTC_CACHE=0` 临时停用，显式 `RUSTC_WRAPPER` 可替代本机适配器。此入口不执行 NSH CLI 构建后的容量清理。更新 CLI 时需重新核对内部接口。项目的 NSH crate 版本由 Cargo.lock 决定。

## 远程画面

- [会话](../desktop/nsh/app/src/session.rs) 按 ID 绑定取消信号、凭据和输入队列。直连使用 TCP，PVE 以受信任的 HTTPS 申请票据，再将远端 WSS 二进制消息转换为有序字节流，生产连接不监听本机端口。
- [协议核心](../desktop/nsh/rfb/src/lib.rs) 统一处理 RFB 3.3、3.7、3.8 和 Apple 版本，使用真实 ServerInit 确认连接。解码和输入独立推进，不能因按键中断读到一半的矩形。默认像素格式为小端 RGBX。
- [解码器](../desktop/nsh/rfb/src/decode.rs) 支持 Raw、CopyRect、RRE、Hextile、Zlib、Tight（含 JPEG 与 PNG）、ZRLE、Cursor 和动态尺寸。每屏上限 16,777,216 像素。按协议顺序应用所有增量，更新变化的 512 像素分块。每个会话至多等待展示一个完整快照，未变分块共享内存。[原生画面](../desktop/nsh/app/src/surface.rs) 负责缩放、滚动、光标及键鼠。两个渲染器共用这层逻辑。
- 默认的 [Direct2D 画布](../desktop/nsh/app/src/d2d.rs) 在 NSH `NativeComponent` 内复用一张 RGBA 位图。原生组件属性只传画布 ID。断连清空，尺寸变更时换用新 ID。同尺寸更新只替换完整快照，通过 `ComponentContext::redraw()` 请求本视图重绘。绘制时检查 ID 并读取最新快照，延迟到达的旧回退事件不能切换新画布。连续更新时 `Frame::uploads` 给出每块内合并后的变化范围和原始行距，`CopyFromMemory` 写入后统一 `DrawBitmap`。合并过更新时，对照上次成功上传的快照，整块补传所有已变化的图块。CPU 快照仍按块生成。
- 首帧、尺寸变化或设备切换时全量上传。局部写入失败时废弃该位图，从最新快照重建一次。位图无法创建、尺寸超限或重建失败时切换到双缓冲，下一次连接重新尝试 Direct2D。启动参数 `--renderer=tiles` 在当前进程内强制使用双缓冲。
- 回退路径使用 NSH Image。NSH Windows 在图源变化时先清空旧图，再加载新的 RGBA。画面控件保留已显示的图层，把本批变化的图块装入透明的备用层，等加载结束后在同一批更新中切换。加载失败的块保留旧图。等待期间仅保留最新完整快照，避免连续换源让慢图块一直无法显示。
- [认证](../desktop/nsh/rfb/src/auth.rs) 使用 OpenSSL。只在服务端发出相应挑战后请求直连凭据。TLSVnc 策略与 PVE 的端点信任相互独立。剪贴板仅缓存文本，明确点击后才写入系统剪贴板。

## 回归与实际启动

```powershell
Push-Location desktop/nsh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
$test = Start-Process -FilePath (& ../../tests/client-path.ps1) -WindowStyle Hidden -ArgumentList '--self-test','--probe-ssh' -Wait -PassThru
if ($test.ExitCode -ne 0) { throw "LocalVNC probe failed ($($test.ExitCode))" }
Pop-Location
```

Windows 连续刷新回归在仓库根目录运行 `./tests/tile-refresh.ps1`。脚本以 `--self-test --probe-tiles --probe-sequence` 启动回环会话。1024 × 1024 的合成桌面右侧保持蓝色，左侧两块使用同一帧序号生成颜色，红绿通道之和为 255，蓝通道固定为 153。周期为 128 帧，避免隔帧绘制时双色探针只采到同一颜色。`published` 统计 UI 收到的快照，`uniqueD2dDraws` 统计绘制命令使用的不同快照，不计同帧重绘。连续对自检窗口取色，检查异常颜色、上下块不同步以及画面冻结。样本数受抓图耗时影响，不能据此计算显示帧率。加 `-Profile debug` 可验证调试版。默认验证 Direct2D，若发生意外回退，自检会失败。用 `-Renderer tiles` 检查手动指定的双缓冲，用 `-Renderer fallback` 在一次成功绘制后模拟画布失败，验证同一连接能继续刷新。追加 `-Subrect` 可验证远程尺寸变化、非零偏移局部写入、同批 CopyRect 以及未修改的中间区域。

Windows 拖拽回归在仓库根目录执行 `./tests/pointer-drag.ps1`。用 `-Renderer tiles` 和 `-Renderer fallback` 分别验证双缓冲与模拟回退。`-Renderer switch` 在对端收到左键按下后注入绘制故障，要求按键仍按住时完成回退。脚本给独立自检窗口发送鼠标消息，最小化并还原该窗口，检查合成 RFB 服务端收到的按钮掩码、坐标、拖拽中的 Ctrl+F12 组合键和松键时序。窗口会短暂改变焦点。优先在独立交互桌面执行。仅在专用测试桌面加 `-AlignCursor`，它会把该桌面的指针移到合成点击位置，避免系统插入的移动事件取消辅助点击或首击接管。默认不移动指针。若 Win32 在脚本松开前丢失捕获，保留失败记录并隔离复测。真实取消必须向对端释放，不能忽略。覆盖 Ctrl 加左键拖动、长按后拖出再返回、越界松键、丢失捕获、静止长按、快速拖动、最小化与重新接管。

Windows 标题栏回归可在仓库根目录执行 `./tests/titlebar.ps1`。它会在发行版自检窗口内核对拖动、缩放与按钮命中区域，双击最大化再还原，并检查自检退出码。用 `-Profile debug` 可改测调试构建。

自检在交互桌面打开独立窗口，只使用合成配置和 127.0.0.1。确认三栏、输入暂停提示、初次画面和[自动重连](vnc-session-recovery.md)。自检检查两次认证后的像素，窗口提前关闭、超时或画面失败都会返回非零值。可选的 `--probe-ssh` 在 ConPTY 内执行系统 `ssh.exe -V`，确认 NSH Terminal 解析到版本文字，无需登录。退出码 21 表示画面初始化失败，22 表示超时，23 和 24 表示 RFB 或安全协商失败，26 表示终端探针失败。

默认测试跳过需访问真实凭据的用例。不要使用真实用户配置、凭据、远端或既有会话作为测试夹具。受限环境下将 TEMP 和 TMP 指向已登记的隔离测试目录。可给标题栏脚本传入 `-Evidence` 和新的绝对 PNG 路径，核对自检窗口中心 RGB 51、102、153。`-ProbeInput` 向自检窗口发送两次点击，合成对端只应收到一次，退出码 27 表示次数不符。

交付前核对发行 EXE 的窗口和自检结果。替换时保留上一版，在同一目录原子替换，比对 SHA-256 并启动最终文件。回滚时关闭新客户端，恢复上一版 EXE。不要随程序回滚覆盖用户配置。
