// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CopyPicksDialog } from "./CopyPicksDialog";
import type { Photo } from "../../types/photo";

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("CopyPicksDialog", () => {
  const samplePhoto: Photo = {
    path: "/lib/a.JPG",
    relativePath: "a.JPG",
    name: "a.JPG",
    extension: "JPG",
    size: 1000,
    modifiedAt: 1,
    decision: "keep",
    rating: 4,
  };

  it("shows full expandable failure list and copies all failures to clipboard", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    const failed = [
      "a.JPG: 權限不足",
      "b.RAF: 磁碟空間不足",
      "c.JPG: 檔案已被移除",
    ];

    render(
      <CopyPicksDialog
        open={true}
        photos={[samplePhoto]}
        visiblePhotos={[samplePhoto]}
        copying={false}
        progress={null}
        lastResult={{ copied: 1, skipped: 0, renamed: 0, failed }}
        onStartCopy={vi.fn()}
        onClose={vi.fn()}
      />,
    );

    expect(screen.getByText("失敗項目（3）")).toBeTruthy();
    expect(screen.getByText("檢視全部 3 筆失敗明細")).toBeTruthy();
    expect(screen.getByText("c.JPG: 檔案已被移除")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "複製完整失敗清單" }));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(failed.join("\n"));
    });
  });
});
