import type { Page } from "@playwright/test";

export async function installCadrisTauriMock(page: Page) {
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
      __TAURI_INTERNALS__: { invoke: (command: string, args?: { root?: string; variant?: string; event?: string; handler?: number; relativePaths?: string[]; rating?: number; paused?: boolean; threshold?: number; tier?: string }) => Promise<unknown>; transformCallback: (callback: (event: { event: string; payload: unknown }) => void) => number; unregisterCallback: () => void };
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
}
