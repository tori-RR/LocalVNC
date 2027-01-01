import { open, test } from "nsh/test";

// Run on the Windows development host. All data is local to the story.
test("Windows preview", async () => {
  const app = await open(".", { width: 1380, height: 820 });
  // The Rust host creates .nsh even when Cargo targets a shared build root.
  const capture = (name: string) => app.screenshot(".nsh/visual-" + name + ".png");
  await app.waitFor("随时可以连接");
  const dark = await capture("dark");
  await app.press("label:设置");
  await app.waitFor("远程桌面设置");
  await capture("settings");
  await app.press("完成");
  await app.press("label:切换主题");
  const light = await capture("light");
  if (dark.length === light.length && dark.every((byte, i) => byte === light[i])) {
    throw new Error("Dark and light captures are identical. Check the Windows surface.");
  }
  await app.press("label:切换主题");
  await app.press("id:story-11");
  await app.waitFor("root@lab.example.test");
  await capture("ssh");
  await app.press("id:story-6");
  await app.hover("删除服务器");
  await capture("buttons");
  await app.press("禁用");
  await capture("disabled");
  await app.press("id:story-10");
  await app.press("F12");
  await app.waitFor("按下了 F12");
  await capture("keyboard");
  await app.press("id:story-1");
  await app.waitFor("从一台服务器开始");
  await app.press("text:添加服务器");
  await app.waitFor("保存服务器");
  await capture("editor");
  await app.press("取消");
  await app.setViewport(880, 560);
  await capture("compact");
  await app.press("label:虚拟键盘");
  await app.waitFor("F12");
  await capture("compact-keys");
});
