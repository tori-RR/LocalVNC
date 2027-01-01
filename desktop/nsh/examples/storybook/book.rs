use super::*;

const STORIES: &[(&str, &str)] = &[
    ("工作区", "默认布局"),
    ("工作区", "首次使用"),
    ("工作区", "已接管与暂停"),
    ("工作区", "正在连接"),
    ("工作区", "等待重连"),
    ("工作区", "连接错误"),
    ("组件", "按钮与图标"),
    ("组件", "表单与选择"),
    ("组件", "服务器列表"),
    ("组件", "远程桌面"),
    ("组件", "虚拟键盘"),
    ("组件", "SSH 终端"),
    ("组件", "弹窗"),
    ("基础", "颜色与排版"),
];

pub fn book() -> View {
    let page = signal(0usize);
    let light = signal(false);
    let collapsed = signal(false);
    let narrow = signal(false);
    let reset = signal(0usize);
    let query = signal(String::new());
    view()
        .flex_1()
        .on_layout(move |b: &Bounds<Points>| {
            let small = b.size.width.0 < 1080.;
            if small && !narrow.get_untracked() {
                collapsed.set(true);
            }
            narrow.set(small);
        })
        .child(dynamic(move || {
            let ui = if light.get() { Ui::Light } else { Ui::Dark };
            let mut nav = view().p_2().gap_1();
            for (i, &(group, name)) in STORIES.iter().enumerate() {
                if i == 0 || STORIES[i - 1].0 != group {
                    nav = nav.child(ui.note(group).text_color(ui.faint()).px_2().mt_3().mb_1());
                }
                nav = nav.child(
                    ui.pressable()
                        .px_2()
                        .h(px(34.))
                        .justify_start()
                        .test_id(&format!("story-{i}"))
                        .style_when(
                            move || {
                                !name
                                    .to_lowercase()
                                    .contains(query.get().trim().to_lowercase().as_str())
                            },
                            |s| s.hidden(),
                        )
                        .selected(move || page.get() == i)
                        .selected_style(move |s| s.bg(ui.selected()))
                        .on_press(move || {
                            page.set(i);
                            if narrow.get() {
                                collapsed.set(true)
                            }
                        })
                        .child(ui.label(name, 13.).text_color(move || {
                            if page.get() == i { ui.fg() } else { ui.muted() }
                        })),
                );
            }
            let side = view()
                .w(px(180.))
                .bg(ui.panel())
                .border_r_1()
                .border_color(ui.line())
                .child(view().px_3().pt_3().child(ui.search("筛选组件", query)))
                .child(scroll().flex_1().child(nav))
                .style_when(collapsed, |s| s.hidden());
            let header = row()
                .h(px(44.))
                .px_3()
                .gap_3()
                .flex_none()
                .border_b_1()
                .border_color(ui.line())
                .bg(ui.panel())
                .child(
                    ui.icon_button(Icon::Menu, "切换目录", move || {
                        collapsed.update(|v| *v = !*v)
                    })
                    .expanded(move || Some(!collapsed.get())),
                )
                .child(ui.heading("Storybook"))
                .child(view().w(px(1.)).h(px(14.)).bg(ui.edge()))
                .child(ui.note(move || STORIES[page.get()].1))
                .child(view().flex_1())
                .child(ui.note("本地演示 · 不连接服务器").text_color(ui.faint()))
                .child(ui.icon_button(Icon::Reset, "重置示例", move || {
                    reset.update(|v| *v += 1)
                }))
                .child(ui.icon_button(
                    if light.get() { Icon::Moon } else { Icon::Sun },
                    "切换主题",
                    move || light.update(|v| *v = !*v),
                ));
            view().flex_1().bg(ui.stage()).child(header).child(
                view().flex_1().flex_row().min_h(px(0.)).child(side).child(
                    view().flex_1().min_w(px(0.)).child(dynamic(move || {
                        let index = page.get();
                        let id = format!("{}-{}-{:?}", index, reset.get(), ui);
                        untracked(move || story(ui, index).key(id))
                    })),
                ),
            )
        }))
}

fn story(ui: Ui, index: usize) -> View {
    let initial = match index {
        1 => Stage::Empty,
        2 | 10 | 12 => Stage::Connected,
        3 => Stage::Connecting,
        4 => Stage::Retry,
        5 => Stage::Error,
        _ => Stage::Ready,
    };
    let d = Demo::new(initial);
    let content = if index < 6 {
        workspace(ui, d)
    } else {
        let example = match index {
            6 => buttons(ui),
            7 => fields(ui),
            8 => servers(ui, d).w(px(236.)).h(px(500.)),
            9 => view()
                .gap_3()
                .child(states(ui, d))
                .child(desktop(ui, d).h(px(512.))),
            10 => view()
                .gap_3()
                .child(ui.keyboard(move |k| d.last_key.set(format!("按下了 {k}"))))
                .child(ui.note(move || {
                    if d.last_key.get().is_empty() {
                        "按键只在预览里显示".into()
                    } else {
                        d.last_key.get()
                    }
                })),
            11 => row()
                .gap_5()
                .items_start()
                .child(ssh(ui, false).w(px(304.)).h(px(560.)))
                .child(ssh(ui, true).w(px(304.)).h(px(560.))),
            12 => modals(ui, d),
            _ => tokens(ui),
        };
        view().flex_1().child(
            scroll().flex_1().child(
                view()
                    .p_6()
                    .gap_5()
                    .max_w(px(940.))
                    .child(
                        ui.label(STORIES[index].1, 22.)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(example),
            ),
        )
    };
    view().flex_1().child(content).child(dialogs::layer(ui, d))
}

fn states(ui: Ui, d: Demo) -> View {
    let mut bar = row().flex_wrap();
    for (label, s) in [
        ("空白", Stage::Empty),
        ("就绪", Stage::Ready),
        ("连接中", Stage::Connecting),
        ("重连", Stage::Retry),
        ("失败", Stage::Error),
        ("已连接", Stage::Connected),
    ] {
        bar = bar.child(
            ui.action(Variant::Quiet, label, move || {
                d.select(if s == Stage::Empty { None } else { Some(1) });
                d.change(s)
            })
            .selected(move || d.stage.get() == s)
            .selected_style(move |v| v.bg(ui.selected())),
        );
    }
    bar
}

fn buttons(ui: Ui) -> View {
    let disabled = signal(false);
    let compact = signal(false);
    let event = signal("等待操作");
    let mut line = row().flex_wrap();
    for (variant, label) in [
        (Variant::Primary, "连接"),
        (Variant::Secondary, "取消"),
        (Variant::Quiet, "清除密码"),
        (Variant::Danger, "删除服务器"),
    ] {
        line = line.child(
            ui.action(variant, label, move || event.set(label))
                .disabled(disabled)
                .h(move || px(if compact.get() { 32. } else { 36. })),
        );
    }
    let mut icons = row().flex_wrap();
    for (icon, label) in [
        (Icon::Left, "左侧栏"),
        (Icon::Right, "右侧栏"),
        (Icon::Plus, "添加"),
        (Icon::Edit, "编辑"),
        (Icon::Settings, "设置"),
        (Icon::Clipboard, "剪贴板"),
        (Icon::Keyboard, "虚拟键盘"),
        (Icon::Expand, "全屏"),
        (Icon::Power, "断开"),
        (Icon::Close, "关闭"),
    ] {
        icons = icons.child(
            ui.icon_button(icon, label, move || event.set(label))
                .disabled(disabled),
        );
    }
    ui.panel_frame()
        .p_5()
        .gap_4()
        .child(
            row()
                .gap_5()
                .child(ui.check("禁用", disabled))
                .child(ui.check("紧凑尺寸", compact)),
        )
        .child(ui.heading("操作按钮"))
        .child(line)
        .child(ui.heading("图标按钮"))
        .child(icons)
        .child(ui.footer("最近一次操作", move || event.get()))
}

fn fields(ui: Ui) -> View {
    let mode = signal(0);
    let name = signal(String::new());
    let query = signal(String::new());
    ui.panel_frame()
        .p_5()
        .gap_4()
        .max_w(px(480.))
        .child(ui.labeled("连接方式", ui.segment(MODES, mode, 112.)))
        .child(ui.labeled("显示名称", ui.field("显示名称", "输入服务器名称", name)))
        .child(when(
            move || name.get().trim().is_empty(),
            move || ui.note("请填写显示名称").text_color(ui.error()),
        ))
        .child(ui.search("筛选服务器", query))
        .child(ui.check("只查看，不发送键鼠", signal(true)))
        .child(
            ui.labeled(
                "只读地址",
                ui.field("只读地址", "", signal("192.0.2.12".to_owned()))
                    .readonly(true),
            ),
        )
}

fn modals(ui: Ui, d: Demo) -> View {
    d.controlling.set(true);
    let mut line = row().flex_wrap();
    for (name, m) in [
        ("添加服务器", Modal::Server),
        ("编辑服务器", Modal::Edit),
        ("远程桌面设置", Modal::Settings),
        ("身份验证", Modal::Auth),
        ("远程剪贴板", Modal::Clipboard),
        ("删除确认", Modal::Delete),
    ] {
        line = line.child(ui.action(Variant::Secondary, name, move || {
            if d.current().is_none() {
                if d.servers.with(Vec::is_empty) {
                    d.servers.set(vec![Server {
                        name: "开发环境".into(),
                        address: "pve.example.test".into(),
                        mode: 0,
                    }]);
                }
                d.select(Some(0));
            }
            d.controlling.set(true);
            d.open(m)
        }));
    }
    ui.panel_frame()
        .p_5()
        .gap_4()
        .child(ui.heading("弹窗预览"))
        .child(line)
        .child(ui.note("表单和剪贴板仅使用示例数据。切换示例或重置后恢复初始值。"))
}

fn tokens(ui: Ui) -> View {
    let mut colors = row().flex_wrap();
    for (name, c) in [
        ("画布", ui.stage()),
        ("面板", ui.panel()),
        ("输入框", ui.field_bg()),
        ("选中", ui.selected()),
        ("边框", ui.control()),
        ("主操作", ui.accent()),
        ("危险", ui.danger()),
    ] {
        colors = colors.child(
            view()
                .gap_2()
                .child(
                    view()
                        .w(px(88.))
                        .h(px(64.))
                        .rounded(px(8.))
                        .bg(c)
                        .border_1()
                        .border_color(ui.edge()),
                )
                .child(ui.note(name)),
        );
    }
    let mut area = ui
        .panel_frame()
        .p_5()
        .gap_4()
        .child(ui.heading("语义颜色"))
        .child(colors)
        .child(ui.heading("字号"));
    for (size, sample) in [
        (22, "随时可以连接"),
        (19, "远程桌面设置"),
        (15, "LocalVNC"),
        (14, "服务器"),
        (13, "连接信息"),
        (12, "配置保存在本机"),
        (11, "终端提示"),
    ] {
        area = area.child(
            row()
                .child(ui.note(format!("{size} pt")).w(px(56.)))
                .child(ui.label(sample, size as f32)),
        );
    }
    area
}
