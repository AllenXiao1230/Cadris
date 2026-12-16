// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CommandPalette, type CommandItem } from "./CommandPalette";

// jsdom has no canvas renderer. Exercise the same fallback as a WebView without GPU support.
beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("CommandPalette", () => {
  const sampleCommands = (onRun: (id: string) => void): CommandItem[] => [
    { id: "open", group: "操作", label: "開啟照片資料夾", keywords: "open folder", onSelect: () => onRun("open") },
    { id: "keep", group: "篩選", label: "僅顯示保留", keywords: "keep filter", onSelect: () => onRun("keep") },
    { id: "disabled", group: "操作", label: "不可用指令", disabled: true, onSelect: () => onRun("disabled") },
  ];

  it("renders nothing when closed", () => {
    const { container } = render(
      <CommandPalette open={false} commands={sampleCommands(vi.fn())} onClose={vi.fn()} />,
    );
    expect(container.firstChild).toBeNull();
  });

  it("filters disabled and non-matching commands and executes selected command via keyboard", () => {
    const onRun = vi.fn();
    const onClose = vi.fn();
    render(<CommandPalette open={true} commands={sampleCommands(onRun)} onClose={onClose} />);

    expect(screen.queryByText("不可用指令")).toBeNull();
    const dialog = screen.getByRole("dialog", { name: "命令面板" });
    const input = screen.getByRole("combobox", { name: "搜尋指令" });
    expect(input.getAttribute("aria-controls")).toBe("command-palette-listbox");
    expect(input.getAttribute("aria-activedescendant")).toBe("command-palette-option-0");

    fireEvent.keyDown(dialog, { key: "ArrowDown" });
    expect(input.getAttribute("aria-activedescendant")).toBe("command-palette-option-1");
    fireEvent.keyDown(dialog, { key: "Enter" });

    expect(onClose).toHaveBeenCalledTimes(1);
    expect(onRun).toHaveBeenCalledWith("keep");

    fireEvent.change(input, { target: { value: "folder" } });
    expect(screen.getByText("開啟照片資料夾")).toBeTruthy();
    expect(screen.queryByText("僅顯示保留")).toBeNull();
    expect(input.getAttribute("aria-activedescendant")).toBe("command-palette-option-0");

    fireEvent.change(input, { target: { value: "no-match-xyz" } });
    expect(input.getAttribute("aria-activedescendant")).toBeNull();
  });

  it("closes when pressing Escape", () => {
    const onClose = vi.fn();
    render(<CommandPalette open={true} commands={sampleCommands(vi.fn())} onClose={onClose} />);

    fireEvent.keyDown(screen.getByRole("dialog", { name: "命令面板" }), { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
