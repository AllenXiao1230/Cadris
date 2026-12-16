import { expect, test } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const root = "/library";
    const photos = [
      { path: `${root}/one.JPG`, relativePath: "one.JPG", name: "one.JPG", extension: "JPG", size: 1000, modifiedAt: 1, camera: "FUJIFILM X-T5", lens: "XF 35mm F1.4", colorSpace: "Display P3", decision: "unreviewed", rating: 5 },
      { path: `${root}/two.RAF`, relativePath: "two.RAF", name: "two.RAF", extension: "RAF", size: 1000, modifiedAt: 1, camera: "FUJIFILM X-T5", lens: "XF 35mm F1.4", decision: "unreviewed", rating: 0 },
      { path: `${root}/three.JPG`, relativePath: "three.JPG", name: "three.JPG", extension: "JPG", size: 1000, modifiedAt: 1, camera: "Sony A7IV", lens: "FE 85mm F1.8", colorSpace: "Adobe RGB", decision: "unreviewed", rating: 0 },
    ];
    let callbackId = 0;
    const callbacks = new Map<number, (event: { event: string; payload: unknown }) => void>();
    const eventListeners = new Map<string, number[]>();
    const originalPreviewResolvers: (() => void)[] = [];
    const state = { failDecisionSave: false, scanDelay: false, thumbnailFails: false, originalPreviewDelay: false, fullSizeOriginalPreview: false, savedSession: null as unknown, thumbnailVariants: [] as string[], decisionWrites: [] as string[][], ratingWrites: [] as { paths: string[]; rating: number }[], sessionWrites: [] as boolean[] };
    const testHost = window as unknown as {
      __CADRIS_TEST__: { failDecisionSave: boolean; scanDelay: boolean; thumbnailFails: boolean; originalPreviewDelay: boolean; fullSizeOriginalPreview: boolean; savedSession: unknown; thumbnailVariants: string[]; decisionWrites: string[][]; ratingWrites: { paths: string[]; rating: number }[]; sessionWrites: boolean[]; releaseOriginalPreview: () => void; emit: (event: string, payload: unknown) => void };
      __TAURI_INTERNALS__: { invoke: (command: string, args?: { root?: string; variant?: string; event?: string; handler?: number; relativePaths?: string[]; rating?: number; paused?: boolean }) => Promise<unknown>; transformCallback: (callback: (event: { event: string; payload: unknown }) => void) => number; unregisterCallback: () => void };
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => void };
    };
    testHost.__CADRIS_TEST__ = {
      get failDecisionSave() { return state.failDecisionSave; },
      set failDecisionSave(value: boolean) { state.failDecisionSave = value; },
      get scanDelay() { return state.scanDelay; },
      set scanDelay(value: boolean) { state.scanDelay = value; },
      get thumbnailFails() { return state.thumbnailFails; },
      set thumbnailFails(value: boolean) { state.thumbnailFails = value; },
      get originalPreviewDelay() { return state.originalPreviewDelay; },
      set originalPreviewDelay(value: boolean) { state.originalPreviewDelay = value; },
      get fullSizeOriginalPreview() { return state.fullSizeOriginalPreview; },
      set fullSizeOriginalPreview(value: boolean) { state.fullSizeOriginalPreview = value; },
      get savedSession() { return state.savedSession; },
      set savedSession(value: unknown) { state.savedSession = value; },
      get thumbnailVariants() { return state.thumbnailVariants; },
      get decisionWrites() { return state.decisionWrites; },
      get ratingWrites() { return state.ratingWrites; },
      get sessionWrites() { return state.sessionWrites; },
      releaseOriginalPreview: () => {
        state.originalPreviewDelay = false;
        while (originalPreviewResolvers.length) originalPreviewResolvers.shift()?.();
      },
      emit: (event, payload) => eventListeners.get(event)?.forEach((id) => callbacks.get(id)?.({ event, payload })),
    };
    testHost.__TAURI_INTERNALS__ = {
      invoke: async (command, args) => {
        if (command === "plugin:dialog|open") return root;
        if (command === "plugin:dialog|save") return `${root}/report.md`;
        if (command === "semantic_model_status") return { modelsDir: "/models/semantic", allInstalled: true, totalSizeBytes: 412354647, models: [{ id: "siglip2-vision-int8", name: "SigLIP 2 Base 視覺編碼器（INT8）", description: "多語視覺向量", sizeBytes: 94553333, installed: true }] };
        if (command === "semantic_index_count") return 3;
        if (command === "semantic_legacy_index_count") return 0;
        if (command === "index_semantic_library") return { totalPhotos: 3, indexedCount: 3, newlyComputed: 0 };
        if (command === "semantic_search_library") return [{ relativePath: "three.JPG", score: 0.14 }, { relativePath: "one.JPG", score: 0.09 }];
        if (command === "find_similar_photos") return [{ relativePath: "three.JPG", score: 0.92 }];
        if (command === "cluster_visual_similarity") {
          const threshold = Number(args?.threshold ?? 0.86);
          return threshold <= 0.9 ? [{ id: "visual:one.JPG", paths: ["one.JPG", "three.JPG"] }] : [];
        }
        if (command === "check_app_update") return { currentVersion: "0.4.0", latestVersion: "1.0.0", hasUpdate: true, releaseUrl: "https://github.com/AllenXiao1230/Cadris/releases/tag/v1.0.0", releaseNotes: "Windows WIC + Dual Monitor + CLIP", publishedAt: "2026-12-09T00:00:00Z", message: "發現新版本 v1.0.0（目前為 v0.4.0）" };
        if (command === "open_release_url" || command === "export_report_file") return undefined;
        if (command === "open_secondary_display" || command === "sync_secondary_display") return true;
        if (command === "close_secondary_display") return undefined;
        if (command === "secondary_display_state") return null;
        if (command === "secondary_display_open") return false;
        if (command === "scan_library") {
          if (state.scanDelay) {
            testHost.__CADRIS_TEST__.emit("cadris://scan-progress", { root: args?.root ?? root, phase: "解析新增與變動照片", processed: 1, total: photos.length, photos: [] });
            await new Promise((resolve) => window.setTimeout(resolve, 800));
          }
          return photos;
        }
        if (command === "thumbnail_for") {
          state.thumbnailVariants.push(args?.variant ?? "");
          if (args?.variant === "original" && state.originalPreviewDelay) {
            await new Promise<void>((resolve) => {
              const timer = window.setTimeout(resolve, 5000);
              originalPreviewResolvers.push(() => {
                window.clearTimeout(timer);
                resolve();
              });
            });
          }
          return state.thumbnailFails ? null : args?.variant === "original" && state.fullSizeOriginalPreview ? "data:image/svg+xml,%3Csvg%20xmlns%3D%27http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%27%20width%3D%272400%27%20height%3D%271600%27%3E%3Crect%20width%3D%272400%27%20height%3D%271600%27%20fill%3D%27%236b7cff%27%2F%3E%3C%2Fsvg%3E" : "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==";
        }
        if (command === "save_decisions_batch") {
          if (state.failDecisionSave) throw new Error("write failed");
          state.decisionWrites.push(args?.relativePaths ?? []);
          return { nativeSynced: 0, pendingNativeSync: 1 };
        }
        if (command === "cache_status") return { bytes: 128 * 1024 * 1024, files: 12, limitMb: 2048, availableBytes: 240 * 1024 * 1024 * 1024, failures: [] };
        if (command === "clear_thumbnail_cache") return { bytes: 0, files: 0, limitMb: 2048, availableBytes: 240 * 1024 * 1024 * 1024, failures: [] };
        if (command === "native_sync_status") return { available: true, pending: 0, issues: [] };
        if (command === "ai_model_status") {
          const tier = args?.tier === "pro" ? "pro" : "standard";
          const models = tier === "pro"
            ? [{ id: "clipiqa-plus", name: "CLIP-IQA+ 專業畫質模型", description: "畫質", sizeBytes: 153174339, installed: false }, { id: "scrfd-10g", name: "SCRFD-10G 人臉與眼部定位模型", description: "眼部定位", sizeBytes: 16923827, installed: false }, { id: "ocec-l-blink", name: "OCEC-L 高精度閉眼偵測模型", description: "閉眼", sizeBytes: 6372200, installed: false }]
            : [{ id: "nima-aesthetic", name: "NIMA 美學品質模型", description: "美學評估", sizeBytes: 12867270, installed: false }, { id: "ultraface-320", name: "UltraFace 人像對焦模型", description: "人像對焦", sizeBytes: 1270727, installed: false }];
          return { tier, accelerator: "CoreML", modelsDir: "/models", allInstalled: false, totalSizeBytes: models.reduce((sum, model) => sum + model.sizeBytes, 0), standardInstalled: false, proInstalled: false, models };
        }
        if (command === "analyze_assistance") return [{ relativePath: "one.JPG", blurHint: false, sharpnessScore: 88, aestheticScore: 76, qualityScore: 84, faceCount: 1, recommendedBest: true, summary: "同組最佳 · 人像對焦清晰", engine: "onnx-coreml" }, { relativePath: "two.RAF", blurHint: true, sharpnessScore: 18, aestheticScore: 42, qualityScore: 26, faceCount: 0, recommendedBest: false, summary: "疑似失焦或手震", engine: "onnx-coreml" }, { relativePath: "three.JPG", blurHint: false, sharpnessScore: 72, aestheticScore: 65, qualityScore: 70, faceCount: 0, recommendedBest: false, engine: "onnx-coreml" }];
        if (command === "resume_review_session") return state.savedSession;
        if (command === "burst_best_frames" || command === "decision_history" || command === "review_snapshots" || command === "decision_migration_conflicts" || command === "cached_assistance") return [];
        if (command === "update_review_session") { state.sessionWrites.push(Boolean(args?.paused)); return { id: "session", reviewedCount: 0, totalCount: photos.length, pausedAt: args?.paused ? 1 : undefined }; }
        if (command === "save_ratings_batch") { state.ratingWrites.push({ paths: args?.relativePaths ?? [], rating: args?.rating ?? 0 }); return undefined; }
        if (command === "save_color_labels_batch" || command === "save_photo_note") return undefined;
        if (command === "sync_xmp_sidecars") return { written: 1, skipped: 2, failed: [] };
        if (command === "copy_picks_to_folder") return { copied: 1, skipped: 0, renamed: 0, failed: [] };
        if (command === "import_external_decisions") return { imported: 1, skipped: 0 };
        if (command === "watch_library") return undefined;
        if (command === "plugin:event|listen") {
          const event = args?.event ?? "";
          const handler = args?.handler;
          if (typeof handler === "number") eventListeners.set(event, [...(eventListeners.get(event) ?? []), handler]);
          return handler;
        }
        return undefined;
      },
      transformCallback: (callback) => { const id = ++callbackId; callbacks.set(id, callback); return id; },
      unregisterCallback: () => undefined,
    };
    testHost.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };
  });
});

test("selects photos with keyboard workflow and opens a RAW original preview", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const gallery = page.getByRole("listbox", { name: "照片選取清單" });
  const photos = gallery.getByRole("option");
  await expect(photos).toHaveCount(3);
  await photos.nth(0).click();
  await photos.nth(1).click({ modifiers: ["Meta"] });
  await photos.nth(2).click({ modifiers: ["Meta", "Shift"] });
  await expect(photos.nth(0)).toHaveAttribute("aria-selected", "true");
  await expect(photos.nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(photos.nth(2)).toHaveAttribute("aria-selected", "true");
  await expect(gallery).toHaveAttribute("aria-multiselectable", "true");
  await page.keyboard.press("z");
  await expect(page.getByText(/(Finder 標籤|系統標籤)會自動重試同步/)).toBeVisible();
  await page.getByRole("option", { name: /two\.RAF/ }).dblclick();
  await expect(page.getByRole("heading", { name: "two.RAF" })).toBeVisible();
  await expect(page.locator(".loupe-image")).toHaveAttribute("data-preview-variant", "original");
  await expect(page.locator(".stage")).toBeFocused();
  await expect(page.getByRole("button", { name: "適合" })).toBeVisible();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { thumbnailVariants: string[] } }).__CADRIS_TEST__.thumbnailVariants.includes("original"))).toBe(true);
});

test("shows an accessible loading state for a full-size preview", async ({ page }) => {
  await page.addInitScript(() => { (window as unknown as { __CADRIS_TEST__: { originalPreviewDelay: boolean } }).__CADRIS_TEST__.originalPreviewDelay = true; });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  const loading = page.getByRole("status", { name: "one.JPG 的完整尺寸預覽正在載入" });
  await expect(loading).toBeVisible();
  await page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { releaseOriginalPreview: () => void } }).__CADRIS_TEST__.releaseOriginalPreview());
  await expect(loading).toBeHidden();
});

test("fits a full-size photo first, then switches to exact 1:1 pixels", async ({ page }) => {
  await page.addInitScript(() => { (window as unknown as { __CADRIS_TEST__: { fullSizeOriginalPreview: boolean } }).__CADRIS_TEST__.fullSizeOriginalPreview = true; });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  await expect(page.locator(".loupe-image")).toHaveAttribute("data-preview-variant", "original");
  await expect.poll(async () => Number((await page.locator(".loupe-controls output").textContent())?.replace("%", ""))).toBeLessThan(100);
  await expect(page.locator(".stage")).not.toHaveClass(/zoomed/);
  await page.keyboard.press("Space");
  await expect(page.locator(".stage")).toHaveClass(/zoomed/);
  await expect(page.locator(".loupe-controls output")).toHaveText("100%");
  await expect.poll(() => page.locator(".loupe-image").evaluate((image) => {
    const density = navigator.platform.includes("Mac") ? devicePixelRatio : 1;
    return image.getBoundingClientRect().width * density / image.naturalWidth;
  })).toBeCloseTo(1, 2);
  await page.keyboard.press("Space");
  await expect(page.locator(".stage")).not.toHaveClass(/zoomed/);
});

test.describe("Retina loupe", () => {
  test.use({ deviceScaleFactor: 2, viewport: { width: 1100, height: 760 } });

  test("draws one source pixel per display pixel and preserves fine lines at 1:1", async ({ page }) => {
    await page.addInitScript(() => {
      if (!navigator.platform.includes("Mac")) Object.defineProperty(navigator, "platform", { value: "MacIntel" });
      localStorage.setItem("cadris.preload-count", "0");
    });
    await page.goto("/");
    await page.evaluate(() => {
      const api = (window as unknown as {
        __TAURI_INTERNALS__: { invoke: (command: string, args?: { variant?: string }) => Promise<unknown> };
      }).__TAURI_INTERNALS__;
      const invoke = api.invoke;
      const source = document.createElement("canvas");
      source.width = 3600;
      source.height = 2400;
      const ctx = source.getContext("2d")!;
      ctx.fillStyle = "white";
      ctx.fillRect(0, 0, source.width, source.height);
      ctx.fillStyle = "black";
      for (let x = 0; x < source.width; x += 2) ctx.fillRect(x, 0, 1, source.height);
      const png = source.toDataURL();
      api.invoke = (cmd, args) => cmd === "thumbnail_for" && args?.variant === "original"
        ? Promise.resolve(png) : invoke(cmd, args);
    });
    await page.getByRole("button", { name: "開啟照片資料夾" }).click();
    await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
    const stage = page.locator(".stage");
    const image = stage.locator("img.loupe-image");
    const native = page.getByRole("button", { name: "1:1", exact: true });
    await native.click();
    await expect(page.locator(".loupe-controls output")).toHaveText("100%");
    await expect.poll(() => image.evaluate((img: HTMLImageElement) => [
      img.getBoundingClientRect().width * devicePixelRatio,
      img.getBoundingClientRect().height * devicePixelRatio,
    ])).toEqual([3600, 2400]);

    // Sample rendered pixels rather than drawing the original into a test canvas.
    const box = (await stage.boundingBox())!;
    const clip = { x: Math.floor(box.x + box.width / 2), y: Math.floor(box.y + box.height / 2), width: 24, height: 8 };
    const screenshot = await page.screenshot({ clip, scale: "device" });
    const contrast = await page.evaluate(async (data) => {
      const sample = new Image();
      sample.src = data;
      await sample.decode();
      const ctx = document.createElement("canvas").getContext("2d")!;
      ctx.drawImage(sample, 0, 0);
      const row = ctx.getImageData(0, 1, sample.naturalWidth, 1).data;
      let sum = 0;
      for (let i = 4; i < row.length; i += 4) sum += Math.abs(row[i] - row[i - 4]);
      return sum / (sample.naturalWidth - 1);
    }, "data:image/png;base64," + screenshot.toString("base64"));
    expect(contrast).toBeGreaterThan(200);
    await page.setViewportSize({ width: 1260, height: 810 });
    await expect.poll(() => image.evaluate((img, previousWidth) => {
      const stageRect = img.parentElement!.getBoundingClientRect();
      const imageRect = img.getBoundingClientRect();
      return stageRect.width > previousWidth
        && imageRect.width === 1800
        && Math.abs((imageRect.left + imageRect.width / 2) - (stageRect.left + stageRect.width / 2)) <= 1;
    }, box.width)).toBe(true);
    await stage.focus();
    await page.keyboard.press("Space");
    await expect(stage).not.toHaveClass(/zoomed/);
    await expect(native).toBeVisible();
    await stage.dblclick();
    await expect(page.locator(".loupe-controls output")).toHaveText("100%");
    await page.keyboard.press("ArrowRight");
    await expect.poll(() => image.evaluate((img) => img.getBoundingClientRect().width)).toBe(1800);
    await page.keyboard.press("Space");
    await expect(stage).not.toHaveClass(/zoomed/);
  });
});

test("keeps mobile single-photo controls between the photo and its metadata", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  const positions = await page.evaluate(() => {
    const box = (selector: string) => {
      const { top, bottom } = document.querySelector(selector)!.getBoundingClientRect();
      return { top, bottom };
    };
    return { stage: box(".stage"), dock: box(".bottom-dock"), details: box("aside") };
  });
  expect(positions.dock.top).toBeGreaterThanOrEqual(positions.stage.bottom);
  expect(positions.details.top).toBeGreaterThanOrEqual(positions.dock.bottom);
});

test("reports loading progress without a modal dialog", async ({ page }) => {
  await page.addInitScript(() => { (window as unknown as { __CADRIS_TEST__: { scanDelay: boolean } }).__CADRIS_TEST__.scanDelay = true; });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.locator("main.app")).toHaveAttribute("aria-busy", "true");
  await expect(page.getByRole("heading", { name: "正在載入圖庫" })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("status", { name: /解析新增與變動照片 1 \/ 3/ })).toBeVisible();
  await expect(page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option")).toHaveCount(3);
  await expect(page.locator("main.app")).not.toHaveAttribute("aria-busy");
  await expect(page.getByRole("status", { name: /解析新增與變動照片/ })).toHaveCount(0);
});

test("places review progress in the header, collapses filter bar behind a toggle, and keeps decision controls ordered", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.locator("header").getByLabel("審查進度 0 / 3")).toBeVisible();
  await expect(page.getByRole("navigation", { name: "圖庫工具列" })).toHaveCount(0);
  const filterBarToggle = page.getByRole("button", { name: "篩選列" });
  await filterBarToggle.click();
  await expect(page.getByRole("navigation", { name: "圖庫工具列" })).toBeVisible();
  await filterBarToggle.click();
  await expect(page.getByRole("navigation", { name: "圖庫工具列" })).toHaveCount(0);
  await expect(page.locator("footer")).toHaveCount(0);
  await expect(page.getByRole("group", { name: "檢視方式" })).toBeVisible();
  await expect(page.getByRole("group", { name: "目前選取照片的旗標與星等" })).toBeVisible();
  await expect(await page.locator(".decision-controls > button").evaluateAll((buttons) => buttons.map((button) => button.getAttribute("aria-label")))).toEqual(["保留", "清除旗標", "淘汰"]);
  await expect(await page.locator(".comparison-open-button").evaluate((button) => getComputedStyle(button).flexDirection)).toBe("row");
});

test("keeps the first-use screen focused on opening a library", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("navigation", { name: "圖庫工具列" })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "開啟照片資料夾" })).toBeVisible();
});

test("keeps the mobile decision dock in flow so it never covers grid photos", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.locator(".bottom-dock")).toHaveCSS("position", "static");
  const initialLayout = await page.evaluate(() => {
    const rect = (selector: string) => {
      const { top, bottom } = document.querySelector(selector)!.getBoundingClientRect();
      return { top, bottom };
    };
    return { grid: rect(".grid-viewport"), dock: rect(".bottom-dock"), gridOverflow: getComputedStyle(document.querySelector(".grid-viewport")!).overflowY };
  });
  expect(initialLayout.dock.top).toBeGreaterThanOrEqual(initialLayout.grid.bottom);
  expect(initialLayout.dock.bottom - initialLayout.dock.top).toBeLessThanOrEqual(200);
  expect(initialLayout.gridOverflow).toBe("auto");
  const app = page.locator("main.app");
  await page.getByRole("button", { name: "篩選列" }).click();
  const filter = page.getByRole("button", { name: "進階篩選", exact: true });
  await filter.click();
  await expect(app).toHaveAttribute("data-advanced-filters-open", "true");
  await expect(page.locator(".bottom-dock")).toHaveCSS("position", "static");
  await filter.click();
  await expect(app).not.toHaveAttribute("data-advanced-filters-open");
  await expect(page.locator(".bottom-dock")).toHaveCSS("position", "static");
});

test("retires the first-pass shortcut hint after the first decision", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.getByLabel("第一輪篩選提示")).toBeVisible();
  await page.getByTitle("保留 (Z)").click();
  await expect(page.getByLabel("第一輪篩選提示")).toHaveCount(0);
  await expect(page.evaluate(() => window.localStorage.getItem("cadris.review-hint-dismissed"))).resolves.toBe("1");
});

test("offers a visible undo after a mouse decision", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByTitle("保留 (Z)").click();
  const undo = page.getByRole("button", { name: /復原/ });
  await expect(undo).toBeVisible();
  await undo.click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { decisionWrites: string[][] } }).__CADRIS_TEST__.decisionWrites)).toEqual([["one.JPG"], ["one.JPG"]]);
});

test("keeps a failed batch save out of the visible curation state", async ({ page }) => {
  await page.addInitScript(() => { (window as unknown as { __CADRIS_TEST__: { failDecisionSave: boolean } }).__CADRIS_TEST__.failDecisionSave = true; });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByTitle("保留 (Z)").click();
  await expect(page.getByText("旗標尚未保存。請確認圖庫與照片可寫入，然後再試一次。")).toBeVisible();
});

test("limits a batch decision to photos that remain visible after filtering", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const photos = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await photos.nth(0).click();
  await photos.nth(1).click({ modifiers: ["Meta"] });
  await page.getByRole("button", { name: "篩選列" }).click();
  await page.getByLabel("搜尋").fill("one");
  await expect(photos).toHaveCount(1);
  await page.getByTitle("保留 (Z)").click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { decisionWrites: string[][] } }).__CADRIS_TEST__.decisionWrites)).toEqual([["one.JPG"]]);
});

test("applies a selected star value without clearing a multi-selection", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const photos = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await photos.nth(0).click();
  await photos.nth(1).click({ modifiers: ["Meta"] });
  await photos.nth(2).click({ modifiers: ["Meta", "Shift"] });
  await page.getByRole("button", { name: /星等/ }).click();
  await page.getByTitle("套用 5 星到選取照片").click();
  await expect.poll(() => page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { ratingWrites: { paths: string[]; rating: number }[] } }).__CADRIS_TEST__.ratingWrites)).toEqual([{ paths: ["one.JPG", "two.RAF", "three.JPG"], rating: 5 }]);
});

test("uses current ratings after sorting, batch edits and undo", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "篩選列" }).click();
  const sort = page.getByRole("combobox", { name: "排序" });
  const items = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await sort.selectOption("name-desc");
  await expect(items.first()).toHaveAccessibleName(/two\.RAF/);
  await items.first().click();
  await items.nth(1).click({ modifiers: ["Control"] });
  await page.keyboard.press("4");
  await expect(items.first()).toHaveAccessibleName(/two\.RAF.*4 \/ 5 星/);
  await sort.selectOption("rating-desc");
  await expect(items.first()).toHaveAccessibleName(/one\.JPG.*5 \/ 5 星/);
  await expect(items.nth(1)).toHaveAccessibleName(/three\.JPG.*4 \/ 5 星/);
  await items.first().focus();
  await page.keyboard.press("Control+z");
  await expect(items.nth(1)).toHaveAccessibleName(/three\.JPG.*未評等/);
  await expect(items.last()).toHaveAccessibleName(/two\.RAF.*未評等/);
});

test("focuses the rating menu and returns focus after Escape", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const photos = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await photos.nth(0).click();
  await photos.nth(1).click({ modifiers: ["Meta"] });
  const trigger = page.getByRole("button", { name: /星等/ });
  await trigger.focus();
  await page.keyboard.press("Enter");
  const firstRating = page.getByRole("button", { name: "套用 1 星到 2 張選取照片" });
  await expect(firstRating).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("group", { name: "設定星等" })).toHaveCount(0);
  await expect(trigger).toBeFocused();
  await expect(photos.nth(1)).toHaveAttribute("aria-selected", "true");
});

test("offers next actions when the first review pass is complete", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const photos = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  for (let index = 0; index < 3; index += 1) {
    await photos.nth(index).click();
    await page.getByTitle("保留 (Z)").click();
  }
  await expect(page.getByRole("region", { name: "第一輪篩選完成" })).toBeVisible();
  await expect(page.getByRole("button", { name: "檢查保留" })).toBeVisible();
  await expect(page.getByRole("button", { name: "比較候選" })).toBeVisible();
  await expect(page.getByRole("button", { name: "開啟匯出設定" })).toBeVisible();
});

test("keeps a paused session paused while automatic saving runs", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "設定" }).click();
  await page.getByRole("button", { name: "暫停" }).click();
  await expect(page.getByText("工作階段已暫停，可從相同圖庫繼續。")).toBeVisible();
  const writesAfterPause = await page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { sessionWrites: boolean[] } }).__CADRIS_TEST__.sessionWrites.length);
  await page.waitForTimeout(1400);
  await expect.poll(() => page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { sessionWrites: boolean[] } }).__CADRIS_TEST__.sessionWrites.length)).toBe(writesAfterPause);
});

test("offers an explicit refresh after an external library change", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const photos = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await photos.nth(0).click();
  await photos.nth(1).click({ modifiers: ["Meta"] });
  await photos.nth(2).click({ modifiers: ["Meta", "Shift"] });
  await page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { emit: (event: string, payload: unknown) => void } }).__CADRIS_TEST__.emit("cadris://library-changed", { root: "/library", paths: ["one.JPG"] }));
  const refresh = page.getByRole("button", { name: "1 項外部更新，重新整理" });
  await expect(refresh).toBeVisible();
  await refresh.click();
  await expect(photos.nth(0)).toHaveAttribute("aria-selected", "true");
  await expect(photos.nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(photos.nth(2)).toHaveAttribute("aria-selected", "true");
});

test("applies each additional theme through settings", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "設定" }).click();
  const themes = page.getByRole("radiogroup", { name: "主題" });
  for (const [label, value] of [["深海", "ocean"], ["梅影", "plum"], ["琥珀", "amber"], ["銀墨", "slate"], ["純黑", "black"]]) {
    await themes.getByRole("radio", { name: label }).click();
    await expect(page.locator("main.app")).toHaveAttribute("data-theme", value);
  }
  await page.reload();
  await expect(page.locator("main.app")).toHaveCSS("background-color", "rgb(0, 0, 0)");
  await page.getByRole("button", { name: "外觀", exact: true }).click();
  await expect(page.getByRole("menuitemradio", { name: "純黑" })).toHaveAttribute("aria-checked", "true");
  await page.getByRole("menuitemradio", { name: "午夜藍" }).click();
  await expect(page.locator("main.app")).toHaveAttribute("data-theme", "midnight");
});

test("shows cache occupancy and available storage in settings", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "設定" }).click();
  await expect(page.getByText("快取佔用")).toBeVisible();
  await expect(page.getByText("128 MB")).toBeVisible();
  await expect(page.getByText("可用空間")).toBeVisible();
  await expect(page.getByText("240.0 GB")).toBeVisible();
  await expect(page.getByRole("button", { name: "清除縮圖快取" })).toBeEnabled();
});

test("keeps Space on a focused rating button local to that control", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const rating = page.getByRole("button", { name: "星等", exact: true });
  await rating.focus();
  await page.keyboard.press("Space");
  await expect(rating).toHaveAttribute("aria-expanded", "true");
  await expect(page.getByRole("heading", { name: "one.JPG" })).toHaveCount(0);
});

test("keeps Space on an advanced-filter disclosure local to that control", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "篩選列" }).click();
  await page.getByRole("button", { name: "進階篩選" }).click();
  const disclosure = page.locator(".advanced-filter-disclosure").first();
  await disclosure.locator("summary").focus();
  await page.keyboard.press("Space");
  await expect(disclosure).toHaveAttribute("open", "");
  await expect(page.getByRole("heading", { name: "one.JPG" })).toHaveCount(0);
});

test("shows a recoverable message when preview generation fails", async ({ page }) => {
  await page.addInitScript(() => { (window as unknown as { __CADRIS_TEST__: { thumbnailFails: boolean } }).__CADRIS_TEST__.thumbnailFails = true; });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.getByRole("img", { name: "one.JPG 的預覽無法載入" })).toBeVisible();
  await expect(page.getByRole("button", { name: "重試：one.JPG" })).toBeVisible();
  await expect(page.getByText("RAW 解碼失敗")).toBeVisible();
});

test("pans a zoomed photo with arrow keys without changing the active photo", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  await page.getByRole("button", { name: "放大" }).click();
  const stage = page.locator(".stage");
  await stage.focus();
  const image = stage.locator("img.loupe-image");
  const left = await image.evaluate((el) => el.getBoundingClientRect().left);
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => image.evaluate((el) => el.getBoundingClientRect().left)).toBeCloseTo(left - 48, 1);
  await expect(page.getByRole("heading", { name: "one.JPG" })).toBeVisible();
});

test("pans a zoomed comparison with arrow keys", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.keyboard.press("C");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("C");
  await page.locator(".comparison-open-button").click();
  await page.getByRole("button", { name: "放大預覽 1.8×" }).click();
  const stage = page.locator(".compare-stage").first();
  await stage.focus();
  await page.keyboard.press("ArrowDown");
  await expect(page.locator(".compare-stage img").first()).toHaveAttribute("style", /translate3d\(0px, -48px, 0px\) scale\(1\.8\)/);
});

test("shows non-blocking first-open thumbnail progress and hides it when complete", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.evaluate(() => {
    (window as unknown as { __CADRIS_TEST__: { emit: (event: string, payload: unknown) => void } })
      .__CADRIS_TEST__.emit("cadris://thumbnail-progress", {
        root: "/library",
        processed: 1,
        total: 3,
        newlyGenerated: 1,
        done: false,
      });
  });
  const bar = page.getByRole("status", { name: "首次開啟照片縮圖進度 1 / 3（33%）" });
  await expect(bar).toBeVisible();
  await expect(page.getByText("1 / 3 · 33%")).toBeVisible();
  await page.evaluate(() => {
    (window as unknown as { __CADRIS_TEST__: { emit: (event: string, payload: unknown) => void } })
      .__CADRIS_TEST__.emit("cadris://thumbnail-progress", {
        root: "/library",
        processed: 3,
        total: 3,
        newlyGenerated: 3,
        done: true,
      });
  });
  await expect(bar).toHaveCount(0);
});

test("opens command palette via keyboard shortcut and switches theme", async ({ page }) => {
  await page.goto("/");
  await page.keyboard.press("Control+k");
  const dialog = page.getByRole("dialog", { name: "命令面板" });
  await expect(dialog).toBeVisible();
  await page.getByRole("textbox", { name: "搜尋指令" }).fill("深海");
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(page.locator("main.app")).toHaveAttribute("data-theme", "ocean");
});

test("shows loupe filmstrip on desktop, navigates photos, and toggles with F", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  const filmstrip = page.getByRole("region", { name: "單張底部底片帶" });
  await expect(filmstrip).toBeVisible();
  await filmstrip.getByRole("option", { name: /three\.JPG/ }).click();
  await expect(page.getByRole("heading", { name: "three.JPG" })).toBeVisible();
  await page.locator(".stage").focus();
  await page.keyboard.press("f");
  await expect(filmstrip).toHaveCount(0);
  await page.keyboard.press("f");
  await expect(filmstrip).toBeVisible();
});

test("picks a winner in compare view and restores both decisions with one undo", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.keyboard.press("C");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("C");
  await page.locator(".comparison-open-button").click();
  await page.locator(".compare-pick-winner").first().click();
  await expect(page.locator(".compare-pane footer").nth(0)).toContainText("保留");
  await expect(page.locator(".compare-pane footer").nth(1)).toContainText("淘汰");
  await page.getByRole("button", { name: /復原/ }).click();
  await expect(page.locator(".compare-pane footer").nth(0)).toContainText("未審");
  await expect(page.locator(".compare-pane footer").nth(1)).toContainText("未審");
});

test("offers a non-blocking resume banner while starting at the first photo", async ({ page }) => {
  await page.addInitScript(() => {
    (window as unknown as { __CADRIS_TEST__: { savedSession: unknown } }).__CADRIS_TEST__.savedSession = {
      id: "sess-1",
      activePath: "three.JPG",
      activeFilter: "all",
      reviewedCount: 1,
      totalCount: 3,
      updatedAt: 100,
    };
  });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const banner = page.getByRole("region", { name: "續接上次審片位置" });
  await expect(banner).toBeVisible();
  await expect(banner).toContainText("three.JPG");
  await banner.getByRole("button", { name: "跳回上次位置" }).click();
  await expect(banner).toHaveCount(0);
  await page.keyboard.press("Space");
  await expect(page.getByRole("heading", { name: "three.JPG" })).toBeVisible();
});

test("toggles exposure clipping and focus peaking overlays in loupe view", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => {
    const api = (window as unknown as {
      __TAURI_INTERNALS__: { invoke: (command: string, args?: { variant?: string }) => Promise<unknown> };
    }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    const source = document.createElement("canvas");
    source.width = 240;
    source.height = 160;
    const ctx = source.getContext("2d")!;
    ctx.fillStyle = "#000000";
    ctx.fillRect(0, 0, 80, 160);
    ctx.fillStyle = "#808080";
    ctx.fillRect(80, 0, 80, 160);
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(160, 0, 80, 160);
    const png = source.toDataURL();
    api.invoke = (cmd, args) => cmd === "thumbnail_for" && args?.variant === "original"
      ? Promise.resolve(png) : invoke(cmd, args);
  });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  await expect(page.locator("img.loupe-image")).toHaveAttribute("crossorigin", "anonymous");
  await expect(page.locator(".histogram-summary")).toBeVisible();
  await expect(page.locator(".stage .loupe-controls")).toHaveCount(0);
  await expect(page.locator(".review-controls .loupe-controls")).toBeVisible();
  const toolsTrigger = page.getByRole("button", { name: "檢視輔助" });
  await expect(toolsTrigger).toBeVisible();
  await toolsTrigger.click();
  const clipButton = page.getByRole("button", { name: /溢位/ });
  const peakButton = page.getByRole("button", { name: /峰值/ });
  const filmstripButton = page.getByRole("button", { name: /底片帶/ });
  await expect(clipButton).toHaveAttribute("aria-pressed", "false");
  await expect(peakButton).toHaveAttribute("aria-pressed", "false");
  await expect(filmstripButton).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(toolsTrigger).toBeFocused();
  const overlay = page.locator(".loupe-diagnostic-overlay");
  const sampleOverlay = () => overlay.evaluate((el: HTMLCanvasElement) => {
    const data = el.getContext("2d")!.getImageData(0, 0, el.width, el.height).data;
    let red = 0;
    let blue = 0;
    let cyan = 0;
    for (let i = 0; i < data.length; i += 4) {
      if (data[i + 3] === 0) continue;
      if (data[i] > 200 && data[i + 2] < 120) red += 1;
      else if (data[i + 2] > 200 && data[i + 1] > 195) cyan += 1;
      else if (data[i + 2] > 200 && data[i] < 120) blue += 1;
    }
    return { red, blue, cyan };
  });
  await page.locator(".stage").focus();
  await page.keyboard.press("j");
  await expect(overlay).toBeVisible();
  await expect.poll(async () => {
    const counts = await sampleOverlay();
    return counts.red > 100 && counts.blue > 100;
  }).toBe(true);
  await page.keyboard.press("j");
  await page.keyboard.press("p");
  await expect.poll(async () => (await sampleOverlay()).cyan).toBeGreaterThan(50);
  await toolsTrigger.click();
  await expect(peakButton).toHaveAttribute("aria-pressed", "true");
  await peakButton.click();
  await expect(overlay).toHaveCount(0);
});

test("previews and applies AI batch suggestions with single-step undo", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "AI 工具", exact: true }).click();
  await page.getByRole("menuitem", { name: "執行本機 AI 評分分析" }).click();
  await page.getByRole("button", { name: "AI 工具", exact: true }).click();
  await page.getByRole("menuitem", { name: "依 AI 建議套用旗標（預覽）" }).click();
  const dialog = page.getByRole("dialog", { name: /依 AI 建議套用旗標/ });
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "套用至 2 張照片" }).click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole("button", { name: "篩選列" }).click();
  await expect(page.getByRole("radio", { name: "保留 1" })).toBeVisible();
  await expect(page.getByRole("radio", { name: "淘汰 1" })).toBeVisible();
  await page.getByRole("button", { name: /復原/ }).click();
  await expect(page.getByRole("radio", { name: "保留 0" })).toBeVisible();
  await expect(page.getByRole("radio", { name: "淘汰 0" })).toBeVisible();
});

test("switches AI model tier between Standard and Pro in settings and persists it", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "設定" }).click();
  const standard = page.getByRole("radio", { name: /標準輕量/ });
  const pro = page.getByRole("radio", { name: /專業高階 Pro/ });
  await expect(standard).toHaveAttribute("aria-checked", "true");
  const help = page.getByRole("button", { name: "AI 模型與分析說明" });
  await help.click();
  await expect(page.getByText("NIMA 美學品質模型", { exact: false }).first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(help).toBeFocused();
  await pro.click();
  await expect(pro).toHaveAttribute("aria-checked", "true");
  await help.press("Enter");
  await expect(page.getByText("CLIP-IQA+ 專業畫質模型").first()).toBeVisible();
  await expect(page.getByText("SCRFD-10G 人臉與眼部定位模型").first()).toBeVisible();
  await page.getByRole("button", { name: "關閉說明" }).click();
  await expect(page.getByRole("button", { name: /下載專業高階模型/ })).toBeVisible();
  expect(await page.evaluate(() => window.localStorage.getItem("cadris.ai-tier"))).toBe("pro");
  await standard.click();
  await expect(page.getByRole("button", { name: /下載標準模型/ })).toBeVisible();
});

test("assigns color labels with 6-9 shortcuts, undoes them, and edits a photo note", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.keyboard.press("6");
  await expect(page.locator(".color-label-dot.red")).toHaveCount(1);
  await page.getByRole("button", { name: /復原/ }).click();
  await expect(page.locator(".color-label-dot.red")).toHaveCount(0);
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  await page.getByRole("button", { name: "藍色" }).click();
  await expect(page.getByRole("button", { name: "藍色" })).toHaveAttribute("aria-pressed", "true");
  const noteInput = page.getByPlaceholder(/輸入交片或修圖備註/);
  await noteInput.fill("客戶精選封面");
  await noteInput.blur();
  await expect(noteInput).toHaveValue("客戶精選封面");
});

test("opens copy picks dialog and triggers inplace XMP sync from settings", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.keyboard.press("z");
  await page.getByRole("button", { name: "設定" }).click();
  await page.getByRole("button", { name: "寫入同目錄 .xmp" }).click();
  await expect(page.locator(".shortcut-toast")).toContainText("已安全寫入／合併 1 個同目錄 .xmp");
  await page.getByRole("button", { name: "複製精選檔…" }).click();
  const dialog = page.getByRole("dialog", { name: /複製精選照片至資料夾/ });
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "選擇資料夾" }).click();
  await dialog.getByRole("button", { name: "開始複製 1 個檔案" }).click();
  await expect(page.locator(".shortcut-toast")).toContainText("已複製 1 個檔案");
});

test("fits tall full-size photos inside loupe stage and resets to whole photo via fit button", async ({ page }) => {
  await page.addInitScript(() => {
    (window as unknown as { __CADRIS_TEST__: { fullSizeOriginalPreview: boolean } }).__CADRIS_TEST__.fullSizeOriginalPreview = true;
  });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  const image = page.locator(".loupe-image");
  await expect(image).toHaveAttribute("data-preview-variant", "original");
  await expect.poll(async () => page.evaluate(() => {
    const stage = document.querySelector(".stage")!.getBoundingClientRect();
    const img = document.querySelector("img.loupe-image")!.getBoundingClientRect();
    return img.width > 0 && img.height > 0 && img.width <= stage.width + 1 && img.height <= stage.height + 1;
  })).toBe(true);
  await page.getByRole("button", { name: "放大" }).click();
  await expect(page.locator(".stage")).toHaveClass(/zoomed/);
  const fitButton = page.getByRole("button", { name: "適合" });
  await expect(fitButton).toBeVisible();
  await fitButton.click();
  await expect(page.locator(".stage")).not.toHaveClass(/zoomed/);
});

test("displays wide-gamut color space in loupe and opens analytics report dialog", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.keyboard.press("z");
  await page.getByRole("option", { name: /one\.JPG/ }).dblclick();
  await expect(page.locator(".color-space-badge")).toHaveText("Display P3");
  await page.keyboard.press("g");
  await page.getByRole("button", { name: "交付", exact: true }).click();
  await page.getByRole("menuitem", { name: /統計與交片報告/ }).click();
  const dialog = page.getByRole("dialog", { name: "審片統計與交片報告" });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText("FUJIFILM X-T5");
  await expect(dialog).toContainText("Display P3");
  await dialog.getByRole("button", { name: "匯出 .md" }).click();
  await expect(page.locator(".shortcut-toast")).toContainText("已匯出審片報告（.md）");
  await dialog.getByRole("button", { name: "關閉", exact: true }).click();
  await expect(dialog).toHaveCount(0);
});

test("runs offline semantic search ranking and manual update check in settings", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "篩選列" }).click();
  const semanticToggle = page.getByRole("button", { name: "語意" });
  await semanticToggle.click();
  await expect(semanticToggle).toHaveAttribute("aria-pressed", "true");
  const searchInput = page.locator("#photo-search");
  await searchInput.fill("夕陽");
  const options = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await expect(options).toHaveCount(2);
  await expect(options.nth(0)).toHaveAttribute("aria-label", /three\.JPG/);
  await page.getByRole("button", { name: "設定" }).click();
  await page.getByRole("button", { name: "檢查更新" }).click();
  await expect(page.getByText("發現新版本 v1.0.0（目前為 v0.4.0）").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "前往下載 v1.0.0" })).toBeVisible();
});

test("supports visual similarity stack slider and Find Similar via command palette", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "篩選列" }).click();

  // Switch to Visual Similarity Stacks and verify the slider collapses one.JPG + three.JPG into 場景 ×2
  const stackSelect = page.getByLabel("堆疊分群模式");
  await stackSelect.selectOption("visual");
  const slider = page.getByLabel("視覺相似度門檻");
  await expect(slider).toBeVisible();
  await expect(page.getByRole("button", { name: "展開 2 張相似場景" })).toBeVisible();

  // Raising threshold above 0.90 splits the cluster dynamically
  await slider.fill("0.93");
  await expect(page.getByRole("button", { name: "展開 2 張相似場景" })).toHaveCount(0);

  // Switch back to none and trigger Find Similar from Command Palette
  await stackSelect.selectOption("none");
  await page.getByRole("button", { name: /命令面板/ }).click();
  const paletteInput = page.getByRole("textbox", { name: "搜尋指令" });
  await paletteInput.fill("找相似照片");
  await page.getByRole("option", { name: /找相似照片/ }).click();

  await expect(page.getByText(/找相似照片 · 以「one\.JPG」排序/)).toBeVisible();
  const options = page.getByRole("listbox", { name: "照片選取清單" }).getByRole("option");
  await expect(options).toHaveCount(2);

  await page.getByRole("button", { name: "返回全部照片" }).click();
  await expect(options).toHaveCount(3);
});

test("renders secondary dual-monitor preview window and toggles 1:1 mode", async ({ page }) => {
  await page.goto("/?window=secondary");
  await expect(page.getByRole("heading", { name: "Cadris 雙螢幕預覽" })).toBeVisible();
  await page.evaluate(() => {
    window.dispatchEvent(new CustomEvent("cadris-secondary-sync", {
      detail: {
        theme: "ocean",
        root: "/library",
        relativePath: "one.JPG",
        name: "one.JPG",
        previewUrl: "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==",
        decision: "keep",
        rating: 5,
        colorLabel: "blue",
        note: "",
        camera: "FUJIFILM X-T5",
        lens: "XF 35mm F1.4",
        exposure: "f/1.4 · 1/500s · ISO 160",
        colorSpace: "Display P3",
        capturedAt: "2026-12-09",
        dimensions: "6240 × 4160",
        zoomMode: "fit",
      },
    }));
  });
  await expect(page.locator(".secondary-image")).toBeVisible();
  await expect(page.locator(".secondary-hud")).toContainText("one.JPG");
  await expect(page.locator(".secondary-hud .color-space-badge")).toHaveText("Display P3");
  await page.getByRole("button", { name: "1:1 細節" }).click();
  await expect(page.locator(".secondary-stage")).toHaveClass(/native/);
  await page.getByRole("button", { name: "適合畫面" }).click();
  await expect(page.locator(".secondary-stage")).not.toHaveClass(/native/);
});

test("keeps the desktop grid and all toolbar groups usable at minimum size", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.locator(".grid-viewport").waitFor();
  for (const width of [1024, 960]) {
    await page.setViewportSize({ width, height: 640 });
    const layout = await page.evaluate(() => {
      const rect = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
      const groups = [".dock-view", ".review-controls", ".compare-controls", ".dock-zoom"].map(rect);
      return {
        grid: rect(".grid-viewport").height,
        overlap: groups.some((item, i) => i > 0 && groups[i - 1].right > item.left),
        progressVisible: rect(".review-progress").right <= rect(".header-actions").left,
      };
    });
    expect(layout.grid).toBeGreaterThan(300);
    expect(layout.overlap).toBe(false);
    expect(layout.progressVisible).toBe(true);
  }
  await page.getByRole("button", { name: "篩選列" }).click();
  await page.getByRole("button", { name: "進階篩選" }).click();
  await page.getByText("拍攝資訊與檔案", { exact: true }).click();
  await expect(page.locator(".bottom-dock")).toBeInViewport({ ratio: 1 });
  expect(await page.locator(".grid-viewport").evaluate((el) => el.clientHeight)).toBeGreaterThan(260);
});

test("keeps keyboard focus inside analytics and restores the trigger after Escape", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const trigger = page.getByRole("button", { name: "交付", exact: true });
  await trigger.click();
  await page.getByRole("menuitem", { name: /統計與交片報告/ }).click();
  const close = page.getByRole("button", { name: "關閉統計報告" });
  await expect(close).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(page.getByRole("button", { name: "關閉", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(close).toBeFocused();
  await page.keyboard.press("Control+k");
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(trigger).toBeFocused();
});

test("jumps to settings and respects zero original preloads", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "設定" }).click();
  await page.getByRole("button", { name: "連拍與預覽", exact: true }).click();
  await expect(page.locator("#settings-preview")).toBeFocused();
  await page.getByLabel("預先載入照片數").selectOption("0");
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "單張", exact: true }).click();
  await expect(page.locator('img[data-preview-variant="original"]')).toBeVisible();
  await page.waitForTimeout(550);
  const count = await page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { thumbnailVariants: string[] } })
    .__CADRIS_TEST__.thumbnailVariants.filter((v) => v === "original").length);
  expect(count).toBe(1);
});

test("navigates decision filters with arrows and recovers from no matches", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "篩選列" }).click();
  await page.getByRole("radio", { name: "全部 3" }).focus();
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("radio", { name: "淘汰 0" })).toHaveAttribute("aria-checked", "true");
  await page.getByRole("button", { name: "清除搜尋與篩選" }).click();
  await expect(page.locator('[role="listbox"] [role="option"]')).toHaveCount(3);
});

test("fits eight compare panes in two rows without collapsing the last previews", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 640 });
  await page.goto("/");
  await page.evaluate(() => {
    const api = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = async (cmd, args) => {
      const result = await invoke(cmd, args);
      if (cmd !== "scan_library") return result;
      const [base] = result as Record<string, unknown>[];
      return Array.from({ length: 8 }, (_, i) => {
        const name = `frame-${i}.JPG`;
        return { ...base, name, relativePath: name, path: `/library/${name}` };
      });
    };
  });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.locator('[role="option"]').first().click();
  await page.keyboard.press("Control+a");
  await page.getByRole("button", { name: "將選取照片加入比較" }).click();
  await page.getByRole("button", { name: "比較 8 張" }).click();
  const panes = page.locator(".compare-stage");
  await expect(panes).toHaveCount(8);
  const sizes = await panes.evaluateAll((stages) => stages.map((el) => el.getBoundingClientRect().height));
  expect(Math.min(...sizes)).toBeGreaterThan(50);
  await expect(panes.last()).toBeInViewport();
});

test("uses the existing full-size preview when opening a second display", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("cadris.preload-count", "0"));
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "單張", exact: true }).click();
  await expect(page.locator('img[data-preview-variant="original"]')).toBeVisible();
  const view = page.getByRole("button", { name: "檢視", exact: true });
  await view.click();
  await page.getByRole("menuitem", { name: /開啟雙螢幕/ }).click();
  await view.click();
  await expect(page.getByRole("menuitem", { name: /關閉雙螢幕/ })).toBeVisible();
  const requests = await page.evaluate(() => (window as unknown as { __CADRIS_TEST__: { thumbnailVariants: string[] } })
    .__CADRIS_TEST__.thumbnailVariants.filter((v) => v === "original"));
  expect(requests).toHaveLength(1);
});

test("shows actual pair formats and separates decisions from burst labels on small cards", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 640 });
  await page.addInitScript(() => localStorage.setItem("cadris.grid-size", "120"));
  await page.goto("/");
  await page.evaluate(() => {
    const api = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = async (cmd, args) => {
      const result = await invoke(cmd, args);
      if (cmd !== "scan_library") return result;
      const [base] = result as Record<string, unknown>[];
      return ["a.HEIC", "a.RAF", "b.JPG", "c.JPG", "d.JPG"].map((name, i) => ({
        ...base, name, relativePath: name, extension: name.split(".")[1], path: `/library/${name}`,
        capturedAt: `2026:12:15 11:24:0${Math.max(i - 1, 0)}`,
        decision: i < 2 ? "keep" : i === 2 ? "reject" : "unreviewed", colorLabel: "red",
      }));
    };
  });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const card = page.locator(".card").first();
  await expect(page.locator(".card")).toHaveCount(4);
  await expect(card.getByRole("option")).toHaveAccessibleName(/HEIC \+ RAF 配對/);
  await expect(card.locator(".photo-flag")).toBeVisible();
  await expect(card.locator(".burst-badge")).toBeVisible();
  const top = await card.locator(".photo-meta").boundingBox();
  const bottom = await card.locator(".photo-insights").boundingBox();
  expect(top!.y + top!.height).toBeLessThan(bottom!.y);
  await card.getByRole("option").dblclick();
  await expect(page.locator(".pair-summary")).toContainText("HEIC + RAF 配對");
});

test("isolates a failed preview and refreshes only that derivative", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => {
    const api = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args?: { relativePath?: string; refresh?: boolean }) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = async (cmd, args) => {
      if (cmd === "thumbnail_for" && args?.relativePath === "two.RAF" && !args.refresh) {
        throw new Error("找不到目前圖庫中的影像");
      }
      if (cmd === "thumbnail_for" && args?.refresh) localStorage.setItem("retried", args.relativePath!);
      return invoke(cmd, args);
    };
  });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await expect(page.getByText("無法讀取檔案")).toBeVisible();
  await page.getByRole("button", { name: "重試：two.RAF" }).click();
  await expect(page.locator(".card img[src]")).toHaveCount(3);
  await expect(page.locator(".card.selected [role=option]")).toHaveAccessibleName(/one.JPG/);
  expect(await page.evaluate(() => localStorage.getItem("retried"))).toBe("two.RAF");
});

test("allows a one-photo RAW cache exception without changing preferences", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("cadris.raw-cache-only", "true"));
  await page.goto("/");
  await page.evaluate(() => {
    const api = (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args?: { cacheOnly?: boolean }) => Promise<unknown> } }).__TAURI_INTERNALS__;
    const invoke = api.invoke;
    api.invoke = (cmd, args) => cmd === "thumbnail_for" && args?.cacheOnly ? Promise.resolve(null) : invoke(cmd, args);
  });
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("option", { name: /two\.RAF/ }).dblclick();
  await expect(page.getByText("尚無完整尺寸快取")).toBeVisible();
  await page.getByRole("button", { name: "建立此張預覽：two.RAF" }).click();
  await expect(page.locator("img.loupe-image[src]")).toBeVisible();
  expect(await page.evaluate(() => localStorage.getItem("cadris.raw-cache-only"))).toBe("true");
});

test("combines active work without shrinking the gallery and drops completed jobs", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 640 });
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  const viewport = page.locator(".grid-viewport");
  const height = await viewport.evaluate((el) => el.clientHeight);
  const emit = async (done: boolean) => page.evaluate((finished) => {
    const host = (window as unknown as { __CADRIS_TEST__: { emit: (event: string, payload: unknown) => void } }).__CADRIS_TEST__;
    const progress = { root: "/library", processed: finished ? 3 : 1, total: 3, done: finished };
    host.emit("cadris://thumbnail-progress", { ...progress, newlyGenerated: 1 });
    host.emit("cadris://ai-analysis-progress", { ...progress, engine: "onnx-directml" });
    host.emit("cadris://semantic-index-progress", { ...progress, indexed: 1 });
  }, done);
  await emit(false);
  const button = page.getByRole("button", { name: "背景工作，3 項" });
  await button.click();
  await expect(page.locator(".activity-row")).toHaveCount(3);
  await expect(page.locator("#activity-list")).toBeInViewport({ ratio: 1 });
  expect(await viewport.evaluate((el) => el.clientHeight)).toBe(height);
  await page.keyboard.press("Escape");
  await expect(button).toBeFocused();
  await expect(page.locator("#activity-list")).toHaveCount(0);
  await emit(true);
  await expect(page.locator(".activity-menu")).toHaveCount(0);
});

test("navigates command categories without triggering photo shortcuts", async ({ page }) => {
  await page.goto("/");
  const bar = page.getByRole("group", { name: "指令分類" });
  await expect(bar.getByRole("button")).toHaveText(["圖庫", "檢視", "篩選", "AI 工具", "交付", "外觀"]);
  await bar.getByRole("button", { name: "圖庫" }).press("ArrowDown");
  await expect(page.getByRole("menuitem", { name: "開啟照片資料夾" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  const refresh = page.getByRole("menuitem", { name: /重新整理/ });
  await expect(refresh).toBeDisabled();
  await page.keyboard.press("Enter");
  await expect(refresh).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("menu", { name: "檢視" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(bar.getByRole("button", { name: "檢視" })).toBeFocused();
  await bar.getByRole("button", { name: "圖庫" }).click();
  await page.getByRole("menuitem", { name: "開啟照片資料夾" }).click();
  await page.locator(".card").first().waitFor();
  await bar.getByRole("button", { name: "篩選" }).click();
  await expect(page.getByRole("menuitem", { name: /RAW 配對/ })).toBeEnabled();
  await page.keyboard.press("Control+k");
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(page.getByRole("dialog", { name: "命令面板" })).toBeVisible();
});

test("keeps settings navigation and contextual help usable in compact windows", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 700 });
  await page.goto("/");
  await page.getByRole("button", { name: "設定" }).click();
  const jump = page.getByLabel("跳至設定區段");
  await jump.selectOption("settings-version");
  await expect(page.locator("#settings-version")).toBeFocused();
  await page.getByRole("button", { name: "版本與更新說明" }).click();
  const help = page.getByRole("dialog", { name: "版本與更新說明" });
  await expect(help).toContainText("GitHub Releases");
  await page.keyboard.press("Escape");
  await expect(help).toBeHidden();
  await expect(jump).toBeVisible();
  await expect(page.getByRole("button", { name: "檢查更新" })).toBeInViewport();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "外觀", exact: true }).click();
  await expect(page.getByRole("menu", { name: "外觀" })).toBeInViewport({ ratio: 1 });
});

test("supports non-destructive GPU loupe exposure, shadow boost, and channel inspection with auto-reset", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.locator(".card").first().dblclick();

  const toggle = page.getByRole("button", { name: /曝光／通道檢視/ });
  await expect(toggle).toBeVisible();
  await toggle.click();

  const evSlider = page.getByLabel("暫時曝光 EV 調整");
  await expect(evSlider).toBeVisible();
  await evSlider.fill("1.25");
  await page.getByRole("group", { name: "暗部提亮段位" }).getByRole("button", { name: "+2" }).click();
  await page.getByRole("group", { name: "單通道檢視模式" }).getByRole("button", { name: "R", exact: true }).click();
  await expect(page.getByRole("button", { name: "歸零" })).toBeVisible();
  await expect(toggle).toContainText("+1.25 EV");
  await expect(toggle).toContainText("暗部 +2");

  // Switching photos resets temporary adjustments by default.
  await page.getByLabel("照片檢視").focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("button", { name: "歸零" })).toHaveCount(0);
});

test("toggles studio live ingest auto-follow mode from library toolbar", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "篩選列" }).click();

  const liveButton = page.getByRole("button", { name: /即時追隨/ });
  await expect(liveButton).toHaveAttribute("aria-pressed", "false");
  await liveButton.click();
  await expect(liveButton).toHaveAttribute("aria-pressed", "true");
  await expect(liveButton).toContainText("即時追隨中");

  await liveButton.click();
  await expect(liveButton).toHaveAttribute("aria-pressed", "false");
});

test("opens offline client proofing pack dialog from delivery menu", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.getByRole("button", { name: "交付", exact: true }).click();
  await page.getByRole("menuitem", { name: /匯出離線客戶挑片包/ }).click();

  const dialog = page.getByRole("dialog", { name: "匯出離線客戶挑片包（HTML）" });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByLabel(/浮水印文字/)).toHaveValue("PROOF · DO NOT PRINT");
  await expect(dialog.getByLabel(/輸出封裝模式/)).toBeVisible();
  const watermark = dialog.getByLabel(/浮水印文字/);
  await watermark.fill("測試");
  await expect(dialog.getByRole("alert")).toContainText("無法壓印");
  await expect(dialog.getByRole("button", { name: /匯出 .* 張至/ })).toBeDisabled();
  await watermark.fill("studio");
  await expect(dialog.getByText("實際壓印文字：STUDIO")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
});

test("isolates culling and card backup into separate full-page workspaces with keyboard switching", async ({ page }) => {
  await page.goto("/");

  const switcher = page.getByRole("tablist", { name: "工作區切換" });
  const cullTab = switcher.getByRole("tab", { name: "選片" });
  const ingestTab = switcher.getByRole("tab", { name: "備份" });

  // Defaults to the Culling workspace on startup.
  await expect(cullTab).toHaveAttribute("aria-selected", "true");
  await expect(ingestTab).toHaveAttribute("aria-selected", "false");

  // Open a library in Culling workspace.
  await page.getByRole("button", { name: "開啟照片資料夾" }).click();
  await page.locator(".card").first().waitFor();
  await expect(page.getByRole("group", { name: "指令分類" })).toBeVisible();

  // Switch to Backup workspace via header segmented tab.
  await ingestTab.click();
  await expect(ingestTab).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("heading", { name: "記憶卡備份工作區" })).toBeVisible();

  // Culling chrome, gallery, and bottom dock are completely isolated/hidden.
  await expect(page.getByRole("group", { name: "指令分類" })).toHaveCount(0);
  await expect(page.locator(".card")).toHaveCount(0);
  await expect(page.locator(".bottom-dock")).toHaveCount(0);

  // Culling shortcuts (e.g. Z/X/5) must not mutate background library decisions while in Backup workspace.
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
  await palette.getByRole("textbox", { name: "搜尋指令" }).fill("xmp");
  await expect(palette.getByText(/寫入同目錄|匯出 Lightroom XMP/)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);
  // Switch back to Culling workspace via Ctrl+1: library & unreviewed state are preserved without rescan.
  await page.keyboard.press("Control+1");
  await expect(cullTab).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".card").first()).toBeVisible();
  await expect(page.getByRole("group", { name: "指令分類" })).toBeVisible();
  await expect(page.locator(".card").first()).not.toHaveClass(/reject/);

  // Switch back to Backup workspace via Ctrl+2.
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
