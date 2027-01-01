use localvnc_storybook::Storybook;
use nsh_engine::{EngineConfig, Points, Root, Size};
use nsh_testing::Headless;

fn open() -> Result<Headless, String> {
    let mut a = Headless::start(EngineConfig {
        viewport: Size::new(Points(1380.), Points(820.)),
        ..EngineConfig::new(Root::of::<Storybook>())
    })
    .unwrap();
    a.wait_for("随时可以连接")?;
    Ok(a)
}

#[test]
fn mode_filter_and_reset() -> Result<(), String> {
    let mut a = open()?;
    a.press("VNC 直连")?;
    a.wait_for("Ubuntu Desktop")?;
    a.type_text("label:筛选服务器", "mini")?;
    a.wait_for("1 / 2")?;
    a.press("PVE 控制台")?;
    a.wait_for("开发环境")?;
    a.press("VNC 直连")?;
    a.wait_for("Ubuntu Desktop")?;
    a.type_text("label:筛选服务器", "mini")?;
    a.wait_for("1 / 2")?;
    a.press("label:清除筛选")?;
    a.press("Mac mini")?;
    a.press("label:重置示例")?;
    a.wait_for("开发环境")
}

#[test]
fn empty_editor_validation_and_delete() -> Result<(), String> {
    let mut a = open()?;
    a.press("首次使用")?;
    a.wait_for("从一台服务器开始")?;
    a.press("text:添加服务器")?;
    a.wait_for("保存服务器")?;
    a.press("保存服务器")?;
    a.wait_for("请填写显示名称和地址。")?;
    a.type_text("label:显示名称", "Test node")?;
    a.type_text("label:PVE 地址", "pve.example.test")?;
    a.press("保存服务器")?;
    a.wait_for("Test node")?;
    a.press("编辑服务器")?;
    a.press("删除服务器")?;
    a.press("删除")?;
    a.wait_for("从一台服务器开始")
}

#[test]
fn simulated_control_and_ssh_are_independent() -> Result<(), String> {
    let mut a = open()?;
    a.press("连接 SSH")?;
    a.wait_for("root@lab.example.test")?;
    a.press("打开远程桌面")?;
    a.wait_for("身份验证")?;
    a.press("id:confirm-auth")?;
    a.wait_for("控制已暂停")?;
    a.press("点击画面接管键鼠")?;
    a.wait_for("已接管键鼠")?;
    a.press("label:设置")?;
    a.press("只查看，不发送键鼠")?;
    a.press("完成")?;
    a.wait_for("只查看")?;
    a.press("断开")?;
    a.wait_for("随时可以连接")?;
    assert!(a.shows("root@lab.example.test"));
    Ok(())
}

#[test]
fn keyboard_and_palette() -> Result<(), String> {
    let mut a = open()?;
    a.press("text:虚拟键盘")?;
    a.press("F12")?;
    a.wait_for("按下了 F12")?;
    a.press("label:切换主题")?;
    a.press("颜色与排版")?;
    a.wait_for("语义颜色")
}

#[test]
fn stories_are_isolated() -> Result<(), String> {
    let mut a = open()?;
    for (story, result) in [
        ("等待重连", "等待 VNC 服务恢复"),
        ("连接错误", "连接未完成"),
        ("正在连接", "即将进入远程桌面"),
        ("表单与选择", "只读地址"),
        ("按钮与图标", "操作按钮"),
        ("弹窗", "弹窗预览"),
        ("默认布局", "随时可以连接"),
    ] {
        a.press(story)?;
        a.wait_for(result)?;
    }
    Ok(())
}

#[test]
fn compact_layout_and_independent_panels() -> Result<(), String> {
    let mut a = open()?;
    a.set_viewport(Size::new(Points(880.), Points(560.)))?;
    a.wait_for("随时可以连接")?;
    a.press("label:切换 SSH 终端")?;
    a.press("label:切换服务器列表")?;
    a.press("label:展开远程桌面")?;
    a.press("label:展开远程桌面")?;
    a.press("label:切换 SSH 终端")?;
    a.wait_for("连接 SSH")?;
    a.press("label:切换服务器列表")?;
    a.wait_for("编辑服务器")
}

#[test]
fn modal_list_can_be_reused_after_delete() -> Result<(), String> {
    let mut a = open()?;
    a.press("弹窗")?;
    for _ in 0..6 {
        a.press("删除确认")?;
        a.wait_for("删除服务器？")?;
        a.press("删除")?;
        a.wait_for("弹窗预览")?;
    }
    a.press("远程剪贴板")?;
    a.type_text("label:要发送的文字", "sample")?;
    a.press("发送到远端剪贴板")?;
    a.wait_for("已更新模拟剪贴板。")
}
