import assert from "node:assert/strict";
import { test } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";

test("input preview reflects the configured shortcut, hint and backdrop without adding controls", async (t) => {
  // 直接渲染设置页组件，避免为 JSX 测试再引入浏览器或另一套转译器。
  const vite = await createServer({
    configFile: false,
    esbuild: { jsx: "automatic" },
    server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true },
  });
  t.after(() => vite.close());
  const { default: InputPreview } = await vite.ssrLoadModule("/src/ui/InputPreview.tsx");
  const render = (hint, opacity) => renderToStaticMarkup(
    createElement(InputPreview, { hint, opacity, volume: 1, hotkey: "ctrl+f8" }),
  );
  const preview = render("输入 <文字> & 朗读", 0.3);
  assert.match(preview, /Ctrl \+ F8/);
  assert.match(preview, /输入 &lt;文字&gt; &amp; 朗读/);
  assert.match(preview, /--backdrop-opacity:0\.3/);
  assert.doesNotMatch(preview, /<(button|input)\b/);

  // 用户可以清空提示，预览不应回填默认内容。
  const empty = render("", 1);
  assert.match(empty, /--backdrop-opacity:1/);
  assert.doesNotMatch(empty, /Hello World|输入 &lt;文字/);
});
