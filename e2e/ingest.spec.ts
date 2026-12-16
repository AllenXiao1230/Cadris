import { expect, test } from "@playwright/test";
import { installCadrisTauriMock } from "./mockTauri";

test.beforeEach(async ({ page }) => {
  await installCadrisTauriMock(page);
});

test("isolates culling and card backup into separate full-page workspaces with keyboard switching", async ({ page }) => {
  await page.goto("/");

  const switcher = page.getByRole("tablist", { name: "工作區切換" });
  const cullTab = switcher.getByRole("tab", { name: "選片" });
  const ingestTab = switcher.getByRole("tab", { name: "備份" });

  await expect(cullTab).toHaveAttribute("aria-selected", "true");
  await expect(ingestTab).toHaveAttribute("aria-selected", "false");

  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.locator(".card").first().waitFor();
  await expect(page.getByRole("group", { name: "指令分類" })).toBeVisible();

  await ingestTab.click();
  await expect(ingestTab).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("heading", { name: "記憶卡備份工作區" })).toBeVisible();

  await expect(page.getByRole("group", { name: "指令分類" })).toHaveCount(0);
  await expect(page.locator(".card")).toHaveCount(0);
  await expect(page.locator(".bottom-dock")).toHaveCount(0);

  await page.keyboard.press("x");
  await page.keyboard.press("5");

  expect(await page.evaluate(() => {
    const { ratingWrites, decisionWrites } = (window as unknown as {
      __CADRIS_TEST__: { ratingWrites: unknown[]; decisionWrites: unknown[] };
    }).__CADRIS_TEST__;
    return [ratingWrites.length, decisionWrites.length];
  })).toEqual([0, 0]);
  await page.keyboard.press("Control+k");
  const palette = page.getByRole("dialog", { name: "命令面板" });
  await palette.getByRole("combobox", { name: "搜尋指令" }).fill("xmp");
  await expect(palette.getByText(/寫入同目錄|匯出 Lightroom XMP/)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);

  await page.keyboard.press("Control+1");
  await expect(cullTab).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".card").first()).toBeVisible();
  await expect(page.getByRole("group", { name: "指令分類" })).toBeVisible();
  await expect(page.locator(".card").first()).not.toHaveClass(/reject/);

  await page.keyboard.press("Control+2");
  await expect(ingestTab).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("heading", { name: "記憶卡備份工作區" })).toBeVisible();
});

test("restores a scrolled gallery and reattaches resize tracking after workspace navigation", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => {
    const api = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = async (cmd, args) => {
      const result = await invoke(cmd, args);
      if (cmd !== "scan_library") return result;
      const [base] = result as Record<string, unknown>[];
      return Array.from({ length: 300 }, (_, i) => {
        const name = `frame-${i}.JPG`;
        return { ...base, name, relativePath: name, path: `/library/${name}` };
      });
    };
  });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const viewport = page.locator(".grid-viewport");
  await viewport.evaluate(el => { el.scrollTop = 1400; });
  await expect.poll(() => viewport.evaluate(el => el.scrollTop)).toBe(1400);
  const tabs = page.getByRole("tablist", { name: "工作區切換" });
  await tabs.getByRole("tab", { name: "選片" }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(tabs.getByRole("tab", { name: "備份" })).toBeFocused();
  await expect(viewport).toHaveCount(0);
  await page.setViewportSize({ width: 960, height: 640 });
  await page.keyboard.press("ArrowLeft");
  await expect.poll(() => viewport.evaluate(el => el.scrollTop)).toBe(1400);
  const visible = () => page.locator(".photo-hit").evaluateAll(els => els.some(el => {
    const r = el.getBoundingClientRect();
    return r.top > 80 && r.bottom < window.innerHeight;
  }));
  await expect.poll(visible).toBe(true);
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect.poll(visible).toBe(true);
});
